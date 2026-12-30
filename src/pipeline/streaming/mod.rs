//! Modo streaming (`--stream`): processa um número ilimitado de arquivos EFD
//! com memória limitada, gerando os mesmos arquivos do modo padrão.
//!
//! MAP (paralelo): para cada arquivo -> análise -> acumuladores (somas por chave)
//! -> temporários `.agg` e `.docs` em `novo/spill` -> descarta tudo.
//!
//! REDUCE: funde os acumuladores e imprime as consolidações. Depois lê, na
//! ordem global, as linhas de detalhe que o MAP guardou e as grava no CSV e no
//! Excel, sem analisar os arquivos outra vez.

mod checkpoint;
mod mapa;
mod reducao;

use std::{io::Write, path::PathBuf};

use super::criar_diretorio;
use crate::{
    AppConfig, EFDResult, recursos::planejar_paralelismo, relatorio::print_arquivos_selecionados,
};

pub(super) fn executar(config: &AppConfig, write: &mut dyn Write) -> EFDResult<()> {
    let spill_dir = config.spill_dir();
    for dir in [&config.output_dir, &spill_dir] {
        criar_diretorio(dir)?;
    }

    checkpoint::limpar_spill(&spill_dir)?;

    let files: &[PathBuf] = &config.all_files;
    let planejamento = planejar_paralelismo(config, files);

    // Mesmo texto inicial do modo padrão (lista dos arquivos selecionados).
    print_arquivos_selecionados(files, write)?;

    log::debug!(
        "Modo streaming: {} arquivos, {} simultâneo(s), {} threads Rayon. Spill: {}",
        files.len(),
        planejamento.arquivos_simultaneos,
        planejamento.threads_pool,
        spill_dir.display()
    );

    mapa::mapear(config, &spill_dir, files, planejamento)?;

    let itens = reducao::listar_itens(&spill_dir, files)?;
    let consolidacao = reducao::consolidar_itens(config, &itens, write)?;
    reducao::gravar_saidas(
        config,
        &spill_dir,
        &itens,
        &consolidacao,
        planejamento.threads_pool,
        write,
    )
}

#[cfg(test)]
#[path = "../../tests/streaming_tests.rs"]
mod streaming_tests;
