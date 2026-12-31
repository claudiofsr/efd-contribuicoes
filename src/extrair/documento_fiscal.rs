//! `DocsFiscais`, a linha de detalhe, e as suas regras de negócio.

use chrono::{Datelike, NaiveDate};
use claudiofsr_lib::{CFOP_VENDA_DE_IMOBILIZADO, OUTRAS_RECEITAS_REGEX};
use compact_str::CompactString;
use rust_decimal::{Decimal, prelude::ToPrimitive};
use rust_decimal_macros::dec;
use rust_xlsxwriter::serialize_option_datetime_to_excel;
use serde::{Deserialize, Serialize, Serializer};
use std::sync::Arc;
use struct_iterable::Iterable;

use crate::{
    Chave, Cnpj, CodigoDoCredito, CodigoSituacaoTributaria, Cpf, IndicadorDeOrigem, MesesDoAno,
    ModeloDoc, NaturezaBaseCalculo, Ncm, TipoDeCredito, TipoDeOperacao, TipoDoItem,
};

/// Os derives de `serde` formatam o CSV e o Excel; os de `borsh` guardam os
/// valores sem perda nos temporários do modo `--stream`.
#[derive(
    Debug,
    Default,
    Serialize,
    Deserialize,
    borsh::BorshSerialize,
    borsh::BorshDeserialize,
    PartialEq,
    Clone,
    Iterable,
)]
pub struct DocsFiscais {
    #[serde(rename = "Linhas")]
    pub linhas: usize,

    #[serde(rename = "Arquivo da EFD Contribuições")]
    pub arquivo_efd: Arc<str>,

    #[serde(
        rename = "Nº da Linha da EFD",
        deserialize_with = "csv::invalid_option"
    )]
    pub num_linha_efd: Option<usize>,

    #[serde(
        rename = "CNPJ dos Estabelecimentos do Contribuinte",
        serialize_with = "serialize_cnpj"
    )]
    pub estabelecimento_cnpj: Arc<str>,

    #[serde(rename = "Nome do Contribuinte")]
    pub estabelecimento_nome: Option<Arc<str>>,

    #[borsh(serialize_with = "gravar_data", deserialize_with = "ler_data")]
    #[serde(
        rename = "Período de Apuração",
        serialize_with = "serialize_option_datetime_to_excel"
    )]
    pub periodo_de_apuracao: Option<NaiveDate>,

    #[serde(
        rename = "Ano do Período de Apuração",
        deserialize_with = "csv::invalid_option"
    )]
    pub ano: Option<i32>,

    #[serde(
        rename = "Trimestre do Período de Apuração",
        deserialize_with = "csv::invalid_option"
    )]
    pub trimestre: Option<u32>,

    #[serde(rename = "Mês do Período de Apuração")]
    pub mes: Option<MesesDoAno>,

    #[serde(
        rename = "Tipo de Operação",
        serialize_with = "TipoDeOperacao::serialize_agrupado"
    )]
    pub tipo_de_operacao: Option<TipoDeOperacao>,

    #[serde(rename = "Indicador de Origem")]
    pub indicador_de_origem: Option<IndicadorDeOrigem>,

    #[serde(
        rename = "Código do Tipo de Crédito",
        serialize_with = "serialize_cod_credito_opt",
        deserialize_with = "csv::invalid_option"
    )]
    pub cod_credito: Option<CodigoDoCredito>,

    #[serde(
        rename = "Tipo de Crédito",
        serialize_with = "serialize_tipo_de_credito"
    )]
    pub tipo_de_credito: Option<TipoDeCredito>,

    #[serde(rename = "Registro")]
    pub registro: Arc<str>,

    #[serde(
        rename = "Código de Situação Tributária (CST)",
        serialize_with = "serialize_cst_opt"
    )]
    pub cst: Option<CodigoSituacaoTributaria>,

    #[serde(
        rename = "Código Fiscal de Operações e Prestações (CFOP)",
        deserialize_with = "csv::invalid_option"
    )]
    pub cfop: Option<u16>,

    #[serde(
        rename = "Natureza da Base de Cálculo dos Créditos",
        serialize_with = "serialize_natureza_opt"
    )]
    pub natureza_bc: Option<NaturezaBaseCalculo>,

    #[serde(rename = "CNPJ do Participante", serialize_with = "serialize_cnpj_opt")]
    pub participante_cnpj: Option<Arc<str>>,

    #[serde(rename = "CPF do Participante", serialize_with = "serialize_cpf_opt")]
    pub participante_cpf: Option<Arc<str>>,

    #[serde(rename = "Nome do Participante")]
    pub participante_nome: Option<Arc<str>>,

    #[serde(
        rename = "Nº do Documento Fiscal",
        deserialize_with = "csv::invalid_option"
    )]
    pub num_doc: Option<usize>,

    #[serde(rename = "Chave do Documento", serialize_with = "serialize_chave_opt")]
    pub chave_doc: Option<Arc<str>>,

    #[serde(
        rename = "Modelo do Documento Fiscal",
        serialize_with = "serialize_modelo_opt"
    )]
    pub modelo_doc_fiscal: Option<Arc<str>>,

    #[serde(
        rename = "Nº do Item do Documento Fiscal",
        deserialize_with = "csv::invalid_option"
    )]
    pub num_item: Option<u16>,

    #[serde(rename = "Tipo do Item")]
    pub tipo_item: Option<TipoDoItem>,

    #[serde(rename = "Descrição do Item")]
    pub descr_item: Option<Arc<str>>,

    #[serde(rename = "Código NCM", serialize_with = "serialize_ncm_opt")]
    pub cod_ncm: Option<Arc<str>>,

    #[serde(rename = "Natureza da Operação/Prestação")]
    pub nat_operacao: Option<Arc<str>>,

    #[serde(rename = "Informação Complementar do Documento Fiscal")]
    pub complementar: Option<Arc<str>>,

    #[serde(rename = "Escrituração Contábil: Nome da Conta")]
    pub nome_da_conta: Option<Arc<str>>,

    #[borsh(serialize_with = "gravar_data", deserialize_with = "ler_data")]
    #[serde(
        rename = "Data da Emissão do Documento Fiscal",
        serialize_with = "serialize_option_datetime_to_excel"
    )]
    pub data_emissao: Option<NaiveDate>,

    #[borsh(serialize_with = "gravar_data", deserialize_with = "ler_data")]
    #[serde(
        rename = "Data da Entrada / Aquisição / Execução ou da Saída / Prestação / Conclusão",
        serialize_with = "serialize_option_datetime_to_excel"
    )]
    pub data_entrada: Option<NaiveDate>,

    #[serde(
        rename = "Valor Total do Item",
        serialize_with = "serialize_option_decimal",
        deserialize_with = "csv::invalid_option"
    )]
    pub valor_item: Option<Decimal>,

    #[serde(
        rename = "Valor da Base de Cálculo das Contribuições",
        serialize_with = "serialize_option_decimal",
        deserialize_with = "csv::invalid_option"
    )]
    pub valor_bc: Option<Decimal>,
    #[serde(
        rename = "Alíquota de PIS/PASEP (em percentual)",
        serialize_with = "serialize_option_decimal",
        deserialize_with = "csv::invalid_option"
    )]
    pub aliq_pis: Option<Decimal>,

    #[serde(
        rename = "Alíquota de COFINS (em percentual)",
        serialize_with = "serialize_option_decimal",
        deserialize_with = "csv::invalid_option"
    )]
    pub aliq_cofins: Option<Decimal>,

    #[serde(
        rename = "Valor de PIS/PASEP",
        serialize_with = "serialize_option_decimal",
        deserialize_with = "csv::invalid_option"
    )]
    pub valor_pis: Option<Decimal>,

    #[serde(
        rename = "Valor de COFINS",
        serialize_with = "serialize_option_decimal",
        deserialize_with = "csv::invalid_option"
    )]
    pub valor_cofins: Option<Decimal>,

    #[serde(
        rename = "Valor de ISS",
        serialize_with = "serialize_option_decimal",
        deserialize_with = "csv::invalid_option"
    )]
    pub valor_iss: Option<Decimal>,

    #[serde(
        rename = "Valor da Base de Cálculo de ICMS",
        serialize_with = "serialize_option_decimal",
        deserialize_with = "csv::invalid_option"
    )]
    pub valor_bc_icms: Option<Decimal>,

    #[serde(
        rename = "Alíquota de ICMS (em percentual)",
        serialize_with = "serialize_option_decimal",
        deserialize_with = "csv::invalid_option"
    )]
    pub aliq_icms: Option<Decimal>,

    #[serde(
        rename = "Valor de ICMS",
        serialize_with = "serialize_option_decimal",
        deserialize_with = "csv::invalid_option"
    )]
    pub valor_icms: Option<Decimal>,
}

/// `NaiveDate` não implementa `borsh`: vai como o número do dia.
fn gravar_data<W: borsh::io::Write>(
    data: &Option<NaiveDate>,
    saida: &mut W,
) -> borsh::io::Result<()> {
    borsh::to_writer(saida, &data.map(|d| d.num_days_from_ce()))
}

fn ler_data<R: borsh::io::Read>(entrada: &mut R) -> borsh::io::Result<Option<NaiveDate>> {
    <Option<i32> as borsh::BorshDeserialize>::deserialize_reader(entrada)?
        .map(|dias| {
            NaiveDate::from_num_days_from_ce_opt(dias)
                .ok_or_else(|| borsh::io::ErrorKind::InvalidData.into())
        })
        .transpose()
}

/// Helper function to serialize Option<Decimal> as f64 (Excel Number)
pub fn serialize_option_decimal<S>(
    value: &Option<Decimal>,
    serializer: S,
) -> Result<S::Ok, S::Error>
where
    S: Serializer,
{
    match value {
        Some(d) => {
            let float_val = d.to_f64().ok_or_else(|| {
                <S::Error as serde::ser::Error>::custom(
                    "Decimal fora do intervalo numérico do Excel",
                )
            })?;
            serializer.serialize_f64(float_val)
        }
        None => serializer.serialize_none(),
    }
}

pub fn serialize_natureza_opt<S>(
    nat_opt: &Option<NaturezaBaseCalculo>,
    serializer: S,
) -> Result<S::Ok, S::Error>
where
    S: Serializer,
{
    match nat_opt {
        Some(nat) => {
            struct Wrapper(NaturezaBaseCalculo);
            impl std::fmt::Display for Wrapper {
                fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                    self.0.write_descricao_com_codigo(f)
                }
            }
            serializer.collect_str(&Wrapper(*nat))
        }
        None => serializer.serialize_none(),
    }
}

/// Helper para serializar CodigoDoCredito como um número u16 simples para o Excel
pub fn serialize_cod_credito_opt<S>(
    val: &Option<CodigoDoCredito>,
    serializer: S,
) -> Result<S::Ok, S::Error>
where
    S: Serializer,
{
    val.map(|v| v.to_u16()).serialize(serializer)
}

pub fn serialize_cst_opt<S>(
    cst_opt: &Option<CodigoSituacaoTributaria>,
    serializer: S,
) -> Result<S::Ok, S::Error>
where
    S: Serializer,
{
    match cst_opt.filter(|cst| (1..100).contains(&cst.code())) {
        Some(cst) => {
            struct Wrapper(CodigoSituacaoTributaria);
            impl std::fmt::Display for Wrapper {
                fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                    self.0.write_descricao_com_codigo(f)
                }
            }
            serializer.collect_str(&Wrapper(cst))
        }
        None => serializer.serialize_none(),
    }
}

fn serialize_tipo_de_credito<S>(
    tipo_opt: &Option<TipoDeCredito>,
    serializer: S,
) -> Result<S::Ok, S::Error>
where
    S: Serializer,
{
    match tipo_opt {
        Some(tipo) => {
            struct Wrapper(TipoDeCredito);
            impl std::fmt::Display for Wrapper {
                fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                    self.0.write_descricao_com_codigo(f)
                }
            }
            serializer.collect_str(&Wrapper(*tipo))
        }
        None => serializer.serialize_none(),
    }
}

fn serialize_com_formatter<S, F>(valor: &str, serializer: S, escrever: F) -> Result<S::Ok, S::Error>
where
    S: Serializer,
    F: Fn(&str, &mut std::fmt::Formatter<'_>) -> std::fmt::Result,
{
    struct Wrapper<'a, F>(&'a str, F);
    impl<F> std::fmt::Display for Wrapper<'_, F>
    where
        F: Fn(&str, &mut std::fmt::Formatter<'_>) -> std::fmt::Result,
    {
        fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            (self.1)(self.0, f)
        }
    }
    serializer.collect_str(&Wrapper(valor, escrever))
}

fn serialize_com_formatter_opt<S, F>(
    valor: &Option<Arc<str>>,
    serializer: S,
    escrever: F,
) -> Result<S::Ok, S::Error>
where
    S: Serializer,
    F: Fn(&str, &mut std::fmt::Formatter<'_>) -> std::fmt::Result,
{
    match valor.as_deref() {
        Some(s) if !s.is_empty() => serialize_com_formatter(s, serializer, escrever),
        _ => serializer.serialize_none(),
    }
}

/// Serializa CNPJ formatado para exibição (CSV/XLSX/auto_fit) sem alocação intermediária.
fn serialize_cnpj<S: Serializer>(valor: &Arc<str>, serializer: S) -> Result<S::Ok, S::Error> {
    serialize_com_formatter(valor, serializer, |v, f| Cnpj::write_formatted(v, f))
}

fn serialize_cnpj_opt<S: Serializer>(
    valor: &Option<Arc<str>>,
    serializer: S,
) -> Result<S::Ok, S::Error> {
    serialize_com_formatter_opt(valor, serializer, |v, f| Cnpj::write_formatted(v, f))
}

fn serialize_cpf_opt<S: Serializer>(
    valor: &Option<Arc<str>>,
    serializer: S,
) -> Result<S::Ok, S::Error> {
    serialize_com_formatter_opt(valor, serializer, |v, f| Cpf::write_formatted(v, f))
}

fn serialize_ncm_opt<S: Serializer>(
    valor: &Option<Arc<str>>,
    serializer: S,
) -> Result<S::Ok, S::Error> {
    serialize_com_formatter_opt(valor, serializer, |v, f| Ncm::write_formatted(v, f))
}

fn serialize_chave_opt<S: Serializer>(
    valor: &Option<Arc<str>>,
    serializer: S,
) -> Result<S::Ok, S::Error> {
    serialize_com_formatter_opt(valor, serializer, |v, f| Chave::write_formatted(v, f))
}

fn serialize_modelo_opt<S: Serializer>(
    valor: &Option<Arc<str>>,
    serializer: S,
) -> Result<S::Ok, S::Error> {
    serialize_com_formatter_opt(valor, serializer, |v, f| ModeloDoc::write_formatted(v, f))
}

impl DocsFiscais {
    pub fn bloco(&self) -> char {
        self.registro.chars().next().unwrap_or('?')
    }

    /// Retorna o CNPJ Base formatado (`XX.XXX.XXX`) a partir do valor cru.
    ///
    /// Independente de ordem: não fatia um campo já formatado.
    pub fn get_cnpj_base(&self) -> CompactString {
        let mut base = CompactString::new("");
        let _ = Cnpj::format_base(&self.estabelecimento_cnpj, &mut base);
        base
    }

    /// Verifica se o campo CST está preenchido (se é um Enum válido).
    pub fn cst_valido(&self) -> bool {
        // Se foi possível fazer o parse para o Enum, ele é semanticamente válido por definição.
        self.cst.is_some()
    }

    /// Verifica se o CST é de Crédito (50-56, 60-66).
    pub fn cst_de_credito(&self) -> bool {
        // Usa o as_ref() para não consumir o valor (Copy) e aplica a lógica
        self.cst.is_some_and(|cst| cst.eh_base_de_credito())
    }

    /// Verifica se o CST é de Receita Bruta (01-09, 49).
    pub fn cst_de_receita_bruta(&self) -> bool {
        self.cst.is_some_and(|cst| cst.eh_receita_bruta(false))
    }

    pub fn natureza_da_base_de_calculo(&self) -> bool {
        self.natureza_bc.is_some_and(|n| n.eh_geradora_de_credito())
    }

    pub fn aliquota_de_receita_financeira(&self) -> bool {
        self.aliq_pis == Some(dec!(0.65)) && self.aliq_cofins == Some(dec!(4.00))
    }

    pub fn aliquota_de_receita_cumulativa(&self) -> bool {
        self.aliq_pis == Some(dec!(0.65)) && self.aliq_cofins == Some(dec!(3.00))
    }

    pub fn cfop_de_venda_de_imobilizado(&self) -> bool {
        self.cfop
            .is_some_and(|value| CFOP_VENDA_DE_IMOBILIZADO.binary_search(&value).is_ok())
    }

    pub fn entrada_de_credito(&self) -> bool {
        self.cst_de_credito()
            && self.natureza_da_base_de_calculo()
            && self.tipo_de_operacao == Some(TipoDeOperacao::Entrada)
            && self.tipo_de_credito.is_some()
    }

    pub fn operacoes_de_entrada_ou_saida(&self) -> bool {
        self.tipo_de_operacao
            .is_some_and(|t| t.is_entrada_ou_saida())
    }

    /*
    .flatten() descarta os valores None,

    .any(...) interrompe a execução logo na primeira correspondência do regex.
    */
    pub fn descricao_de_outras_receitas(&self) -> bool {
        [
            self.descr_item.as_deref(),
            self.nome_da_conta.as_deref(),
            self.complementar.as_deref(),
        ]
        .into_iter()
        .flatten()
        .any(|texto| OUTRAS_RECEITAS_REGEX.is_match(texto))
    }

    pub fn saida_de_receita_bruta(&self) -> bool {
        self.tipo_de_operacao == Some(TipoDeOperacao::Saida)
            && self.cst_de_receita_bruta()
            && !self.cfop_de_venda_de_imobilizado()
            && !self.aliquota_de_receita_financeira()
            && !self.descricao_de_outras_receitas()
    }
}

//----------------------------------------------------------------------------//
//                                   Tests                                    //
//----------------------------------------------------------------------------//
//
// cargo test -- --help
// cargo test -- --nocapture
// cargo test -- --show-output

/// Run tests with:
/// cargo test -- --show-output docs_fiscais_new_tests
#[cfg(test)]
#[path = "../tests/documento_fiscal_tests.rs"]
mod documento_fiscal_tests;
