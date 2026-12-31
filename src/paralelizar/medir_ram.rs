//! RAM do sistema e do processo. Toda a dependência de `sysinfo` fica aqui.

use std::fs;

use sysinfo::System;

use crate::AppConfig;

pub(crate) const KIB: u64 = 1024;

pub(crate) const MIB: u64 = 1024 * KIB;

pub(crate) const GIB: u64 = 1024 * MIB;

/// Fração máxima da RAM disponível que pode ser utilizada (90%).
///
/// Única autoridade de limite de RAM do projeto. A reserva implícita é
/// `total × (1 − FRACAO_MAX_RAM_DISPONIVEL)` (10% da RAM total).
pub(crate) const FRACAO_MAX_RAM_DISPONIVEL: f64 = 0.90;

/// Usado quando a RAM não pode ser detectada (conservador).
const RAM_SEM_DETECCAO: u64 = GIB;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct RamDoSistema {
    /// RAM total (limitada pelo cgroup, se houver), em bytes.
    pub total: u64,
    /// RAM disponível agora (inclui cache reclamável), em bytes.
    pub disponivel: u64,
}

pub(crate) fn formatar_bytes(bytes: u64) -> String {
    if bytes >= GIB {
        format!("{:.2} GiB", bytes as f64 / GIB as f64)
    } else if bytes >= MIB {
        format!("{:.2} MiB", bytes as f64 / MIB as f64)
    } else if bytes >= KIB {
        format!("{:.1} KiB", bytes as f64 / KIB as f64)
    } else {
        format!("{bytes} B")
    }
}

/// Lê a RAM do sistema. Em Linux dentro de contêiner (cgroup), respeita o limite do cgroup.
pub(crate) fn ram_do_sistema() -> Option<RamDoSistema> {
    let mut sistema = System::new().ok()?;
    sistema.refresh_memory();
    let mut total = sistema.total_memory();
    let mut disponivel = sistema.available_memory();

    // `cgroup_limits` só existe em Linux (retorna None nos demais sistemas).
    if let Some(cgroup) = sistema.cgroup_limits()
        && cgroup.total_memory > 0
    {
        total = total.min(cgroup.total_memory);
        disponivel = disponivel.min(cgroup.free_memory);
    }

    disponivel = disponivel.min(total);
    (total > 0).then_some(RamDoSistema { total, disponivel })
}

/// Orçamento bruto de RAM disponível em bytes. Não eleva uma disponibilidade
/// baixa para 1 GiB: o planejamento posterior deve trabalhar com o limite real.
pub(super) fn orcamento_bruto(ram: Option<RamDoSistema>) -> u64 {
    ram.map_or(RAM_SEM_DETECCAO, |memoria| {
        memoria.disponivel.min(memoria.total)
    })
}

/// Orçamento de RAM disponível detectada pelo sistema, em bytes
/// (ou 1 GiB conservador se a detecção falhar).
pub(crate) fn orcamento_de_ram() -> u64 {
    match ram_do_sistema() {
        Some(ram) => orcamento_bruto(Some(ram)),
        None => {
            log::warn!(
                "Não foi possível detectar a RAM do sistema: usando {} GiB.",
                RAM_SEM_DETECCAO / GIB
            );
            orcamento_bruto(None)
        }
    }
}

/// Limite máximo utilizável de RAM em bytes: 90% da RAM disponível.
pub(crate) fn orcamento_utilizavel(config: &AppConfig) -> u64 {
    limitar_ram(config.max_ram_bytes)
}

/// Teto de 90% aplicado a um orçamento de RAM em bytes.
pub(super) fn limitar_ram(bytes: u64) -> u64 {
    (bytes as f64 * FRACAO_MAX_RAM_DISPONIVEL).floor() as u64
}

/// Sob pressão quando a RAM disponível cai abaixo da reserva implícita:
/// `total × (1 − FRACAO_MAX_RAM_DISPONIVEL)`.
///
/// Única regra de pressão; não há piso absoluto adicional.
pub(crate) fn sob_pressao_ram() -> bool {
    match ram_do_sistema() {
        Some(ram) if ram.total > 0 => {
            let reserva = ((ram.total as f64) * (1.0 - FRACAO_MAX_RAM_DISPONIVEL)).ceil() as u64;
            ram.disponivel < reserva
        }
        // Sem detecção: não bloqueia por RAM (o teto de arquivos simultâneos
        // continua limitado por CPU/`--jobs`).
        _ => false,
    }
}

/// RAM do processo, em bytes.
#[derive(Debug, Clone, Copy)]
pub(super) struct RamDoProcesso {
    pub(super) atual: u64,
    pub(super) pico: u64,
}

/// Lê `VmRSS` e `VmHWM` (somente Linux; `None` mantém o fator fixo).
pub(super) fn ram_do_processo() -> Option<RamDoProcesso> {
    let status = fs::read_to_string("/proc/self/status").ok()?;
    let campo = |nome: &str| {
        let linha = status.lines().find_map(|l| l.strip_prefix(nome))?;
        let kib: u64 = linha.split_whitespace().next()?.parse().ok()?;
        Some(kib * KIB)
    };
    Some(RamDoProcesso {
        atual: campo("VmRSS:")?,
        pico: campo("VmHWM:")?,
    })
}
