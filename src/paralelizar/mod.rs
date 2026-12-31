//! Recursos da máquina: RAM, estimativa de consumo, admissão e agendamento
//! dos arquivos EFD (única autoridade para os dois modos e para `--keys`).

mod admitir_analise;
mod agendar;
mod estimar_ram;
mod planejar;

pub(crate) use self::{agendar::*, planejar::*};

#[cfg(test)]
#[path = "../testes/paralelizar/paralelizar_testes.rs"]
mod paralelizar_testes;
