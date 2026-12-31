//! Execução do programa: prepara o ambiente e escolhe o modo (padrão ou `--stream`).

mod analisar_arquivo;
mod extrair_chaves;
mod processar_em_fluxo;
mod processar_em_memoria;

use self::analisar_arquivo::analisar_arquivo;
pub use self::{
    analisar_arquivo::{Informacoes, analyze_one_file},
    extrair_chaves::*,
};

use std::{fs, io::Write, path::Path};

use crate::{AppConfig, DocsFiscais, EFDError, EFDResult, ResultExt};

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

#[cfg(test)]
#[path = "../testes/executar/executar_testes.rs"]
mod executar_testes;
