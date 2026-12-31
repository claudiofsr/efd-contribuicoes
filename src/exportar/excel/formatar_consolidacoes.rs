//! Estilo de cada linha das planilhas de consolidação.

use crate::{
    AnaliseDosCreditos, CodigoSituacaoTributaria, ConsolidacaoCST, ExcelExtension,
    NaturezaBaseCalculo::*, RowStyle,
};

impl ExcelExtension for ConsolidacaoCST {
    fn row_style(&self) -> RowStyle {
        match self.cst {
            Some(CodigoSituacaoTributaria::TotalReceitasSaidas)
            | Some(CodigoSituacaoTributaria::TotalAquisicoes) => RowStyle::Soma,

            _ => RowStyle::Default,
        }
    }
}

impl ExcelExtension for AnaliseDosCreditos {
    fn row_style(&self) -> RowStyle {
        match self.natureza_bc {
            // "Soma" - Intervalo 101 a 199 ou 300
            // Utiliza o método auxiliar para o range 101..=199 e verifica o 300 explicitamente
            Some(n) if (n.eh_soma_de_bc() || n == BaseSomaValorTotal) => RowStyle::Soma,

            // "Crédito Disponível após Descontos" (221 | 225)
            Some(CreditoAposDescontosPis | CreditoAposDescontosCofins) => RowStyle::Desconto,

            // "Saldo de Crédito Passível de Desconto ou Ressarcimento" (301 | 305)
            Some(SaldoDisponivelPis | SaldoDisponivelCofins) => RowStyle::Saldo,

            // Caso padrão (Naturezas de operação 01..18, ajustes, outros ou None)
            _ => RowStyle::Default,
        }
    }
}
