//! Tabela 4.3.1: Tipo do Item.

use std::{fmt, str::FromStr};

use serde::{Deserialize, Serialize};

use crate::{EFDError, ResultExt};

/// 4.3.1 - Tabela Tipo do Item.
#[repr(u8)]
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
pub enum TipoDoItem {
    #[serde(rename = "Mercadoria para Revenda")]
    MercadoriaParaRevenda = 0,

    #[serde(rename = "Matéria-Prima")]
    MateriaPrima = 1,

    #[serde(rename = "Embalagem")]
    Embalagem = 2,

    #[serde(rename = "Produto em Processo")]
    ProdutoEmProcesso = 3,

    #[serde(rename = "Produto Acabado")]
    ProdutoAcabado = 4,

    #[serde(rename = "Subproduto")]
    Subproduto = 5,

    #[serde(rename = "Produto Intermediário")]
    ProdutoIntermediario = 6,

    #[serde(rename = "Material de Uso e Consumo")]
    MaterialDeUsoEConsumo = 7,

    #[serde(rename = "Ativo Imobilizado")]
    AtivoImobilizado = 8,

    #[serde(rename = "Serviços")]
    Servicos = 9,

    #[serde(rename = "Outros insumos")]
    OutrosInsumos = 10,

    #[serde(rename = "Outras")]
    Outras = 99,
}

impl TipoDoItem {
    /// Converte u8 para o TipoDoItem de forma segura.
    pub const fn from_u8(cod: u8) -> Option<Self> {
        match cod {
            0 => Some(Self::MercadoriaParaRevenda),
            1 => Some(Self::MateriaPrima),
            2 => Some(Self::Embalagem),
            3 => Some(Self::ProdutoEmProcesso),
            4 => Some(Self::ProdutoAcabado),
            5 => Some(Self::Subproduto),
            6 => Some(Self::ProdutoIntermediario),
            7 => Some(Self::MaterialDeUsoEConsumo),
            8 => Some(Self::AtivoImobilizado),
            9 => Some(Self::Servicos),
            10 => Some(Self::OutrosInsumos),
            99 => Some(Self::Outras),
            _ => None,
        }
    }

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::MercadoriaParaRevenda => "Mercadoria para Revenda",
            Self::MateriaPrima => "Matéria-Prima",
            Self::Embalagem => "Embalagem",
            Self::ProdutoEmProcesso => "Produto em Processo",
            Self::ProdutoAcabado => "Produto Acabado",
            Self::Subproduto => "Subproduto",
            Self::ProdutoIntermediario => "Produto Intermediário",
            Self::MaterialDeUsoEConsumo => "Material de Uso e Consumo",
            Self::AtivoImobilizado => "Ativo Imobilizado",
            Self::Servicos => "Serviços",
            Self::OutrosInsumos => "Outros insumos",
            Self::Outras => "Outras",
        }
    }

    /// Retorna a descrição formatada com o código (ex: "09 - Serviços")
    pub fn descricao_com_codigo(&self) -> String {
        // Como 'self' é o próprio enum, ele sempre tem valor.
        // O cast (*self as u8) funciona por causa do #[repr(u8)]
        // O uso de 'self' na string funciona por causa do impl Display
        format!("{:02} - {}", *self as u8, self)
    }
}

impl FromStr for TipoDoItem {
    type Err = EFDError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s.trim() {
            "0" | "00" => Ok(Self::MercadoriaParaRevenda),
            "1" | "01" => Ok(Self::MateriaPrima),
            "2" | "02" => Ok(Self::Embalagem),
            "3" | "03" => Ok(Self::ProdutoEmProcesso),
            "4" | "04" => Ok(Self::ProdutoAcabado),
            "5" | "05" => Ok(Self::Subproduto),
            "6" | "06" => Ok(Self::ProdutoIntermediario),
            "7" | "07" => Ok(Self::MaterialDeUsoEConsumo),
            "8" | "08" => Ok(Self::AtivoImobilizado),
            "9" | "09" => Ok(Self::Servicos),
            "10" => Ok(Self::OutrosInsumos),
            "99" => Ok(Self::Outras),
            _ => Err(EFDError::KeyNotFound(s.to_string())).loc(),
        }
    }
}

// Implementação do Display usando o Serializer do Serde para exibir a descrição
impl fmt::Display for TipoDoItem {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str(self.as_str())
    }
}
