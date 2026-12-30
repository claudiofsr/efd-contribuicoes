//! MAP: cada arquivo vira um checkpoint com os seus acumuladores.

use std::{
    fs,
    path::{Path, PathBuf},
    time::Instant,
};

use chrono::Datelike;
use indicatif::MultiProgress;

use super::{
    super::analisar_arquivo,
    checkpoint::{
        CabecalhoShard, CorpoShard, NatShard, caminhos_do_shard, gravar_docs, gravar_shard,
        ordenar_por_chave,
    },
};
use crate::{
    AppConfig, EFDResult,
    recursos::{PlanejamentoParalelo, criar_pool_rayon, processar_arquivos_em_paralelo},
    relatorio::{finalizar_consolidacao, numerar_linhas, should_keep_record},
    structures::{analise_dos_creditos::acumular_natureza, consolidacao_cst::acumular_cst},
    write_xlsx_com_progresso,
};

fn processar_arquivo(
    config: &AppConfig,
    spill_dir: &Path,
    multi: &MultiProgress,
    arquivo: &Path,
    index: usize,
    total: usize,
) -> EFDResult<()> {
    let paths = caminhos_do_shard(spill_dir, arquivo);

    let mut info = analisar_arquivo(multi, arquivo, index, total)?;
    let documentos = info.all_docs.len();

    // Acumuladores sobre TODAS as linhas (o filtro de saída vem depois).
    let cst = acumular_cst(&info.all_docs);
    let nat = acumular_natureza(&info.all_docs);

    // Os acumuladores já viram todas as linhas: ficam só as de detalhe.
    info.all_docs.retain(|doc| should_keep_record(doc, config));
    let selecionados = info.all_docs.len();

    if documentos > 0 && config.xlsx_mensal {
        let consolidacao = finalizar_consolidacao(config, cst.clone(), nat.clone())?;
        numerar_linhas(&mut info.all_docs, 0);

        let tmp = paths.xlsx.with_extension("xlsx.tmp");
        write_xlsx_com_progresso(
            &tmp,
            &info.all_docs,
            &consolidacao.cst,
            &consolidacao.nat,
            config.memory_mode,
            config.dir_temporario(),
            multi,
        )?;
        fs::rename(&tmp, &paths.xlsx)?;
    }

    // Lidos na gravação das saídas, sem analisar o arquivo outra vez.
    if documentos > 0 && config.grava_detalhe() {
        gravar_docs(&paths.docs, &info.all_docs)?;
    }

    let cab = CabecalhoShard {
        cnpj_base: info.cnpj_base.to_string(),
        ano: info.periodo_de_apuracao.year(),
        mes: info.periodo_de_apuracao.month(),
        documentos,
        selecionados,
    };

    let corpo = CorpoShard {
        arquivo: arquivo.display().to_string(),
        mensagens: info.messages,
        cst: ordenar_por_chave(cst),
        nat: NatShard::from(nat),
    };

    gravar_shard(&paths.agg, &cab, &corpo)?;
    Ok(())
}

pub(super) fn mapear(
    config: &AppConfig,
    spill_dir: &Path,
    files: &[PathBuf],
    planejamento: PlanejamentoParalelo,
) -> EFDResult<()> {
    let total = files.len();
    let multi = MultiProgress::new();
    let pool = criar_pool_rayon(planejamento.threads_pool, "streaming")?;

    let inicio = Instant::now();
    processar_arquivos_em_paralelo(files, &pool, planejamento, |index, arquivo| {
        processar_arquivo(config, spill_dir, &multi, arquivo, index, total)
    })?;
    log::debug!(
        "MAP streaming: {} arquivos, {} simultâneo(s), {} threads Rayon, {:?}.",
        files.len(),
        planejamento.arquivos_simultaneos,
        planejamento.threads_pool,
        inicio.elapsed()
    );
    Ok(())
}
