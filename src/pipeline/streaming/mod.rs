//! Modo streaming (`--stream`): processa um número ilimitado de arquivos EFD
//! com memória limitada, gerando os mesmos arquivos do modo padrão.
//!
//! MAP (paralelo): para cada arquivo -> análise -> acumuladores (somas por chave)
//! -> temporário `.agg` em `novo/spill` -> descarta tudo.
//!
//! REDUCE: funde os acumuladores e imprime as consolidações. Depois relê os
//! arquivos (em paralelo, enquanto couberem na RAM) e grava, na ordem global,
//! o detalhe no CSV e no Excel.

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

    let estimativas = mapa::mapear(config, &spill_dir, files, planejamento)?;

    let itens = reducao::listar_itens(&spill_dir, files)?;
    let consolidacao = reducao::consolidar_itens(config, &itens, write)?;
    reducao::gravar_saidas(
        config,
        &itens,
        &consolidacao,
        planejamento,
        &estimativas,
        write,
    )
}

#[cfg(test)]
#[path = "../../tests/streaming_tests.rs"]
mod streaming_tests;
