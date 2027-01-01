//! Grupos de contas contábeis.

use std::{fmt, str::FromStr};

use serde::{Deserialize, Serialize};

use crate::{EFDError, ResultExt};

#[repr(u8)]
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum GrupoDeContas {
    #[serde(rename = "Contas de Ativo")]
    ContasDeAtivo = 1,

    #[serde(rename = "Contas de Passivo")]
    ContasDePassivo = 2,

    #[serde(rename = "Patrimônio Líquido")]
    PatrimonioLiquido = 3,

    #[serde(rename = "Contas de Resultado")]
    ContasDeResultado = 4,

    #[serde(rename = "Contas de Compensação")]
    ContasDeCompensacao = 5,

    #[serde(rename = "Outras")]
    Outras = 9,
}

impl FromStr for GrupoDeContas {
    type Err = EFDError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        // .trim() remove espaços em branco (ex: " 01 ")
        match s.trim() {
            "01" | "1" => Ok(Self::ContasDeAtivo),
            "02" | "2" => Ok(Self::ContasDePassivo),
            "03" | "3" => Ok(Self::PatrimonioLiquido),
            "04" | "4" => Ok(Self::ContasDeResultado),
            "05" | "5" => Ok(Self::ContasDeCompensacao),
            "09" | "9" => Ok(Self::Outras),
            _ => Err(EFDError::KeyNotFound(s.to_string())).loc(),
        }
    }
}

impl GrupoDeContas {
    /// Converte u8 para o GrupoDeContas de forma segura.
    pub const fn from_u8(cod: u8) -> Option<Self> {
        match cod {
            1 => Some(Self::ContasDeAtivo),
            2 => Some(Self::ContasDePassivo),
            3 => Some(Self::PatrimonioLiquido),
            4 => Some(Self::ContasDeResultado),
            5 => Some(Self::ContasDeCompensacao),
            9 => Some(Self::Outras),
            _ => None,
        }
    }

    /// Retorna o valor numérico (u8)
    pub const fn code(self) -> u8 {
        self as u8
    }

    /// Retorna a descrição formatada com o código (ex: "01 - Contas de Ativo")
    pub fn descricao_com_codigo(&self) -> String {
        // *self as u8 obtém o valor numérico (1, 2, 9...)
        // self (Display) obtém a descrição do #[serde(rename)]
        format!("{:02} - {}", *self as u8, self)
    }
}

// Implementação do Display usando o Serializer do Serde para exibir a descrição
impl fmt::Display for GrupoDeContas {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        // Isso utiliza o texto definido em #[serde(rename = "...")]
        self.serialize(f)
    }
}
