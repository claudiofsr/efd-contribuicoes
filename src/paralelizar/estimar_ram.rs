//! Pico de RAM esperado para cada arquivo EFD: fator fixo e calibração.

use std::{
    fs::{self, File},
    io::{BufRead, BufReader},
    path::Path,
};

use crate::comum::medir_ram::MIB;

/// Pico de RAM por byte de EFD, medido em arquivos fictícios (registros C, D, F e M).
pub(super) const RAM_POR_BYTE_EFD: u64 = 24;

/// Idem, quando cada arquivo também gera o seu Excel (`--xlsx-mensal`).
pub(super) const RAM_POR_BYTE_EFD_COM_XLSX: u64 = 30;

/// Parcela fixa de RAM por arquivo (buffers de leitura, escrita e tabelas do Bloco 0).
pub(super) const RAM_FIXA_POR_ARQUIVO: u64 = 128 * MIB;

/// Margem de segurança aplicada ao consumo medido na calibração.
pub(super) const MARGEM_DE_CALIBRACAO: f64 = 1.2;

/// Abaixo deste volume a medição é dominada por ruído e não calibra.
pub(super) const MIN_BYTES_CALIBRACAO: u64 = 64 * MIB;

/// Pico de RAM estimado para analisar um arquivo EFD.
pub(super) fn estimar_ram(path: &Path, ram_por_byte: u64) -> u64 {
    tamanho_do_arquivo(path)
        .saturating_mul(ram_por_byte)
        .saturating_add(RAM_FIXA_POR_ARQUIVO)
}

/// Consumo relativo de RAM por byte de cada bloco, em décimos (bloco C = 10),
/// medido com arquivos fictícios. Os blocos A, I e P não têm medição própria.
pub(super) fn peso_do_bloco(bloco: u8) -> u64 {
    match bloco {
        b'A' | b'D' | b'I' | b'P' => 16,
        b'F' => 23,
        b'M' => 36,
        _ => 10,
    }
}

/// Tamanho do arquivo ponderado pelo bloco de cada linha, até o registro `|9999|`.
pub(super) fn bytes_ponderados(path: &Path) -> std::io::Result<u64> {
    let mut leitor = BufReader::with_capacity(1 << 20, File::open(path)?);
    let mut linha = Vec::new();
    let mut total = 0u64;

    while leitor.read_until(b'\n', &mut linha)? > 0 {
        let peso = linha.get(1).map_or(10, |&bloco| peso_do_bloco(bloco));
        total = total.saturating_add(linha.len() as u64 * peso / 10);
        if linha.starts_with(b"|9999|") {
            break;
        }
        linha.clear();
    }
    Ok(total)
}

/// Consumo por byte ponderado, medido no arquivo de calibração.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Calibracao {
    pub(super) pico_por_byte: f64,
    pub(super) retido_por_byte: f64,
}

impl Calibracao {
    /// `antes` e `depois` são a RAM atual em torno da análise; `pico`, o máximo.
    pub(super) fn medir(antes: u64, pico: u64, depois: u64, ponderado: u64) -> Option<Self> {
        if ponderado < MIN_BYTES_CALIBRACAO || pico <= antes {
            return None;
        }
        let por_byte = |bytes: u64| {
            bytes.saturating_sub(antes) as f64 / ponderado as f64 * MARGEM_DE_CALIBRACAO
        };
        Some(Self {
            pico_por_byte: por_byte(pico),
            retido_por_byte: por_byte(depois),
        })
    }
}

pub(super) fn proporcional(bytes: u64, fator: f64) -> u64 {
    (bytes as f64 * fator).ceil() as u64
}

pub(crate) fn tamanho_do_arquivo(path: &Path) -> u64 {
    fs::metadata(path).map(|m| m.len()).unwrap_or(0)
}
