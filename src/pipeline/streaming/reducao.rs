//! REDUCE: consolidação dos checkpoints e gravação das saídas na ordem global.

use std::{
    io::Write,
    path::{Path, PathBuf},
    thread,
};

use indicatif::{MultiProgress, ProgressDrawTarget};

use super::{
    super::analisar_arquivo,
    checkpoint::{CabecalhoShard, caminhos_do_shard, ler_cabecalho, ler_corpo},
};
use crate::{
    AppConfig, DocsFiscais, EFDError, EFDResult, ExcelEmFluxo, ResultExt,
    recursos::{PlanejamentoParalelo, aguardar_thread, criar_pool_rayon, preparar_e_consumir},
    relatorio::{
        ArquivoRelatado, ChaveOrdemGlobal, Consolidacao, EscritorCsv, OrdemGlobal, Relatorio,
        anunciar_saidas, numerar_linhas, should_keep_record,
    },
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

/// A barra do Excel é a única visível enquanto ele é gravado: um segundo
/// controlador no mesmo terminal faria as linhas se repetirem.
pub(super) fn barras_da_releitura(excel_ativo: bool, alvo: ProgressDrawTarget) -> MultiProgress {
    MultiProgress::with_draw_target(if excel_ativo {
        ProgressDrawTarget::hidden()
    } else {
        alvo
    })
}

/// Grava o Excel e o CSV do modo padrão. Os arquivos são relidos em paralelo,
/// até o limite de `--jobs` e do orçamento de RAM, e gravados em ordem.
pub(super) fn gravar_saidas(
    config: &AppConfig,
    itens: &[ItemShard],
    consolidacao: &Consolidacao,
    planejamento: PlanejamentoParalelo,
    estimativas: &[u64],
    write: &mut dyn Write,
) -> EFDResult<()> {
    anunciar_saidas(config, write)?;
    if config.no_excel && !config.print_csv {
        return Ok(());
    }

    // Linhas gravadas antes de cada arquivo: permite prepará-los fora de ordem.
    let mut total_linhas = 0;
    let deslocamentos: Vec<usize> = itens
        .iter()
        .map(|item| {
            let anterior = total_linhas;
            total_linhas += item.cab.selecionados;
            anterior
        })
        .collect();
    let reservas: Vec<u64> = itens.iter().map(|item| estimativas[item.index]).collect();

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

    let pool = criar_pool_rayon(planejamento.threads_pool, "streaming (saídas)")?;
    let multi = barras_da_releitura(excel.is_some(), ProgressDrawTarget::stderr());

    let preparar = |n: usize| -> EFDResult<Vec<DocsFiscais>> {
        let item = &itens[n];
        let mut info = pool.install(|| analisar_arquivo(&multi, &item.arquivo, n, itens.len()))?;
        let documentos = info.all_docs.len();
        info.all_docs.retain(|doc| should_keep_record(doc, config));

        if (documentos, info.all_docs.len()) != (item.cab.documentos, item.cab.selecionados) {
            return Err(EFDError::Other(format!(
                "arquivo alterado durante o processamento: {}",
                item.arquivo.display()
            )));
        }
        info.all_docs.shrink_to_fit();
        pool.install(|| numerar_linhas(&mut info.all_docs, deslocamentos[n]));
        Ok(info.all_docs)
    };

    preparar_e_consumir(
        &reservas,
        planejamento.arquivos_simultaneos,
        planejamento.orcamento_ram,
        preparar,
        |docs: Vec<DocsFiscais>| {
            thread::scope(|escopo| {
                let tarefa_csv = csv
                    .as_mut()
                    .map(|csv| escopo.spawn(|| pool.install(|| csv.escrever(&docs))));
                if let Some(excel) = excel.as_mut() {
                    excel.escrever(&docs)?;
                }
                tarefa_csv.map_or(Ok(()), |tarefa| aguardar_thread(tarefa, "escrita do CSV"))
            })
        },
    )?;

    if let Some(excel) = excel {
        excel.concluir(&consolidacao.cst, &consolidacao.nat)?;
    }
    if let Some(csv) = csv {
        csv.concluir()?;
    }
    Ok(())
}
