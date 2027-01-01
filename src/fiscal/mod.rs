/*!
# Tipos-Valor e Regras de Identificação Fiscal

Agrupa os tipos canônicos do domínio fiscal (`Cnpj`, `Cpf`, `Chave`, `ModeloDoc`),
mantendo o núcleo aritmético `dv` encapsulado internamente neste módulo.
*/

mod aliquotas;
mod cfop;
mod chave;
mod cnpj;
mod codigo_da_situacao_tributaria;
mod codigo_do_credito;
mod cpf;
mod dv;
mod grupo_de_contas;
mod indicador_de_origem;
mod meses_do_ano;
mod modelo_doc;
mod natureza_da_base_de_calculo;
mod ncm;
mod receita_bruta;
mod tipo_de_credito;
mod tipo_de_operacao;
mod tipo_de_rateio;
mod tipo_do_item;
mod tributo;

pub use self::{
    aliquotas::*, cfop::*, chave::*, cnpj::*, codigo_da_situacao_tributaria::*,
    codigo_do_credito::*, cpf::*, dv::*, grupo_de_contas::*, indicador_de_origem::*,
    meses_do_ano::*, modelo_doc::*, natureza_da_base_de_calculo::*, ncm::*, receita_bruta::*,
    tipo_de_credito::*, tipo_de_operacao::*, tipo_de_rateio::*, tipo_do_item::*, tributo::*,
};
