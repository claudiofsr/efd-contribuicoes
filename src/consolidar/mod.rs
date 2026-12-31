//! Consolidação: filtros, somas por CST e por Natureza da BC e o relatório.

mod consolidar_por_cst;
mod consolidar_por_natureza;
mod filtrar_e_ordenar;
mod montar_relatorio;
mod segregar_receita_bruta;

pub use self::{consolidar_por_cst::*, consolidar_por_natureza::*, segregar_receita_bruta::*};
pub(crate) use self::{filtrar_e_ordenar::*, montar_relatorio::*};
