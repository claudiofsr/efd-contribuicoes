//! Biblioteca do analisador de arquivos da EFD Contribuições.

// As etapas, na ordem em que os dados passam por elas.
mod configurar;
mod consolidar;
mod executar;
mod exportar;
mod extrair;
mod ler;

// Apoio às etapas.
mod comum;
mod erros;
mod fiscal;
mod paralelizar;

use rust_decimal::Decimal;
use rust_decimal_macros::dec;

// API pública: o domínio fiscal e o que o binário, os `examples` e os `benches` usam.
pub use self::{
    configurar::{AppConfig, Arguments, ExcelMemoryMode, OUTPUT_DIRECTORY},
    consolidar::{Chaves, Valores, obter_chaves_valores},
    erros::{EFDError, EFDResult, format_error},
    executar::{executar_chaves, executar_programa},
    extrair::DocsFiscais,
    fiscal::*,
};
// Uso interno: o compilador acusa o que ficar sem uso.
pub(crate) use self::{comum::*, consolidar::*, executar::*, exportar::*, extrair::*, ler::*};

pub const SMALL_VALUE: Decimal = dec!(0.009); // usado em fn despise_small_values; menor que um centavo
pub const DELIMITER_CHAR: char = '|';
pub const ALIQ_BASICA_PIS: Decimal = dec!(1.65);
pub const ALIQ_BASICA_COF: Decimal = dec!(7.6);
pub const DECIMAL_VALOR: usize = 2;
pub const DECIMAL_ALIQ: usize = 4;
pub const NEWLINE_BYTE: u8 = b'\n';
pub const DATE_FORMAT: &str = "%d/%m/%Y %H:%M:%S";
pub const BUFFER_CAPACITY: usize = 8 * 1024 * 1024; // 8MB

#[cfg(test)]
#[path = "testes/lib_arquitetura_testes.rs"]
mod lib_arquitetura_testes;
