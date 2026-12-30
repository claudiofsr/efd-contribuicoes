//! Portão de admissão: reservas de RAM e teto de arquivos em andamento.

use std::{
    sync::{Condvar, Mutex, MutexGuard},
    thread,
    time::Duration,
};

use super::ram::{formatar_bytes, sob_pressao_ram};

struct EstadoAdmissao {
    em_voo: usize,
    reservado: u64,
    /// RAM que os arquivos já analisados continuam ocupando.
    retido: u64,
    abortar: bool,
}

/// Portão de admissão por RAM: serializa a checagem do orçamento com a reserva
/// (evita corrida TOCTOU) e acorda threads em espera imediatamente ao concluir
/// um arquivo ou abortar por erro.
pub(super) struct PortaoRam {
    orcamento: u64,
    /// Teto de arquivos admitidos ao mesmo tempo (`--jobs`).
    maximo: usize,
    estado: Mutex<EstadoAdmissao>,
    condvar: Condvar,
}

pub(super) struct GuardaEmVoo<'a> {
    portao: &'a PortaoRam,
    reserva: u64,
}

impl Drop for GuardaEmVoo<'_> {
    fn drop(&mut self) {
        let mut estado = self.portao.travar();
        estado.em_voo = estado.em_voo.saturating_sub(1);
        estado.reservado = estado.reservado.saturating_sub(self.reserva);
        self.portao.condvar.notify_all();
    }
}

impl PortaoRam {
    pub(super) fn new(orcamento: u64, maximo: usize) -> Self {
        Self {
            orcamento,
            maximo: maximo.max(1),
            estado: Mutex::new(EstadoAdmissao {
                em_voo: 0,
                reservado: 0,
                retido: 0,
                abortar: false,
            }),
            condvar: Condvar::new(),
        }
    }

    fn travar(&self) -> MutexGuard<'_, EstadoAdmissao> {
        self.estado
            .lock()
            .expect("mutex de admissão não deve ser envenenado")
    }

    pub(super) fn reter(&self, bytes: u64) {
        let mut estado = self.travar();
        estado.retido = estado.retido.saturating_add(bytes);
    }

    pub(super) fn esta_abortado(&self) -> bool {
        self.travar().abortar
    }

    pub(super) fn abortar(&self) {
        self.travar().abortar = true;
        self.condvar.notify_all();
    }

    /// Aguarda haver vaga, `reserva` caber no orçamento e não haver pressão de RAM.
    /// Sem arquivos em voo admite sempre (progresso garantido).
    ///
    /// A checagem de pressão lê `/proc` (I/O) e por isso roda FORA do mutex,
    /// evitando serializar as threads em espera em acesso a disco. O orçamento
    /// segue sendo validado sob a trava, com reavaliação a cada despertar do
    /// `Condvar`; a leitura de `em_voo` é apenas um snapshot para decidir se a
    /// checagem de pressão é necessária.
    pub(super) fn tentar_admitir(&self, reserva: u64) -> Option<GuardaEmVoo<'_>> {
        loop {
            // Snapshot barato do estado, sem I/O.
            let em_voo = {
                let estado = self.travar();
                if estado.abortar {
                    return None;
                }
                estado.em_voo
            };

            // I/O de pressão fora do mutex; só com arquivos em voo
            // (sem arquivos em voo o progresso é garantido, como antes).
            if em_voo > 0 && sob_pressao_ram() {
                thread::sleep(Duration::from_millis(200));
                continue;
            }

            let mut estado = self.travar();
            if estado.abortar {
                return None;
            }
            let comprometido = estado
                .reservado
                .saturating_add(estado.retido)
                .saturating_add(reserva);
            if estado.em_voo > 0 && (estado.em_voo >= self.maximo || comprometido > self.orcamento)
            {
                let (guard, _) = self
                    .condvar
                    .wait_timeout(estado, Duration::from_millis(200))
                    .expect("mutex de admissão não deve ser envenenado");
                estado = guard;
                continue;
            }

            estado.em_voo += 1;
            estado.reservado = estado.reservado.saturating_add(reserva);
            log::debug!(
                "Análise admitida: reserva {}; em análise {} ({}); retido {}.",
                formatar_bytes(reserva),
                estado.em_voo,
                formatar_bytes(estado.reservado),
                formatar_bytes(estado.retido),
            );
            return Some(GuardaEmVoo {
                portao: self,
                reserva,
            });
        }
    }
}
