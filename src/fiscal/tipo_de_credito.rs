//! Tipo de crédito: as dezenas e unidades do Código do Crédito.

use std::fmt;

use serde::{Deserialize, Serialize};

use crate::NaturezaBaseCalculo;

#[repr(u16)]
#[derive(
    Debug,
    Clone,
    Copy,
    Eq,
    PartialEq,
    Ord,
    PartialOrd,
    Hash,
    Serialize,
    Deserialize,
    borsh::BorshSerialize,
    borsh::BorshDeserialize,
)]
#[borsh(use_discriminant = false)]
pub enum TipoDeCredito {
    #[serde(rename = "Alíquota Básica")]
    AliquotaBasica = 1,

    #[serde(rename = "Alíquotas Diferenciadas")]
    AliquotasDiferenciadas = 2,

    #[serde(rename = "Alíquota por Unidade de Produto")]
    AliquotaPorUnidadeProduto = 3,

    #[serde(rename = "Estoque de Abertura")]
    EstoqueAbertura = 4,

    #[serde(rename = "Aquisição Embalagens para Revenda")]
    AquisicaoEmbalagens = 5,

    #[serde(rename = "Presumido da Agroindústria")]
    PresumidoAgroindustria = 6,

    #[serde(rename = "Outros Créditos Presumidos")]
    OutrosCreditosPresumidos = 7,

    #[serde(rename = "Importação")]
    Importacao = 8,

    #[serde(rename = "Atividade Imobiliária")]
    AtividadeImobiliaria = 9,

    #[serde(rename = "Outros")]
    Outros = 99,
}

impl TipoDeCredito {
    /// Retorna o valor numérico do TipoDeCredito (ex: 1, ..., 9, 99).
    pub const fn code(self) -> u16 {
        self as u16
    }

    /// Converte u16 para o TipoDeCredito de forma segura
    pub const fn from_u16(cod: u16) -> Option<Self> {
        match cod {
            1 => Some(Self::AliquotaBasica),
            2 => Some(Self::AliquotasDiferenciadas),
            3 => Some(Self::AliquotaPorUnidadeProduto),
            4 => Some(Self::EstoqueAbertura),
            5 => Some(Self::AquisicaoEmbalagens),
            6 => Some(Self::PresumidoAgroindustria),
            7 => Some(Self::OutrosCreditosPresumidos),
            8 => Some(Self::Importacao),
            9 => Some(Self::AtividadeImobiliaria),
            99 => Some(Self::Outros),
            _ => None,
        }
    }

    #[rustfmt::skip]
    /// Mapeia o Tipo de Crédito para sua respectiva Natureza de Soma (Base de Cálculo)
    pub fn para_natureza_soma(&self) -> Option<NaturezaBaseCalculo> {
        match self {
            Self::AliquotaBasica => Some(NaturezaBaseCalculo::BaseSomaAliquotaBasica),
            Self::AliquotasDiferenciadas => Some(NaturezaBaseCalculo::BaseSomaAliquotasDiferenciadas),
            Self::AliquotaPorUnidadeProduto => Some(NaturezaBaseCalculo::BaseSomaAliquotaUnidade),
            Self::EstoqueAbertura => Some(NaturezaBaseCalculo::BaseSomaEstoqueAbertura),
            Self::AquisicaoEmbalagens => Some(NaturezaBaseCalculo::BaseSomaAquisicaoEmbalagens),
            Self::PresumidoAgroindustria => Some(NaturezaBaseCalculo::BaseSomaPresumidoAgroindustria),
            Self::OutrosCreditosPresumidos => Some(NaturezaBaseCalculo::BaseSomaOutrosCreditosPresumidos),
            Self::Importacao => Some(NaturezaBaseCalculo::BaseSomaImportacao),
            Self::AtividadeImobiliaria => Some(NaturezaBaseCalculo::BaseSomaAtividadeImobiliaria),
            Self::Outros => Some(NaturezaBaseCalculo::BaseSomaOutros),
        }
    }

    /// Converte o código de crédito (ex: 101, 205) para o Enum correspondente.
    /// Baseado na regra: cod % 100.
    pub fn from_codigo_credito(cod: u16) -> Option<Self> {
        Self::from_u16(cod % 100)
    }

    /// Escreve `"CC - Descrição"` em qualquer `fmt::Write` sem alocar.
    pub fn write_descricao_com_codigo(&self, f: &mut impl fmt::Write) -> fmt::Result {
        write!(f, "{:02} - {}", *self as u16, self)
    }

    /// Retorna a descrição formatada com o código (ex: "01 - Alíquota Básica")
    pub fn descricao_com_codigo(&self) -> String {
        let mut s = String::new();
        let _ = self.write_descricao_com_codigo(&mut s);
        s
    }
}

// Implementação do Display usando o Serializer do Serde para exibir a descrição
impl fmt::Display for TipoDeCredito {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        self.serialize(f)
    }
}

#[cfg(test)]
#[path = "../testes/fiscal/tipo_de_credito_testes.rs"]
mod tipo_de_credito_testes;
