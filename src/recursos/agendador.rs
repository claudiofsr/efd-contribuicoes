//! Execução dos arquivos em paralelo sob o portão de admissão.

use std::{
    path::{Path, PathBuf},
    sync::{
        Mutex,
        atomic::{AtomicUsize, Ordering},
        mpsc,
    },
    thread,
};

use rayon::prelude::*;

use super::{
    estimativa::{
        Calibracao, MARGEM_DE_CALIBRACAO, RAM_FIXA_POR_ARQUIVO, bytes_ponderados, estimar_ram,
        proporcional, tamanho_do_arquivo,
    },
    planejamento::PlanejamentoParalelo,
    portao::PortaoRam,
    ram::ram_do_processo,
};
use crate::{EFDError, EFDResult};

/// Resultados na ordem original dos arquivos e o pico de RAM estimado de cada um.
pub(crate) struct Processados<T> {
    pub resultados: Vec<T>,
    pub estimativas: Vec<u64>,
}

/// Processa `files` em paralelo conforme o `planejamento`, agendando os maiores
/// primeiro (LPT).
///
/// Cada arquivo só é admitido quando o seu pico estimado cabe no orçamento ainda
/// livre. Com zero arquivos em voo a admissão é imediata. Com mais de um worker,
/// o primeiro (o maior) é analisado sozinho e calibra as estimativas dos demais.
pub(crate) fn processar_arquivos_em_paralelo<T, F>(
    files: &[PathBuf],
    pool: &rayon::ThreadPool,
    planejamento: PlanejamentoParalelo,
    operacao: F,
) -> EFDResult<Processados<T>>
where
    T: Send,
    F: Fn(usize, &Path) -> EFDResult<T> + Sync,
{
    let tamanhos: Vec<u64> = files.iter().map(|f| tamanho_do_arquivo(f)).collect();
    let mut ordem: Vec<usize> = (0..files.len()).collect();
    ordem.sort_unstable_by(|&a, &b| tamanhos[b].cmp(&tamanhos[a]).then_with(|| a.cmp(&b)));

    let mut estimativas: Vec<u64> = files
        .iter()
        .map(|f| estimar_ram(f, planejamento.ram_por_byte))
        .collect();

    let analisar = |idx: usize| -> EFDResult<T> { pool.install(|| operacao(idx, &files[idx])) };

    let mut slots: Vec<Option<T>> = (0..files.len()).map(|_| None).collect();
    let workers_arquivo = planejamento.arquivos_simultaneos.min(files.len()).max(1);

    if workers_arquivo == 1 {
        for idx in ordem {
            slots[idx] = Some(analisar(idx)?);
        }
    } else {
        // Calibração: o maior arquivo, sozinho.
        let primeiro = ordem.remove(0);
        let ponderados: Vec<u64> = pool.install(|| {
            files
                .par_iter()
                .zip(&tamanhos)
                .map(|(f, &tamanho)| bytes_ponderados(f).unwrap_or(tamanho))
                .collect()
        });
        let antes = ram_do_processo();
        slots[primeiro] = Some(analisar(primeiro)?);

        let calibracao = antes.zip(ram_do_processo()).and_then(|(antes, depois)| {
            Calibracao::medir(antes.atual, depois.pico, depois.atual, ponderados[primeiro])
        });
        let mut retidos = vec![0; files.len()];
        match calibracao {
            Some(c) => {
                log::debug!(
                    "Calibração: pico de {:.1} e retenção de {:.1} por byte ponderado \
                     (margem de {MARGEM_DE_CALIBRACAO}).",
                    c.pico_por_byte,
                    c.retido_por_byte.min(planejamento.retido_maximo as f64)
                );
                for (idx, &ponderado) in ponderados.iter().enumerate() {
                    estimativas[idx] = proporcional(ponderado, c.pico_por_byte)
                        .saturating_add(RAM_FIXA_POR_ARQUIVO);
                    retidos[idx] = proporcional(
                        ponderado,
                        c.retido_por_byte.min(planejamento.retido_maximo as f64),
                    );
                }
            }
            None => log::debug!(
                "Sem calibração: mantido o fator fixo de {} por byte.",
                planejamento.ram_por_byte
            ),
        }

        let portao = PortaoRam::new(planejamento.orcamento_ram, workers_arquivo);
        portao.reter(retidos[primeiro]);
        let compartilhados = Mutex::new(slots);
        let proximo = AtomicUsize::new(0);
        let primeiro_erro: Mutex<Option<EFDError>> = Mutex::new(None);

        thread::scope(|scope| {
            for _ in 0..workers_arquivo {
                scope.spawn(|| {
                    while !portao.esta_abortado() {
                        let pos = proximo.fetch_add(1, Ordering::Relaxed);
                        let Some(&idx) = ordem.get(pos) else {
                            break;
                        };
                        let Some(em_voo) = portao.tentar_admitir(estimativas[idx]) else {
                            break;
                        };
                        let resultado = analisar(idx);
                        if resultado.is_ok() {
                            portao.reter(retidos[idx]);
                        }
                        drop(em_voo);
                        match resultado {
                            Ok(valor) => {
                                compartilhados
                                    .lock()
                                    .expect("mutex de slots não deve ser envenenado")[idx] =
                                    Some(valor);
                            }
                            Err(erro) => {
                                portao.abortar();
                                primeiro_erro
                                    .lock()
                                    .expect("mutex de erro não deve ser envenenado")
                                    .get_or_insert(erro);
                                break;
                            }
                        }
                    }
                });
            }
        });

        if let Some(erro) = primeiro_erro
            .into_inner()
            .expect("mutex de erro não deve ser envenenado")
        {
            return Err(erro);
        }
        slots = compartilhados
            .into_inner()
            .expect("mutex de slots não deve ser envenenado");
    }

    Ok(Processados {
        resultados: slots.into_iter().flatten().collect(),
        estimativas,
    })
}

/// Prepara os itens em paralelo e os consome em ordem. O item `n` reserva
/// `reservas[n]` até ser consumido; no máximo `simultaneos` ficam em andamento.
pub(crate) fn preparar_e_consumir<T: Send>(
    reservas: &[u64],
    simultaneos: usize,
    orcamento: u64,
    preparar: impl Fn(usize) -> EFDResult<T> + Sync,
    mut consumir: impl FnMut(T) -> EFDResult<()>,
) -> EFDResult<()> {
    if simultaneos <= 1 || reservas.len() <= 1 {
        for n in 0..reservas.len() {
            consumir(preparar(n)?)?;
        }
        return Ok(());
    }

    let portao = PortaoRam::new(orcamento, simultaneos);

    thread::scope(|escopo| {
        let (fila, em_ordem) = mpsc::channel();
        let (portao, preparar) = (&portao, &preparar);

        escopo.spawn(move || {
            for (n, &reserva) in reservas.iter().enumerate() {
                let Some(em_voo) = portao.tentar_admitir(reserva) else {
                    break;
                };
                let (envio, pronto) = mpsc::sync_channel(1);
                if fila.send((pronto, em_voo)).is_err() {
                    break;
                }
                escopo.spawn(move || {
                    // Sem destinatário: a gravação já parou por erro.
                    let _ = envio.send(preparar(n));
                });
            }
        });

        let consumo = em_ordem.into_iter().try_for_each(|(pronto, em_voo)| {
            let item = pronto.recv().map_err(|_| EFDError::ThreadFalhou {
                contexto: "preparação de arquivo",
            })??;
            consumir(item)?;
            drop(em_voo);
            Ok(())
        });
        if consumo.is_err() {
            portao.abortar();
        }
        consumo
    })
}

/// Resultado de uma thread auxiliar; uma falha dela vira erro.
pub(crate) fn aguardar_thread<T>(
    tarefa: thread::ScopedJoinHandle<'_, EFDResult<T>>,
    contexto: &'static str,
) -> EFDResult<T> {
    tarefa
        .join()
        .unwrap_or_else(|_| Err(EFDError::ThreadFalhou { contexto }))
}
