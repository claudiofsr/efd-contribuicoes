//! REDUCE: consolidação dos checkpoints e gravação das saídas na ordem global.

use std::{
    io::{self, Write},
    path::{Path, PathBuf},
    sync::mpsc,
    thread,
    time::Instant,
};

use super::guardar_temporarios::{
    CabecalhoShard, LeitorDocs, caminhos_do_shard, ler_cabecalho, ler_corpo, remover_docs,
};
use crate::{
    AppConfig, EFDError, EFDResult, ExcelEmFluxo, ResultExt,
    consolidar::{
        ArquivoRelatado, ChaveOrdemGlobal, Consolidacao, OrdemGlobal, Relatorio, anunciar_saidas,
        numerar_linhas,
    },
    exportar::EscritorCsv,
    paralelizar::{aguardar_thread, criar_pool_rayon},
};

pub(super) struct ItemShard {
    pub(super) index: usize,
    pub(super) cab: CabecalhoShard,
    pub(super) agg: PathBuf,
    pub(super) arquivo: PathBuf,
}

impl ChaveOrdemGlobal for ItemShard {
    fn chave_ordem_global(&self) -> OrdemGlobal<'_> {
        OrdemGlobal {
            cnpj: &self.cab.cnpj_base,
            ano: self.cab.ano,
            mes: self.cab.mes,
            ordem: self.index,
        }
    }
}

/// Lê só a 1ª linha de cada `.agg` e devolve os arquivos com documentos na ordem
/// do modo padrão: (cnpj base, ano, mês, ordem dos arquivos).
pub(super) fn listar_itens(spill_dir: &Path, files: &[PathBuf]) -> EFDResult<Vec<ItemShard>> {
    let mut itens = Vec::with_capacity(files.len());

    for (index, arquivo) in files.iter().enumerate() {
        let agg = caminhos_do_shard(spill_dir, arquivo).agg;
        let cab = ler_cabecalho(&agg).map_loc(|_| EFDError::ShardCorrupto { path: agg.clone() })?;
        if cab.documentos > 0 {
            itens.push(ItemShard {
                index,
                cab,
                agg,
                arquivo: arquivo.clone(),
            });
        }
    }

    itens.sort_by(|a, b| a.cmp_chave(b));

    Ok(itens)
}

/// Funde os checkpoints de `itens` (já na ordem global) e finaliza a consolidação,
/// escrevendo o mesmo texto do modo padrão.
pub(super) fn consolidar_itens(
    config: &AppConfig,
    itens: &[ItemShard],
    write: &mut dyn Write,
) -> EFDResult<Consolidacao> {
    let mut relatorio = Relatorio::default();

    for item in itens {
        let corpo = ler_corpo(&item.agg)?;
        let arquivo = ArquivoRelatado {
            nome: &corpo.arquivo,
            ano: item.cab.ano,
            mes: item.cab.mes,
            mensagens: &corpo.mensagens,
        };
        let cst = corpo.cst.into_iter().collect();
        relatorio.incluir(config, write, arquivo, cst, corpo.nat.into())?;
    }

    relatorio.concluir(config, write)
}

/// Grava o Excel e o CSV do modo padrão a partir dos `.docs`, um lote por vez.
/// O lote seguinte é lido enquanto o atual é gravado.
pub(super) fn gravar_saidas(
    config: &AppConfig,
    spill_dir: &Path,
    itens: &[ItemShard],
    consolidacao: &Consolidacao,
    threads: usize,
    write: &mut dyn Write,
) -> EFDResult<()> {
    anunciar_saidas(config, write)?;
    if !config.grava_detalhe() {
        return Ok(());
    }

    let total_linhas = itens.iter().map(|item| item.cab.selecionados).sum();
    let mut excel = (!config.no_excel)
        .then(|| {
            ExcelEmFluxo::criar(
                &config.path_xlsx(),
                total_linhas,
                config.memory_mode,
                config.dir_temporario(),
            )
        })
        .transpose()?;
    let mut csv = config
        .print_csv
        .then(|| EscritorCsv::criar(&config.path_csv()))
        .transpose()?;

    let pool = criar_pool_rayon(threads, "streaming (saídas)")?;
    let inicio = Instant::now();
    let mut gravadas = 0;

    for item in itens {
        let docs = caminhos_do_shard(spill_dir, &item.arquivo).docs;
        let mut do_arquivo = 0;

        ler_adiante(LeitorDocs::abrir(&docs)?, |mut lote| {
            pool.install(|| numerar_linhas(&mut lote, gravadas));
            gravadas += lote.len();
            do_arquivo += lote.len();

            thread::scope(|escopo| {
                let tarefa_csv = csv
                    .as_mut()
                    .map(|csv| escopo.spawn(|| pool.install(|| csv.escrever(&lote))));
                if let Some(excel) = excel.as_mut() {
                    excel.escrever(&lote)?;
                }
                tarefa_csv.map_or(Ok(()), |tarefa| aguardar_thread(tarefa, "escrita do CSV"))
            })
        })?;

        if do_arquivo != item.cab.selecionados {
            return Err(EFDError::ShardCorrupto { path: docs });
        }
    }
    log::debug!("Gravação de {gravadas} linhas: {:?}.", inicio.elapsed());
    remover_docs(spill_dir)?;

    if let Some(excel) = excel {
        excel.concluir(&consolidacao.cst, &consolidacao.nat)?;
    }
    if let Some(csv) = csv {
        csv.concluir()?;
    }
    Ok(())
}

/// Consome os itens em ordem, enquanto outra thread lê o seguinte.
pub(super) fn ler_adiante<T: Send>(
    itens: impl Iterator<Item = io::Result<T>> + Send,
    mut consumir: impl FnMut(T) -> EFDResult<()>,
) -> EFDResult<()> {
    thread::scope(|escopo| {
        let (envio, recebimento) = mpsc::sync_channel(1);
        escopo.spawn(move || {
            for item in itens {
                // Sem destinatário: a gravação já parou por erro.
                if envio.send(item).is_err() {
                    break;
                }
            }
        });
        recebimento.into_iter().try_for_each(|item| consumir(item?))
    })
}
