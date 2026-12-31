//! Operações usadas por várias etapas.

mod converter_campos;
pub(crate) mod medir_ram;
mod operar_valores;

pub use self::{converter_campos::*, operar_valores::*};
