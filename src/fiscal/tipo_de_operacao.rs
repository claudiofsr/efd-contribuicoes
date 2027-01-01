//! Tipos de operação usados na apuração e nos ajustes.

use std::fmt;

use serde::{Deserialize, Serialize, Serializer};

/// Define o tipo de operação para fins de apuração e ajustes.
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
pub enum TipoDeOperacao {
    Entrada = 1,
    Saida = 2,
    AjusteAcrescimo = 3,   // "Ajuste de Acréscimo"
    AjusteReducao = 4,     // "Ajuste de Redução"
    DescontoNoPeriodo = 5, // "Desconto da Contribuição Apurada no Próprio Período"
    DescontoPosterior = 6, // "Desconto Efetuado em Período Posterior"
    Detalhamento = 7,
}

impl TipoDeOperacao {
    /// Converte um código numérico (`u8`) para a variante correspondente.
    pub const fn from_u8(n: u8) -> Option<Self> {
        match n {
            1 => Some(Self::Entrada),
            2 => Some(Self::Saida),
            3 => Some(Self::AjusteAcrescimo),
            4 => Some(Self::AjusteReducao),
            5 => Some(Self::DescontoNoPeriodo),
            6 => Some(Self::DescontoPosterior),
            7 => Some(Self::Detalhamento),
            _ => None,
        }
    }

    /// Nome agrupado para exibição e serialização.
    pub const fn as_str(&self) -> &'static str {
        match self {
            Self::Entrada => "Entrada",
            Self::Saida => "Saída",
            Self::AjusteAcrescimo | Self::AjusteReducao => "Ajuste",
            Self::DescontoNoPeriodo | Self::DescontoPosterior => "Desconto",
            Self::Detalhamento => "Detalhamento",
        }
    }

    /// Operações de Ajuste de Acréscimo ou de Redução.
    pub const fn is_ajuste(&self) -> bool {
        matches!(self, Self::AjusteAcrescimo | Self::AjusteReducao)
    }

    /// Operações de Desconto no Próprio Período ou em Período Posterior.
    pub const fn is_desconto(&self) -> bool {
        matches!(self, Self::DescontoNoPeriodo | Self::DescontoPosterior)
    }

    /// Operações de Entrada ou de Saída.
    pub const fn is_entrada_ou_saida(&self) -> bool {
        matches!(self, Self::Entrada | Self::Saida)
    }

    /// Serializa `Option<TipoDeOperacao>` com o rótulo agrupado (para Excel/relatórios).
    pub fn serialize_agrupado<S>(tipo_opt: &Option<Self>, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        tipo_opt.as_ref().map(Self::as_str).serialize(serializer)
    }
}

impl TryFrom<u8> for TipoDeOperacao {
    type Error = u8;

    fn try_from(value: u8) -> Result<Self, Self::Error> {
        Self::from_u8(value).ok_or(value)
    }
}

impl From<TipoDeOperacao> for u8 {
    fn from(value: TipoDeOperacao) -> Self {
        value as u8
    }
}

impl fmt::Display for TipoDeOperacao {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}
