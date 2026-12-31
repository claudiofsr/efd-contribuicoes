//! # Geração de planilhas Excel
//!
//! Larguras por métricas reais (`ajustar_larguras`), estilos e regras de exibição (`formatar_celulas`),
//! estratégias de memória (`escolher_memoria`), bloqueio de transbordamento
//! (`impedir_transbordamento`), orquestração de dados (`montar_abas`) e escrita (`gravar_planilha`).

mod ajustar_larguras;
mod classificar_colunas;
mod escolher_memoria;
mod formatar_celulas;
mod gravar_planilha;
mod impedir_transbordamento;
mod montar_abas;

pub use ajustar_larguras::*;
pub use classificar_colunas::*;
pub use escolher_memoria::*;
pub use formatar_celulas::*;
pub use gravar_planilha::*;
pub use impedir_transbordamento::*;
pub use montar_abas::*;

#[cfg(test)]
#[path = "../../tests/comparar_xlsx_tests.rs"]
mod comparar_xlsx_tests;
