//! Meses do período de apuração.

use std::{fmt, str::FromStr};

use serde::{Deserialize, Serialize};

use crate::{EFDError, EFDResult, ResultExt};

#[repr(u8)] // Opcional: Garante que o enum caiba em um u8 na memória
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
pub enum MesesDoAno {
    #[serde(rename = "Janeiro")]
    Janeiro = 1,

    #[serde(rename = "Fevereiro")]
    Fevereiro = 2,

    #[serde(rename = "Março")]
    Marco = 3,

    #[serde(rename = "Abril")]
    Abril = 4,

    #[serde(rename = "Maio")]
    Maio = 5,

    #[serde(rename = "Junho")]
    Junho = 6,

    #[serde(rename = "Julho")]
    Julho = 7,

    #[serde(rename = "Agosto")]
    Agosto = 8,

    #[serde(rename = "Setembro")]
    Setembro = 9,

    #[serde(rename = "Outubro")]
    Outubro = 10,

    #[serde(rename = "Novembro")]
    Novembro = 11,

    #[serde(rename = "Dezembro")]
    Dezembro = 12,
}

impl MesesDoAno {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Janeiro => "Janeiro",
            Self::Fevereiro => "Fevereiro",
            Self::Marco => "Março",
            Self::Abril => "Abril",
            Self::Maio => "Maio",
            Self::Junho => "Junho",
            Self::Julho => "Julho",
            Self::Agosto => "Agosto",
            Self::Setembro => "Setembro",
            Self::Outubro => "Outubro",
            Self::Novembro => "Novembro",
            Self::Dezembro => "Dezembro",
        }
    }
}

impl FromStr for MesesDoAno {
    type Err = EFDError;

    fn from_str(s: &str) -> EFDResult<Self> {
        match s.trim() {
            "1" | "01" => Ok(Self::Janeiro),
            "2" | "02" => Ok(Self::Fevereiro),
            "3" | "03" => Ok(Self::Marco),
            "4" | "04" => Ok(Self::Abril),
            "5" | "05" => Ok(Self::Maio),
            "6" | "06" => Ok(Self::Junho),
            "7" | "07" => Ok(Self::Julho),
            "8" | "08" => Ok(Self::Agosto),
            "9" | "09" => Ok(Self::Setembro),
            "10" => Ok(Self::Outubro),
            "11" => Ok(Self::Novembro),
            "12" => Ok(Self::Dezembro),
            _ => Err(EFDError::InvalidDate).loc(),
        }
    }
}

impl TryFrom<u32> for MesesDoAno {
    type Error = EFDError; // Você pode criar um erro customizado se preferir

    fn try_from(v: u32) -> EFDResult<Self> {
        match v {
            1 => Ok(Self::Janeiro),
            2 => Ok(Self::Fevereiro),
            3 => Ok(Self::Marco),
            4 => Ok(Self::Abril),
            5 => Ok(Self::Maio),
            6 => Ok(Self::Junho),
            7 => Ok(Self::Julho),
            8 => Ok(Self::Agosto),
            9 => Ok(Self::Setembro),
            10 => Ok(Self::Outubro),
            11 => Ok(Self::Novembro),
            12 => Ok(Self::Dezembro),
            _ => Err(EFDError::InvalidDate).loc(), // Retorna erro se o mês não for 1-13
        }
    }
}

// Permite usar .to_string() ou println!("{}", enum) usando a string definida no serde
impl fmt::Display for MesesDoAno {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        // Usa a implementação de Serialize para escrever a string (rename) no formatter
        self.serialize(f)
    }
}
