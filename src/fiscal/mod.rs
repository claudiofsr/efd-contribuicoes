/*!
# Tipos-Valor e Regras de Identificação Fiscal

Agrupa os tipos canônicos do domínio fiscal (`Cnpj`, `Cpf`, `Chave`, `ModeloDoc`),
mantendo o núcleo aritmético `dv` encapsulado internamente neste módulo.
*/

mod cfop;
mod chave;
mod cnpj;
mod consultar_tabelas;
mod cpf;
mod dv;
mod modelo_doc;
mod ncm;

pub use self::{
    cfop::*, chave::*, cnpj::*, consultar_tabelas::*, cpf::*, dv::*, modelo_doc::*, ncm::*,
};
