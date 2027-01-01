//! Correlação entre as alíquotas de PIS e COFINS e alíquotas de crédito presumido.

use std::{
    collections::{HashMap, HashSet},
    sync::LazyLock,
};

use rust_decimal::Decimal;
use rust_decimal_macros::dec;

use crate::{ALIQ_BASICA_COF, ALIQ_BASICA_PIS, DECIMAL_ALIQ};

// ============================================================================
// TABELA ESTÁTICA DE CORRELAÇÃO: Aliq COFINS --> Aliq PIS/PASEP
// ============================================================================

/// Tabela de correlação COFINS -> PIS (Lazy Initialization)
pub static CORRELACAO_COFINS_PIS: LazyLock<HashMap<Decimal, Decimal>> = LazyLock::new(|| {
    // Aliq COFINS --> Aliq PIS/PASEP
    [
        (dec!(0.00), dec!(1.6500)), // Alíquotas Diferenciadas
        (dec!(0.76), dec!(0.1650)),
        (dec!(1.52), dec!(0.3300)),
        (dec!(2.66), dec!(0.5775)),
        (dec!(3.80), dec!(0.8250)),
        (dec!(4.56), dec!(0.9900)),
        (dec!(5.70), dec!(1.2375)), // PIS: 1,2375 % (1,65% x 75%) e – COFINS: 5,70% (7,60% x 75%). Subcontratação Serviços de Transporte
        (dec!(6.08), dec!(1.3200)),
        (dec!(7.00), dec!(1.6500)),
        (dec!(7.60), dec!(1.6500)),
        (dec!(8.54), dec!(1.8600)), // venda pelo atacadista ao varejista ou ao consumidor final
        (dec!(9.65), dec!(2.1000)),
        (dec!(10.68), dec!(2.3200)),
        (dec!(10.80), dec!(2.3000)),
        (dec!(14.37), dec!(2.1000)),
    ]
    .into_iter()
    .collect()
});

// ============================================================================
// Crédito Presumido
// ============================================================================

// Derive(Copy, Clone) permite passar por valor (zero custo de clone).
// Decimal implementa Eq e Hash normalizando a escala (1.00 == 1.0),
// mas o arredondamento prévio na struct garante o "corte" na casa desejada.
#[derive(Debug, Copy, Clone, Eq, PartialEq, Hash)]
struct AliquotasKey {
    pis: Decimal,
    cof: Decimal,
}

impl AliquotasKey {
    /// Construtor que normaliza a precisão.
    ///
    /// #[inline] sugere ao compilador otimizar chamadas, útil pois é chamado em loop/filter.
    #[inline]
    fn new(pis: Decimal, cof: Decimal) -> Self {
        Self {
            pis: pis.round_dp(DECIMAL_ALIQ as u32),
            cof: cof.round_dp(DECIMAL_ALIQ as u32),
        }
    }
}

static ALIQUOTAS_DE_CRED_PRESUMIDO: LazyLock<HashSet<AliquotasKey>> = LazyLock::new(|| {
    [
        dec!(0.10), // Lei 12.599, Art. 5o, § 1o  # pis = 0.1650 ; confins = 0.7600 --> crédito presumido - exportação de café, produtos com ncm 0901.1
        dec!(0.12), // 3/25
        dec!(0.20), // Lei 10.925, Art. 8o, § 3o, inciso V.    # pis = 0.3300 ; confins = 1.5200
        dec!(0.35), // Lei 10.925, Art. 8o, § 3o, inciso III.  # pis = 0.5775 ; confins = 2.6600
        dec!(0.50), // Lei 10.925, Art. 8o, § 3o, inciso IV.   # pis = 0.8250 ; confins = 3.8000
        dec!(0.60), // Lei 10.925, Art. 8o, § 3o, inciso I.    # pis = 0.9900 ; confins = 4.5600
        dec!(0.80), // Lei 12.599, Art. 6o, § 2o  # pis = 1.3200 ; confins = 6.0800 --> crédito presumido - industrialização do café, aquisição dos produtos com ncm 0901.1 utilizados na elaboração dos produtos com 0901.2 e 2101.1
        dec!(1.00), // Adição de Alíquota Básica. Alguns Contribuintes usaram esta alíquota como Cred Presumido.
    ]
    .iter() // Itera sobre referências (&Decimal)
    .map(|&p| AliquotasKey::new(p * ALIQ_BASICA_PIS, p * ALIQ_BASICA_COF)) // Transforma
    .collect() // Consome em um HashSet (Zero mutabilidade explícita)
});

/// Verifica se o par de alíquotas corresponde a crédito presumido.
pub fn cred_presumido(aliq_pis: Option<Decimal>, aliq_cof: Option<Decimal>) -> bool {
    aliq_pis
        .zip(aliq_cof) // Combina Option<A> e Option<B> em Option<(A, B)>
        .is_some_and(|(pis, cof)| {
            // Cria a chave "on-the-fly" e verifica no HashSet estático
            let key = AliquotasKey::new(pis, cof);
            ALIQUOTAS_DE_CRED_PRESUMIDO.contains(&key)
        })
}
