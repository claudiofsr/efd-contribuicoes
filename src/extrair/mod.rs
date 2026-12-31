//! Extração: dos registros da EFD às linhas de detalhe (`DocsFiscais`).

mod converter_apuracao;
mod correlacionar_pis_cofins;
mod documento_fiscal;
mod gerar_ligacoes;
mod ligar_registros;
mod montar_contexto;
mod montar_documento;
mod percorrer_blocos;

use self::montar_documento::*;
pub use self::{
    correlacionar_pis_cofins::*, documento_fiscal::*, ligar_registros::*, montar_contexto::*,
    percorrer_blocos::*,
};

#[cfg(test)]
#[path = "../testes/extrair/extrair_documentos_testes.rs"]
mod extrair_documentos_testes;

#[cfg(test)]
#[path = "../testes/extrair/extrair_regressao_leitura_testes.rs"]
mod extrair_regressao_leitura_testes;
