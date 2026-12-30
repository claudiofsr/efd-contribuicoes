//! Regras compartilhadas entre o modo padrão e o `--stream`: filtros e ordem
//! dos documentos, consolidação, texto do relatório e CSV.

mod consolidacao;
mod documentos;
mod saida_csv;

pub use self::saida_csv::write_csv;
pub(crate) use self::{consolidacao::*, documentos::*, saida_csv::EscritorCsv};
