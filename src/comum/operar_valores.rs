//! Somas, formatação para exibição e agregação de registros.

use crate::{CNPJBase, DECIMAL_VALOR, DecimalExt, Mes, MesesDoAno};
use compact_str::CompactString;
use rayon::prelude::*;
use rust_decimal::{Decimal, prelude::ToPrimitive};
use serde::Serializer;
use std::{
    collections::{HashMap, HashSet},
    fmt::Display,
    hash::Hash,
    ops::AddAssign,
};

// ==============================================================================
// Helpers de Arquivo e Serialização
// ==============================================================================

/// Helper function to serialize Decimal as f64 (Excel Number)
pub fn serialize_decimal<S>(value: &Decimal, serializer: S) -> Result<S::Ok, S::Error>
where
    S: Serializer,
{
    let float_val = value.to_f64().ok_or_else(|| {
        <S::Error as serde::ser::Error>::custom("Decimal fora do intervalo numérico do Excel")
    })?;
    serializer.serialize_f64(float_val)
}

/// Soma que preserva a ausência: só é `None` quando nenhuma parcela existe.
pub fn somar_opt(a: Option<Decimal>, b: Option<Decimal>) -> Option<Decimal> {
    a.into_iter().chain(b).reduce(|x, y| x + y)
}

/// Helper para exibir Decimal formatado em tabelas (ausente: texto vazio)
///
/// Ver `Despise::despise_small_values`, em `converter_campos`.
pub fn display_decimal<T: DecimalExt>(valor: &T) -> String {
    valor.to_formatted_string(DECIMAL_VALOR)
}

pub fn display_mes(mes: &Option<MesesDoAno>) -> String {
    match mes {
        Some(m) => (*m as u8).to_string(),
        _ => String::new(),
    }
}

pub fn display_value<T: Display>(valor: &Option<T>) -> String {
    valor.as_ref().map(|v| v.to_string()).unwrap_or_default()
}

// ==============================================================================
// Agregações e Cálculos Genéricos
// ==============================================================================

/// Consolidação Genérica (Map-Reduce) usando Rayon.
///
/// Abstrai o padrão `filter -> map -> fold -> reduce` repetido nos arquivos.
pub fn consolidar_registros<T, K, V>(
    itens: &[T],
    filter_fn: impl Fn(&T) -> bool + Sync + Send,
    mapper_fn: impl Fn(&T) -> (K, V) + Sync + Send,
) -> HashMap<K, V>
where
    T: Sync,
    K: Hash + Eq + Send,
    V: Send + AddAssign + Default,
{
    itens
        .into_par_iter()
        //.filter(|&linha| linha.operacoes_de_entrada_ou_saida()) // 1: Entrada, 2: Saída
        //.filter(|&line| !(line.cst == Some(9) && line.registro == "C170") ) // desconsiderar: CST 9 && Registro C170
        .filter(|&x| filter_fn(x))
        .map(mapper_fn)
        .fold(HashMap::new, |mut acc, (k, v)| {
            *acc.entry(k).or_default() += v;
            acc
        })
        .reduce(HashMap::new, |mut acc, map| {
            for (k, v) in map {
                *acc.entry(k).or_default() += v;
            }
            acc
        })
}

/// Realiza somas trimestrais apenas para os `cnpj_base` presentes em `cnpjs`.
pub fn realizar_somas_trimestrais_por_cnpj<K, V>(
    mapa_original: &mut HashMap<K, V>,
    cnpjs: &HashSet<CompactString>,
) where
    K: Mes + CNPJBase + Eq + Hash + Clone + Send + Sync,
    V: Clone + AddAssign + Send + Sync,
{
    somar_trimestres_com_filtro(mapa_original, |chave| {
        cnpjs.contains(&chave.get_cnpj_base())
    });
}

fn somar_trimestres_com_filtro<K, V>(
    mapa_original: &mut HashMap<K, V>,
    incluir: impl Fn(&K) -> bool + Sync,
) where
    K: Mes + Eq + Hash + Clone + Send + Sync,
    V: Clone + AddAssign + Send + Sync,
{
    let somas_mensais = mapa_original
        .par_iter()
        .filter(|(chave, _)| !chave.is_total_trimestral() && incluir(chave))
        .map(|(chave, valor)| {
            let mut chave_soma_trimestral = chave.clone();
            chave_soma_trimestral.set_mes_para_total();
            (chave_soma_trimestral, valor)
        })
        .fold(HashMap::new, |mut acc, (chave, valor)| {
            acc.entry(chave)
                .and_modify(|v| *v += valor.clone())
                .or_insert_with(|| valor.clone());
            acc
        })
        .reduce(HashMap::new, |mut mapa_a, mapa_b| {
            for (k, v) in mapa_b {
                mapa_a
                    .entry(k)
                    .and_modify(|val_a| *val_a += v.clone())
                    .or_insert(v);
            }
            mapa_a
        });

    mapa_original.extend(somas_mensais);
}

#[cfg(test)]
#[path = "../testes/comum/operar_valores_preservacao_zero_testes.rs"]
mod operar_valores_preservacao_zero_testes;

#[cfg(test)]
#[path = "../testes/comum/operar_valores_apoio_testes.rs"]
mod operar_valores_apoio_testes;
#[cfg(test)]
pub use self::operar_valores_apoio_testes::{create_a_temp_file, setup_logging};
