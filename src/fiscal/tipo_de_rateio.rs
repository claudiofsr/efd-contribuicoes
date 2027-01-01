//! Tipo de rateio: a centena do Código do Crédito.

use std::fmt;

use serde::{Deserialize, Serialize};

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
pub enum TipoDeRateio {
    #[serde(rename = "Receita Bruta Não Cumulativa: Tributada no Mercado Interno")]
    RecBrutaNCumTribMercInterno = 1,

    #[serde(rename = "Receita Bruta Não Cumulativa: Não Tributada no Mercado Interno")]
    RecBrutaNCumNTribMercInterno = 2,

    #[serde(rename = "Receita Bruta Não Cumulativa: de Exportação")]
    RecBrutaNCumDeExportacao = 3,

    #[serde(rename = "Receita Bruta Cumulativa")]
    RecBrutaCumulativa = 4,
}

impl TipoDeRateio {
    /// Converte u16 para o TipoDeRateio de forma segura
    pub const fn from_u16(cod: u16) -> Option<Self> {
        match cod {
            1 => Some(Self::RecBrutaNCumTribMercInterno),
            2 => Some(Self::RecBrutaNCumNTribMercInterno),
            3 => Some(Self::RecBrutaNCumDeExportacao),
            4 => Some(Self::RecBrutaCumulativa),
            _ => None,
        }
    }

    /// Converte o código de crédito (ex: 101, 205) para o Enum correspondente.
    /// Baseado na regra: cod / 100.
    pub fn from_codigo_credito(cod: u16) -> Option<Self> {
        Self::from_u16(cod / 100)
    }
}

impl fmt::Display for TipoDeRateio {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        self.serialize(f)
    }
}
