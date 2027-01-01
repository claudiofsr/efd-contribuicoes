//! Indicador de origem do crédito: mercado interno ou importação.

use std::{fmt, str::FromStr};

use serde::{Deserialize, Serialize};

use crate::{EFDError, EFDResult, ResultExt};

// MercadoInterno = 0, o valor = 0 pode ser omitido, mas em sistemas fiscais/contábeis,
// é boa prática manter para indicar que aqueles números são regras imutáveis.

#[repr(u8)] // Opcional: Garante que o enum caiba em um u8 na memória
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Serialize,
    Deserialize,
    borsh::BorshSerialize,
    borsh::BorshDeserialize,
)]
#[borsh(use_discriminant = false)]
pub enum IndicadorDeOrigem {
    // Valores explícitos para garantir que o Enum
    // esteja sempre alinhado com a documentação do SPED
    #[serde(rename = "Operação no Mercado Interno")]
    MercadoInterno = 0,

    #[serde(rename = "Operação de Importação")]
    Importacao = 1,
}

impl IndicadorDeOrigem {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::MercadoInterno => "Operação no Mercado Interno",
            Self::Importacao => "Operação de Importação",
        }
    }
}

impl FromStr for IndicadorDeOrigem {
    type Err = EFDError;

    fn from_str(s: &str) -> EFDResult<Self> {
        // .trim() remove espaços em branco acidentais que possam vir do arquivo
        match s.trim() {
            "0" => Ok(Self::MercadoInterno),
            "1" => Ok(Self::Importacao),
            _ => Err(EFDError::KeyNotFound(s.to_string())).loc(),
        }
    }
}

impl TryFrom<u16> for IndicadorDeOrigem {
    type Error = EFDError;

    /// Converte u16 para o IndicadorDeOrigem de forma segura
    fn try_from(cod: u16) -> EFDResult<Self> {
        match cod {
            0 => Ok(Self::MercadoInterno),
            1 => Ok(Self::Importacao),
            _ => Err(EFDError::KeyNotFound(cod.to_string())).loc(),
        }
    }
}

impl fmt::Display for IndicadorDeOrigem {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str(self.as_str())
    }
}
