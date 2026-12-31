//! Recursos da máquina: RAM, estimativa de consumo, admissão e agendamento
//! dos arquivos EFD (única autoridade para os dois modos e para `--keys`).

mod admitir_analise;
mod agendar;
mod estimar_ram;
mod medir_ram;
mod planejar;

pub(crate) use self::{agendar::*, medir_ram::*, planejar::*};

#[cfg(test)]
#[path = "../tests/paralelizar_tests.rs"]
mod paralelizar_tests;
