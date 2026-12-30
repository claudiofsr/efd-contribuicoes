//! Recursos da máquina: RAM, estimativa de consumo, admissão e agendamento
//! dos arquivos EFD (única autoridade para os dois modos e para `--keys`).

mod agendador;
mod estimativa;
mod planejamento;
mod portao;
mod ram;

pub(crate) use self::{agendador::*, planejamento::*, ram::*};

#[cfg(test)]
#[path = "../tests/recursos_tests.rs"]
mod recursos_tests;
