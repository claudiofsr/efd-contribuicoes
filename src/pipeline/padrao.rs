//! Modo padrão: todos os documentos em RAM até a gravação do Excel e do CSV.

use std::{io::Write, path::PathBuf, sync::Arc, thread, time::Instant};

use chrono::Datelike;
use indicatif::MultiProgress;
use rayon::prelude::*;

use super::{analisar_arquivo, criar_diretorio};
use crate::{
    AppConfig, DocsFiscais, EFDResult, ExcelMemoryMode, Informacoes,
    recursos::{
        PlanejamentoParalelo, aguardar_thread, criar_pool_rayon, planejar_paralelismo,
        processar_arquivos_em_paralelo,
    },
    relatorio::{
        ArquivoRelatado, ChaveOrdemGlobal, Consolidacao, OrdemGlobal, Relatorio, anunciar_saidas,
        numerar_linhas, print_arquivos_selecionados, should_keep_record, write_csv,
    },
    structures::{
        analise_dos_creditos::{AcumuladoNatureza, acumular_natureza},
        consolidacao_cst::{AcumuladoCST, acumular_cst},
    },
    write_xlsx,
};

pub(super) fn executar(config: &AppConfig, write: &mut dyn Write) -> EFDResult<Vec<DocsFiscais>> {
    criar_diretorio(&config.output_dir)?;

    let planejamento = planejar_paralelismo(config, &config.all_files);
    let pool = criar_pool_rayon(planejamento.threads_pool, "não-streaming")?;
    log::debug!(
        "Paralelismo não-streaming: {} arquivo(s) simultâneo(s), {} workers Rayon.",
        planejamento.arquivos_simultaneos,
        pool.current_num_threads()
    );

    let (mut docs, consolidacao) = analisar_todos(config, write, &pool, planejamento)?;
    pool.install(|| numerar_linhas(&mut docs, 0));

    anunciar_saidas(config, write)?;
    gravar_saidas(config, &pool, &docs, &consolidacao)?;
    Ok(docs)
}

struct ArquivoAnalisado {
    ordem_original: usize,
    /// Nome do arquivo, preservado mesmo que os filtros removam todas as linhas.
    arquivo_efd: Arc<str>,
    info: Informacoes,
    cst: AcumuladoCST,
    nat: AcumuladoNatureza,
}

impl ChaveOrdemGlobal for ArquivoAnalisado {
    fn chave_ordem_global(&self) -> OrdemGlobal<'_> {
        OrdemGlobal {
            cnpj: &self.info.cnpj_base,
            ano: self.info.periodo_de_apuracao.year(),
            mes: self.info.periodo_de_apuracao.month(),
            ordem: self.ordem_original,
        }
    }
}

fn analisar_todos(
    config: &AppConfig,
    write: &mut dyn Write,
    pool: &rayon::ThreadPool,
    planejamento: PlanejamentoParalelo,
) -> EFDResult<(Vec<DocsFiscais>, Consolidacao)> {
    let arquivos_efd: &[PathBuf] = &config.all_files;
    print_arquivos_selecionados(arquivos_efd, write)?;

    let total = arquivos_efd.len();
    let multi = MultiProgress::new();

    // Parsing, análise e acumulação por arquivo: uma única varredura de `all_docs`.
    let inicio = Instant::now();
    let mut analisados: Vec<ArquivoAnalisado> =
        processar_arquivos_em_paralelo(arquivos_efd, pool, planejamento, |index, arquivo| {
            let mut info = analisar_arquivo(&multi, arquivo, index, total)?;
            let Some(arquivo_efd) = info.all_docs.first().map(|doc| doc.arquivo_efd.clone()) else {
                return Ok(None);
            };
            let (cst, nat) = rayon::join(
                || acumular_cst(&info.all_docs),
                || acumular_natureza(&info.all_docs),
            );
            // Os acumuladores veem todas as linhas; o que os filtros removem é
            // liberado já ao fim da análise de cada arquivo.
            info.all_docs.retain(|doc| should_keep_record(doc, config));
            info.all_docs.shrink_to_fit();
            Ok(Some(ArquivoAnalisado {
                ordem_original: index,
                arquivo_efd,
                info,
                cst,
                nat,
            }))
        })?
        .resultados
        .into_iter()
        .flatten()
        .collect();
    log::debug!("Análise de {total} arquivos: {:?}.", inicio.elapsed());

    // Mesma ordem global do modo `--stream`.
    pool.install(|| analisados.par_sort_unstable_by(|a, b| a.cmp_chave(b)));

    // Reserva única: crescer o vetor aos poucos copiaria os documentos.
    let linhas = match analisados.as_slice() {
        [_] => 0,
        varios => varios.iter().map(|item| item.info.all_docs.len()).sum(),
    };
    let mut docs: Vec<DocsFiscais> = Vec::with_capacity(linhas);
    let mut relatorio = Relatorio::default();

    for mut item in analisados {
        let arquivo = ArquivoRelatado {
            nome: &item.arquivo_efd,
            ano: item.info.periodo_de_apuracao.year(),
            mes: item.info.periodo_de_apuracao.month(),
            mensagens: &item.info.messages,
        };
        relatorio.incluir(config, write, arquivo, item.cst, item.nat)?;

        if docs.capacity() == 0 {
            docs = item.info.all_docs;
        } else {
            docs.append(&mut item.info.all_docs);
        }
    }

    let consolidacao = relatorio.concluir(config, write)?;
    Ok((docs, consolidacao))
}

fn gravar_saidas(
    config: &AppConfig,
    pool: &rayon::ThreadPool,
    docs: &[DocsFiscais],
    consolidacao: &Consolidacao,
) -> EFDResult<()> {
    let path_csv = config.path_csv();
    let path_xlsx = config.path_xlsx();
    let gravar_xlsx = || {
        cronometrar("XLSX", !config.no_excel, || {
            pool.install(|| {
                write_xlsx(
                    &path_xlsx,
                    docs,
                    &consolidacao.cst,
                    &consolidacao.nat,
                    config.memory_mode,
                    config.dir_temporario(),
                )
            })
        })
    };
    let gravar_csv = || {
        cronometrar("CSV", config.print_csv, || {
            pool.install(|| write_csv(&path_csv, docs))
        })
    };

    // Em LowMemory/ConstantMemory, write_xlsx usa apenas 1 thread na maior parte do tempo;
    // executar write_csv (limitado a ~80 MiB de buffer) nos workers ociosos oculta o tempo do CSV.
    let em_paralelo = !config.no_excel
        && config.print_csv
        && config.memory_mode != ExcelMemoryMode::InMemory
        && pool.current_num_threads() >= 2;

    let (res_xlsx, res_csv) = if em_paralelo {
        thread::scope(|escopo| {
            let tarefa_csv = escopo.spawn(gravar_csv);
            (gravar_xlsx(), aguardar_thread(tarefa_csv, "escrita do CSV"))
        })
    } else {
        (gravar_xlsx(), gravar_csv())
    };

    if let Err(erro_xlsx) = res_xlsx {
        if let Err(erro_csv) = res_csv {
            // Ambas as causas importam para o diagnóstico.
            log::error!("Falha adicional na geração do CSV: {erro_csv}");
        }
        return Err(erro_xlsx);
    }
    res_csv
}

/// Executa a gravação, se pedida, registrando o seu tempo.
fn cronometrar(nome: &str, ativo: bool, gravar: impl FnOnce() -> EFDResult<()>) -> EFDResult<()> {
    if !ativo {
        return Ok(());
    }
    let inicio = Instant::now();
    let resultado = gravar();
    log::debug!("Geração {nome}: {:?}.", inicio.elapsed());
    resultado
}
