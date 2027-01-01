//! Leitura: do arquivo da EFD aos registros de cada bloco.

#[expect(dead_code, reason = "os campos espelham o leiaute do Guia Prático")]
pub mod blocos;
mod gerar_registros;
mod interpretar_linha;
mod ler_arquivo;
mod registro_sped;

pub use self::{blocos::*, interpretar_linha::*, ler_arquivo::*, registro_sped::*};
