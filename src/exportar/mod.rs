//! Exportação: planilha Excel e CSV.

mod excel;
mod gravar_csv;

pub(crate) use self::gravar_csv::EscritorCsv;
pub use self::{excel::*, gravar_csv::write_csv};
