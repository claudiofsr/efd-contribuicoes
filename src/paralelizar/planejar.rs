//! Quantos arquivos em paralelo, com que orçamento e em qual pool de threads.

use std::{path::PathBuf, thread};

use super::estimar_ram::{RAM_POR_BYTE_EFD, RAM_POR_BYTE_EFD_COM_XLSX, estimar_ram};
use crate::{
    AppConfig, EFDError, EFDResult,
    comum::medir_ram::{FRACAO_MAX_RAM_DISPONIVEL, formatar_bytes, limitar_ram, ram_do_sistema},
};

/// Teto da retenção por byte ponderado no modo padrão. A RAM residente medida
/// inclui o que o alocador ainda não devolveu; com os documentos de 8 meses
/// reais o pico total ficou em 3,3 vezes o tamanho dos arquivos.
pub(super) const RETIDO_MAXIMO_POR_BYTE: u64 = 4;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PlanejamentoParalelo {
    /// Threads do pool Rayon (todas as CPUs), compartilhadas pelos arquivos.
    pub threads_pool: usize,
    /// Nº máximo de arquivos EFD analisados ao mesmo tempo (`--jobs`/CPUs).
    /// A admissão efetiva ainda obedece às reservas de RAM.
    pub arquivos_simultaneos: usize,
    /// Teto, em bytes, para a soma das reservas de RAM dos arquivos em voo.
    pub orcamento_ram: u64,
    /// Fator de estimativa do pico de RAM por byte de EFD.
    pub ram_por_byte: u64,
    /// Teto da RAM que cada arquivo analisado mantém, por byte ponderado
    /// (zero quando nada é mantido: `--stream` e `--keys`).
    pub retido_maximo: u64,
}

/// Limite máximo utilizável de RAM em bytes: 90% da RAM disponível.
pub(crate) fn orcamento_utilizavel(config: &AppConfig) -> u64 {
    limitar_ram(config.max_ram_bytes)
}

/// Decide o nº de threads do pool Rayon e o teto de arquivos simultâneos.
///
/// As threads usam sempre todas as CPUs; `--jobs` limita somente os arquivos em
/// paralelo: `min(n_arquivos, --jobs)`, com o nº de CPUs como padrão.
/// A admissão efetiva em tempo de execução ainda respeita as reservas de RAM.
pub(crate) fn planejar_paralelismo(config: &AppConfig, files: &[PathBuf]) -> PlanejamentoParalelo {
    let threads_pool = thread::available_parallelism().map_or(1, |n| n.get());

    let arquivos_simultaneos = files.len().min(config.jobs.unwrap_or(threads_pool)).max(1);

    if let Some(ram) = ram_do_sistema() {
        log::debug!(
            "RAM: total {}, disponível {}; reserva implícita {} (1 − {:.0}%). \
             Paralelismo: {} arquivo(s) simultâneo(s) (teto --jobs/CPUs), {} threads Rayon.",
            formatar_bytes(ram.total),
            formatar_bytes(ram.disponivel),
            formatar_bytes(((ram.total as f64) * (1.0 - FRACAO_MAX_RAM_DISPONIVEL)).ceil() as u64),
            FRACAO_MAX_RAM_DISPONIVEL * 100.0,
            arquivos_simultaneos,
            threads_pool
        );
    } else {
        log::debug!(
            "Paralelismo: {} arquivo(s) simultâneo(s), {} threads Rayon \
             (RAM não detectada; admissão sem bloqueio por pressão).",
            arquivos_simultaneos,
            threads_pool
        );
    }

    let orcamento_ram = orcamento_utilizavel(config);
    let ram_por_byte = if config.stream && config.xlsx_mensal {
        RAM_POR_BYTE_EFD_COM_XLSX
    } else {
        RAM_POR_BYTE_EFD
    };

    if let Some(maior) = files.iter().map(|f| estimar_ram(f, ram_por_byte)).max()
        && maior > orcamento_ram
    {
        log::warn!(
            "O maior arquivo pode exigir {} de RAM (orçamento: {}); ele será analisado sozinho.",
            formatar_bytes(maior),
            formatar_bytes(orcamento_ram)
        );
    }

    PlanejamentoParalelo {
        threads_pool,
        arquivos_simultaneos,
        orcamento_ram,
        ram_por_byte,
        retido_maximo: if config.stream || config.keys {
            0
        } else {
            RETIDO_MAXIMO_POR_BYTE
        },
    }
}

/// Cria um pool Rayon nomeado e limitado a `threads` workers.
pub(crate) fn criar_pool_rayon(threads: usize, contexto: &str) -> EFDResult<rayon::ThreadPool> {
    let threads = threads.max(1);
    rayon::ThreadPoolBuilder::new()
        .num_threads(threads)
        .build()
        .map_err(|erro| {
            EFDError::Other(format!(
                "não foi possível criar pool {contexto} ({threads} workers): {erro}"
            ))
        })
}
