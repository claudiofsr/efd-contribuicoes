//! Tributos apurados: PIS/PASEP e COFINS.

use std::fmt;

use serde::{Deserialize, Serialize};

/**
Representa os tributos federais analisados na EFD Contribuições.

Tributos (Contribuições):

- PIS/PASEP
- COFINS
*/
#[derive(Debug, Eq, PartialEq, Ord, PartialOrd, Copy, Clone, Hash, Serialize, Deserialize)]
pub enum Tributo {
    #[serde(rename = "PIS/PASEP")]
    Pis,
    #[serde(rename = "COFINS")]
    Cofins,
}

impl Tributo {
    /// Identifica o tributo a partir do código do registro SPED (Bloco M / Bloco 1).
    pub fn from_registro(registro: &str) -> Option<Self> {
        match registro {
            "M100" | "1100" => Some(Self::Pis),
            "M500" | "1500" => Some(Self::Cofins),
            _ => None,
        }
    }
}

// https://docs.rs/serde/latest/serde/ser/trait.Serializer.html#method.collect_str
impl fmt::Display for Tributo {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        self.serialize(f)
    }
}
