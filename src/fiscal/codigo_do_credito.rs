//! Código do Crédito (XYY) dos blocos M e 1.

use std::{fmt, str::FromStr};

use serde::{Deserialize, Serialize};

use crate::{EFDError, TipoDeCredito, TipoDeRateio};

/// Representa o Código do Crédito (XYY) informado nos Blocos M e 1.
/// X (centena) = Tipo de Rateio (1 a 4).
/// YY (resto)  = Tipo de Crédito (01 a 99).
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
pub struct CodigoDoCredito {
    pub rateio: TipoDeRateio,
    pub credito: TipoDeCredito,
}

impl CodigoDoCredito {
    /// Converte o código de volta para a representação numérica XYY.
    pub const fn to_u16(&self) -> u16 {
        (self.rateio as u16 * 100) + (self.credito as u16)
    }
}

impl FromStr for CodigoDoCredito {
    type Err = EFDError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        // 1. Parsing numérico inicial
        let val = s
            .trim()
            .parse::<u16>()
            .map_err(|e| EFDError::ParseIntError(e, s.to_string()))?;

        // 2. Extração dos componentes (X e YY)
        let x = val / 100;
        let yy = val % 100;

        // 3. Validação dos Enums componentes
        let rateio = TipoDeRateio::from_u16(x).ok_or_else(|| {
            EFDError::KeyNotFound(format!("Dígito de Rateio (centena) '{}' inválido", x))
        })?;

        let credito = TipoDeCredito::from_u16(yy).ok_or_else(|| {
            EFDError::KeyNotFound(format!("Dígito de Tipo de Crédito '{:02}' inválido", yy))
        })?;

        Ok(Self { rateio, credito })
    }
}

impl fmt::Display for CodigoDoCredito {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:03}", self.to_u16())
    }
}
