//! Grupos da receita bruta, segundo o CST.

use std::fmt;

use serde::{Deserialize, Serialize};

#[derive(Debug, Eq, PartialEq, Ord, PartialOrd, Copy, Clone, Hash, Serialize, Deserialize)]
pub enum ReceitaBruta {
    /// CSTs 01, 02, 03, 05 (Tributadas no Mercado Interno)
    #[serde(rename = "Receita Bruta Não-Cumulativa - Tributada no Mercado Interno")]
    RbnTrmi,

    /// CSTs 04, 06, 07, 09, 49 (Não Tributada no Mercado Interno por padrão)
    #[serde(rename = "Receita Bruta Não-Cumulativa - Não Tributada no Mercado Interno")]
    RbnNtmi,

    /// CST 08 (Sem Incidência / Exportação por padrão)
    #[serde(rename = "Receita Bruta Não-Cumulativa - Exportação")]
    RbnExpo,

    #[serde(rename = "Receita Bruta Não Cumulativa Total")]
    RbncTot,

    #[serde(rename = "Receita Bruta Cumulativa")]
    RbCumul,

    #[serde(rename = "Receita Bruta Total")]
    RbTotal,
}

impl fmt::Display for ReceitaBruta {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        self.serialize(f)
    }
}
