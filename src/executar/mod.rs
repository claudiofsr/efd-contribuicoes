//! Execução do programa: prepara o ambiente e escolhe o modo (padrão ou `--stream`).

mod extrair_chaves;
mod processar_em_fluxo;
mod processar_em_memoria;

pub use self::extrair_chaves::*;

use std::{fs, io::Write, path::Path};

use indicatif::MultiProgress;

use crate::{
    AppConfig, DocsFiscais, EFDError, EFDResult, Informacoes, ResultExt, analyze_one_file,
};

pub fn executar_programa(config: &AppConfig, write: &mut dyn Write) -> EFDResult<Vec<DocsFiscais>> {
    if let Some(dir) = &config.tmp_dir {
        preparar_dir_temporario(dir)?;
    }

    if config.stream {
        processar_em_fluxo::executar(config, write)?;
        return Ok(Vec::new());
    }

    processar_em_memoria::executar(config, write)
}

fn criar_diretorio(dir: &Path) -> EFDResult<()> {
    fs::create_dir_all(dir)
        .map_loc(|e| EFDError::DirectoryCreationFailed(dir.display().to_string(), e))?;
    Ok(())
}

/// Falha antes da análise se não for possível gravar em `--tmp-dir`.
fn preparar_dir_temporario(dir: &Path) -> EFDResult<()> {
    fs::create_dir_all(dir)
        .and_then(|()| tempfile::tempfile_in(dir))
        .map_loc(|e| EFDError::InOut {
            source: e,
            path: dir.to_path_buf(),
        })?;
    Ok(())
}

/// Análise de um arquivo, com o seu nome no erro.
fn analisar_arquivo(
    multi: &MultiProgress,
    arquivo: &Path,
    index: usize,
    total: usize,
) -> EFDResult<Informacoes> {
    analyze_one_file(multi, arquivo, index, total).map_loc(|error| EFDError::AnalyzeFileError {
        source: Box::new(error),
        arquivo: arquivo.to_path_buf(),
    })
}

#[cfg(test)]
#[path = "../tests/executar_tests.rs"]
mod executar_tests;
