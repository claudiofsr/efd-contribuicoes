//! Correlaciona PIS e COFINS dos itens (blocos A a F, I) e do Bloco M.

use rust_decimal::Decimal;
use rust_decimal_macros::dec;
use std::{cmp::Reverse, collections::HashMap, fmt::Write, sync::Arc};

use crate::{
    CORRELACAO_COFINS_PIS, CodigoDoCredito, CodigoSituacaoTributaria, DECIMAL_VALOR, DecimalExt,
    RegistroM500, RegistroM505,
};

// ============================================================================
// SEÇÃO 5: CORRELATION MANAGER (REFACTOR)
// Gerencia a lógica de correlação PIS <-> COFINS com cache de alta performance
// e algoritmo de busca por especificidade (Best Fit).
// ============================================================================

/*
Esta implementação adota o padrão de Buckets (Baldes) com Score de Especificidade.

Em vez de tentar adivinhar a chave exata gerando múltiplas tentativas, o código agrupa
todos os candidatos possíveis sob uma chave simples (CST, Valor) e depois escolhe o
melhor candidato ("Best Fit") usando uma pontuação matemática.
*/

// ============================================================================
// CONSTANTES DE PESO (Hierarquia de Especificidade)
// ============================================================================
// A soma define a prioridade.
// Ex: (CFOP + Nat_BC_Cred + Part + Cta + Vl_BC_Cred) = 31 (Máxima especificidade)
// Ex: (Genérico) = 0 (Mínima especificidade)
pub(super) const WEIGHT_ITEM: u8 = 32;
pub(super) const WEIGHT_CFOP: u8 = 16;
pub(super) const WEIGHT_NAT_BC: u8 = 8;
pub(super) const WEIGHT_PART: u8 = 4;
pub(super) const WEIGHT_CTA: u8 = 2;
pub(super) const WEIGHT_VL_BC: u8 = 1;

/// O resultado final: alíquota e valor do PIS.
/// Mantido como Copy para evitar clones desnecessários.
#[derive(Debug, Default, Clone, Copy, PartialEq)]
pub struct CorrelationValue {
    pub aliq_pis: Option<Decimal>,
    pub vl_pis: Option<Decimal>,
}

/// Chave Primária do Hash: (CST, Valor).
/// O Decimal é normalizado para garantir consistência (10.00 == 10.0).
#[derive(Debug, Copy, Clone, Eq, PartialEq, Ord, PartialOrd, Hash)]
pub struct CorrelationKey {
    pub cst: Option<CodigoSituacaoTributaria>,
    pub vl_item: Decimal,
}

impl CorrelationKey {
    /// Construtor que garante a normalização dos dados.
    /// CST é dado opcional podendo ser None!
    /// Valor do Item é dado obrigatório!
    pub fn new(cst: Option<CodigoSituacaoTributaria>, vl_item: Option<Decimal>) -> Option<Self> {
        let mut val = vl_item?;

        // CRUCIAL: Normaliza o decimal (remove zeros à direita) para garantir hash único
        // Ex: 10.00 -> 10. Para que o hash de 10.00 seja igual ao de 10.0
        val.normalize_assign();

        Some(Self { cst, vl_item: val })
    }
}

/// Contexto usado para consulta (Query).
/// Usa REFERÊNCIAS (&str) para evitar alocações durante a busca (Zero-Copy).
///
/// NOTA: Assume-se que os dados aqui já estão normalizados (String vazia = None),
/// garantido pelo trait `StringParser`.
#[derive(Debug, Default, Clone, Copy)]
pub struct CorrelationCriteria<'a> {
    pub cod_item: Option<&'a str>, // <--- Zero-copy
    pub cfop: Option<u16>,
    pub nat_bc_cred: Option<u16>,
    pub part: Option<&'a str>,    // <--- Zero-copy
    pub cod_cta: Option<&'a str>, // <--- Zero-copy
    pub vl_bc: Option<Decimal>,
}

/// Estrutura que guarda os critérios de desempate
/// (Cod_Item, CFOP, Nat_BC_Cred, Part, Cta, Vl_BC) e o resultado (value).
///
/// Estrutura interna para armazenamento persistente.
/// Usa OWNED types (Arc<str>) para manter os dados no cache.
#[derive(Debug, Clone)]
pub(super) struct CorrelationEntry {
    // Critérios (Se Some, exige igualdade na busca)
    pub(super) cod_item: Option<Arc<str>>, // <--- Persistente
    pub(super) cfop: Option<u16>,
    pub(super) nat_bc_cred: Option<u16>,
    pub(super) part: Option<Arc<str>>,    // <--- Persistente
    pub(super) cod_cta: Option<Arc<str>>, // <--- Persistente
    pub(super) vl_bc: Option<Decimal>,

    // Resultado associado
    pub(super) value: CorrelationValue,
    pub(super) aliq_cofins: Option<Decimal>,
}

impl CorrelationEntry {
    /// Cria uma nova entrada convertendo referências para Arc (Owned).
    pub(super) fn new(criteria: CorrelationCriteria, value: CorrelationValue) -> Self {
        Self {
            cod_item: criteria.cod_item.map(Arc::from),
            cfop: criteria.cfop,
            nat_bc_cred: criteria.nat_bc_cred,
            part: criteria.part.map(Arc::from),
            cod_cta: criteria.cod_cta.map(Arc::from),
            vl_bc: criteria.vl_bc,
            value,
            aliq_cofins: None,
        }
    }

    /// Calcula o score de correlação comparando a Regra (self) com a Consulta (ctx).
    ///
    /// - self (CorrelationEntry) retém informacoes do PIS
    /// - ctx: CorrelationCriteria consulta informacoes da COFINS
    ///
    /// A lógica "Best Fit" premia a especificidade:
    /// - Se a regra define um valor e a consulta bate: Soma o peso.
    /// - Se a regra é genérica (None): Soma 0.
    /// - Se a regra define diferente da consulta: Soma 0.
    ///
    /// O resultado é que a regra com mais matches específicos terá o maior score.
    #[inline(always)]
    pub(super) fn calculate_score(&self, ctx: CorrelationCriteria) -> u8 {
        // Solução: Função interna genérica.
        // T: PartialEq permite usar '=='
        // T: Copy permite passar os valores sem 'move' ou referências desnecessárias
        fn check_match<T: PartialEq + Copy>(rule: Option<T>, query: Option<T>) -> u8 {
            // Regra: Só pontua se a regra (cache) não for genérica (is_some)
            // E se for igual ao valor consultado.
            // cast 'bool as u8' converte true -> 1, false -> 0
            (rule.is_some() && rule == query) as u8
        }

        check_match(self.cod_item.as_deref(), ctx.cod_item) * WEIGHT_ITEM
            + check_match(self.cfop, ctx.cfop) * WEIGHT_CFOP
            + check_match(self.nat_bc_cred, ctx.nat_bc_cred) * WEIGHT_NAT_BC
            + check_match(self.part.as_deref(), ctx.part) * WEIGHT_PART
            + check_match(self.cod_cta.as_deref(), ctx.cod_cta) * WEIGHT_CTA
            + check_match(self.vl_bc, ctx.vl_bc) * WEIGHT_VL_BC
    }
}

/// Garante que o fallback entre buckets nunca cruze operações incompatíveis
/// (ex.: saída tributada CST 01 com alíquota zero CST 06, ou crédito 50 com sem crédito 70).
#[inline]
pub(super) fn mesma_faixa_cst(
    cst_pis: Option<CodigoSituacaoTributaria>,
    cst_cofins: Option<CodigoSituacaoTributaria>,
) -> bool {
    match (cst_pis, cst_cofins) {
        (Some(p), Some(c)) if p == c => true,
        (Some(p), Some(c)) => matches!(
            (p.code(), c.code()),
            (1..=3 | 5, 1..=3 | 5)
                | (4 | 6..=9 | 49, 4 | 6..=9 | 49)
                | (50..=56 | 60..=66, 50..=56 | 60..=66)
                | (70..=75 | 98, 70..=75 | 98)
        ),
        (None, _) | (_, None) => true,
    }
}

/// Em buscas entre CSTs diferentes, evita casar alíquota zero de um tributo com alíquota > 0 do outro.
#[inline]
pub(super) fn aliquotas_compativeis(
    aliq_pis: Option<Decimal>,
    aliq_cofins: Option<Decimal>,
) -> bool {
    match (aliq_pis, aliq_cofins) {
        (Some(p), Some(c)) => p.is_zero() == c.is_zero(),
        _ => true,
    }
}

#[derive(Default)]
pub struct CorrelationManager {
    // Bucket Pattern:
    // Chave primária (CST + Valor) -> Lista de candidatos (Regras com CFOP, Nat_BC_Cred, Part, Cod_CTA)
    // Vec<CorrelationEntry> é uma lista de regras que compartilham o mesmo CST e Valor do Item.
    pub(super) cache: HashMap<CorrelationKey, Vec<CorrelationEntry>>,
}

impl CorrelationManager {
    pub fn clear(&mut self) {
        self.cache.clear();
    }

    /// Armazena dados de PIS para possível correlação com COFINS.
    pub fn store(
        &mut self,
        key: CorrelationKey,
        criteria: CorrelationCriteria, // informacoes obtidas dos registros
        aliq_pis: Option<Decimal>,
        vl_pis: Option<Decimal>,
    ) {
        let value = CorrelationValue { aliq_pis, vl_pis };
        let new_entry = CorrelationEntry::new(criteria, value);

        // Sempre adiciona uma nova entrada (push), criando slots disponíveis.
        // O campo 'aliq_cofins' inicia como None, indicando que o slot está livre.
        self.cache.entry(key).or_default().push(new_entry);
    }

    /// Encontra o MELHOR candidato para os dados de COFINS fornecidos (suportando N != M).
    ///
    /// Nível 1: bucket exato `(cst, vl_item)` com slot livre (`aliq_cofins.is_none()`).
    /// Nível 2: fallback tolerante a erro no mesmo pai (CST na mesma faixa, centavos em `vl_item`
    ///          ou `vl_bc` / critérios fortes), ainda exigindo slot livre.
    /// Nível 3: quando N < M (sem slots livres), reutiliza apenas `aliq_pis` de uma entrada
    ///          já pareada compatível, mantendo `vl_pis = None` para não duplicar valores.
    pub fn resolve(
        &mut self,
        cst: Option<CodigoSituacaoTributaria>,
        vl_item: Option<Decimal>,
        ctx: CorrelationCriteria,
        aliq_cofins: Option<Decimal>,
    ) -> Option<CorrelationValue> {
        let key = CorrelationKey::new(cst, vl_item)?;

        // Nível 1: caminho rápido O(1) no bucket exato com slot livre
        if let Some(bucket) = self.cache.get_mut(&key)
            && let Some(entry) = bucket
                .iter_mut()
                .filter(|entry| entry.aliq_cofins.is_none())
                .max_by_key(|entry| {
                    (
                        entry.calculate_score(ctx),
                        entry.value.aliq_pis.is_some(),
                        entry.value.vl_pis.is_some(),
                    )
                })
        {
            entry.aliq_cofins = aliq_cofins;
            return Some(entry.value);
        }

        // Nível 2: erro de escrituração em CST (na mesma faixa) ou arredondamento de vl_item / vl_bc
        let tol_centavos = dec!(0.05);
        let melhor_livre = self
            .cache
            .iter()
            .flat_map(|(&entry_key, entries)| {
                entries
                    .iter()
                    .enumerate()
                    .filter(|(_, e)| e.aliq_cofins.is_none())
                    .map(move |(idx, e)| (entry_key, idx, e))
            })
            .filter(|(entry_key, _, e)| {
                let mesmo_cst = entry_key.cst == cst;
                if !mesma_faixa_cst(entry_key.cst, cst) {
                    return false;
                }
                if !mesmo_cst && !aliquotas_compativeis(e.value.aliq_pis, aliq_cofins) {
                    return false;
                }
                let diff = (entry_key.vl_item - key.vl_item).abs();
                let vl_item_proximo = diff <= tol_centavos;
                let mesmo_vl_bc = e.vl_bc.is_some_and(|v| !v.is_zero()) && e.vl_bc == ctx.vl_bc;
                let score = e.calculate_score(ctx);
                vl_item_proximo || mesmo_vl_bc || (mesmo_cst && score > 0)
            })
            .max_by_key(|(entry_key, idx, e)| {
                let diff = (entry_key.vl_item - key.vl_item).abs();
                (
                    entry_key.cst == cst,
                    diff.is_zero(),
                    diff <= tol_centavos,
                    e.calculate_score(ctx),
                    Reverse(diff),
                    e.value.aliq_pis.is_some(),
                    e.value.vl_pis.is_some(),
                    *entry_key,
                    *idx,
                )
            })
            .map(|(entry_key, idx, _)| (entry_key, idx));

        if let Some((entry_key, idx)) = melhor_livre
            && let Some(bucket) = self.cache.get_mut(&entry_key)
            && let Some(entry) = bucket.get_mut(idx)
        {
            entry.aliq_cofins = aliq_cofins;
            return Some(entry.value);
        }

        // Nível 3 (N < M): todos os slots já foram pareados; aproveita apenas a alíquota do PIS
        // (vl_pis fica None para evitar contagem dupla em ConsolidacaoCST).
        if let Some(bucket) = self.cache.get(&key)
            && let Some(entry) = bucket
                .iter()
                .filter(|e| {
                    e.value.aliq_pis.is_some()
                        && (aliq_cofins.is_none() || e.aliq_cofins == aliq_cofins)
                })
                .max_by_key(|e| e.calculate_score(ctx))
        {
            return Some(CorrelationValue {
                aliq_pis: entry.value.aliq_pis,
                vl_pis: None,
            });
        }

        if let Some(cof_aliq) = aliq_cofins {
            return self
                .cache
                .iter()
                .flat_map(|(&entry_key, entries)| entries.iter().map(move |e| (entry_key, e)))
                .filter(|(entry_key, e)| {
                    e.value.aliq_pis.is_some()
                        && e.aliq_cofins == Some(cof_aliq)
                        && mesma_faixa_cst(entry_key.cst, cst)
                })
                .max_by_key(|&(entry_key, e)| {
                    let diff = (entry_key.vl_item - key.vl_item).abs();
                    (
                        entry_key.cst == cst,
                        diff.is_zero(),
                        e.calculate_score(ctx),
                        Reverse(diff),
                        entry_key,
                    )
                })
                .map(|(_, e)| CorrelationValue {
                    aliq_pis: e.value.aliq_pis,
                    vl_pis: None,
                });
        }

        None
    }
}

// ============================================================================
// MANAGER ESPECÍFICO PARA BLOCO M (APURAÇÃO)
// ============================================================================

/*
O código apresentado implementa corretamente o padrão "Best Fit" (Melhor Correspondência) usando
um sistema de pontuação.
Isso é superior a uma chave de hash rígida porque permite encontrar o registro PIS que mais se
assemelha ao registro COFINS, mesmo que algum campo não essencial esteja diferente
(ex: um arredondamento no valor da base ou uma divergência no CST),
desde que seja o "vencedor" na pontuação.
*/

pub(super) const PESO_NAT_BC: u8 = 10; // Maior peso: NatBC define a natureza do crédito
pub(super) const PESO_CST: u8 = 5;
pub(super) const PESO_VL_BC: u8 = 2;

/// Critérios usados tanto para armazenar (PIS) quanto para buscar (COFINS).
/// 'Copy' é barato aqui (u16 + u16 + Decimal de 128bit = ~20 bytes).
#[derive(Debug, Clone, Copy)]
pub struct CreditCriteria {
    pub nat_bc: Option<u16>,
    pub cst: Option<CodigoSituacaoTributaria>,
    pub vl_bc: Option<Decimal>,
}

impl CreditCriteria {
    /// Construtor único: garante que o Decimal esteja normalizado desde o nascimento.
    pub fn new(
        nat_bc: Option<u16>,
        cst: Option<CodigoSituacaoTributaria>,
        vl_bc: Option<Decimal>,
    ) -> Self {
        Self {
            nat_bc,
            cst,
            // Uso de .map funcional para normalizar o valor se ele existir
            vl_bc: vl_bc.map(|mut v| {
                v.normalize_assign();
                v
            }),
        }
    }

    /// Verifica se a base de cálculo é zero ou nula.
    pub fn is_zero_bc(&self) -> bool {
        self.vl_bc.is_none_or(|v| v.is_zero())
    }
}

/// Entrada armazenada no cache.
#[derive(Debug, Clone)]
pub(super) struct CreditInfo {
    pub(super) cod_cred: Option<CodigoDoCredito>, // Código do crédito original do PIS
    pub(super) criteria: CreditCriteria,
    pub(super) aliq_pis: Option<Decimal>,
    pub(super) aliq_cofins: Option<Decimal>,
}

impl CreditInfo {
    /// Retorna score mais alto para matches exatos nos campos de maior peso.
    #[inline(always)]
    pub(super) fn calculate_score(&self, query: &CreditCriteria) -> u8 {
        let mut score = 0;

        if self.criteria.nat_bc.is_some() && self.criteria.nat_bc == query.nat_bc {
            score += PESO_NAT_BC;
        }

        if self.criteria.cst.is_some() && self.criteria.cst == query.cst {
            score += PESO_CST;
        }

        // Para Valor BC, só pontuamos se houver match e o valor NÃO for zero,
        // ou se ambos forem zero mas o match for exato.
        if self.criteria.vl_bc.is_some() && self.criteria.vl_bc == query.vl_bc {
            if query.is_zero_bc() {
                score += 1; // Match de zero é fraco
            } else {
                score += PESO_VL_BC;
            }
        }
        score
    }
}

#[derive(Default, Debug)]
pub struct CreditCorrelationManager {
    /// Chave Primária: COD_CRED para busca rápida.
    pub(super) cache: HashMap<Option<CodigoDoCredito>, Vec<CreditInfo>>,
    pub correlacao_inexistente: bool,
}

impl CreditCorrelationManager {
    pub fn clear(&mut self) {
        self.cache.clear();
        self.correlacao_inexistente = false;
    }

    /// Armazena (M100/M105) - Permite duplicatas para ter vagas suficientes
    ///
    /// Informações do PIS
    pub fn store(
        &mut self,
        cod_cred: Option<CodigoDoCredito>,
        aliq_pis: Option<Decimal>,
        criteria: CreditCriteria,
    ) {
        // Adicionar nova entrada de PIS
        let info = CreditInfo {
            cod_cred,
            criteria,
            aliq_pis,
            aliq_cofins: None,
        };

        // Sempre adiciona uma nova entrada (push), criando slots disponíveis.
        // O campo 'aliq_cofins' inicia como None, indicando que o slot está livre.
        self.cache.entry(cod_cred).or_default().push(info);
    }

    /// Resolve a alíquota de PIS após leitura de registros de COFINS (M500/M505).
    /// Estratégia:
    /// 1. Tenta encontrar no bucket exato do cod_cred.
    /// 2. Se não encontrar, realiza uma busca global em todos os buckets (Fuzzy Match).
    pub fn resolve(
        &mut self,
        cofins_cod_cred: Option<CodigoDoCredito>,
        aliq_cofins: Option<Decimal>,
        query: CreditCriteria,
        messages: &mut Vec<String>,
    ) -> Option<Decimal> {
        // 1. TENTATIVA LOCAL (Mesmo COD_CRED)
        // Prefere slots de PIS ainda não pareados; se todos já estiverem pareados,
        // reutiliza apenas entradas válidas de PIS (nunca registros COFINS-only).
        if let Some(infos) = self.cache.get_mut(&cofins_cod_cred) {
            let idx = infos
                .iter()
                .enumerate()
                .filter(|(_, info)| info.aliq_pis.is_some() && info.aliq_cofins.is_none())
                .max_by_key(|(_, info)| info.calculate_score(&query))
                .or_else(|| {
                    infos
                        .iter()
                        .enumerate()
                        .filter(|(_, info)| info.aliq_pis.is_some())
                        .max_by_key(|(_, info)| info.calculate_score(&query))
                })
                .map(|(i, _)| i);

            if let Some(i) = idx {
                let entry = &mut infos[i];
                if entry.aliq_cofins.is_none() {
                    entry.aliq_cofins = aliq_cofins;
                }
                return entry.aliq_pis;
            }
        }

        // 2. Caso não encontre correlação, registra a "falha" para o relatório posterior
        self.correlacao_inexistente = true;

        // 3. Adicionar nova entrada de COFINS
        // pois não foi encontrada correlação entre PIS e Cofins
        let info = CreditInfo {
            cod_cred: cofins_cod_cred,
            criteria: query,
            aliq_pis: None, // Ausência de informação de PIS
            aliq_cofins,
        };

        self.cache.entry(cofins_cod_cred).or_default().push(info);

        let msg = format!(
            "Ausência de Correlação: COFINS cod_cred {:?} -> PIS cod_cred: None \
            (NatBC {:?}, Valor_BC_Cofins {:?})\n",
            cofins_cod_cred.map(|c| c.to_u16()),
            query.nat_bc,
            query.vl_bc
        );
        messages.push(msg);

        None
    }

    /// Gera o relatório formatado como uma String.
    pub fn generate_report(&self) -> String {
        let mut report = String::new();

        // Coletar todas as entradas e ordenar primariamente por COD_CRED do PIS
        let mut all_entries: Vec<_> = self.cache.values().flatten().collect();

        // 2. Ordenação Customizada (Dígitos finais primeiro)
        all_entries.sort_unstable_by_key(|credit_info| {
            (
                credit_info.cod_cred.map(|c| c.credito), // 1º: Tipo do crédito (Ex: 01, 08...) - O "YY" do código XYY
                credit_info.cod_cred.map(|c| c.rateio),  // 2º: Tipo de Rateio
                credit_info.criteria.nat_bc,             // 3º: Natureza da BC
                credit_info.criteria.vl_bc,              // 4º: Valor
            )
        });

        writeln!(
            report,
            "\n    === Relatório de Correlação PIS/COFINS (Bloco M) ==="
        )
        .ok();

        let mut current_cod = None;

        for entry in all_entries {
            // Se mudou o COD_CRED, imprime novo cabeçalho unificado
            if current_cod != Some(entry.cod_cred) {
                current_cod = Some(entry.cod_cred);
                let cod_str = entry.cod_cred.map_or("N/I".into(), |v| v.to_string());

                writeln!(
                    report,
                    "-------------------------------------------------------------"
                )
                .ok();
                writeln!(report, "COD_CRED: {:<4}", cod_str).ok();
            }

            let pis_aliq = entry.aliq_pis.map_or("?".into(), |v| format!("{}%", v));
            let cof_aliq = entry
                .aliq_cofins
                .map_or("N/D".into(), |v| format!("{}%", v));
            let nat_bc = entry
                .criteria
                .nat_bc
                .map_or("??".into(), |v| format!("{:>2}", v));
            let cst = entry
                .criteria
                .cst
                .map_or("??".into(), |v| format!("{:02}", v.code()));
            let valor = entry
                .criteria
                .vl_bc
                .map_or("0,00".into(), |v| v.to_formatted_string(DECIMAL_VALOR));

            writeln!(
                report,
                "   PIS: {:>6} | COFINS: {:>6} | CST: {} | NatBC: {} | ValorBC_PIS: {:>13}",
                pis_aliq, cof_aliq, cst, nat_bc, valor
            )
            .ok();
        }
        writeln!(
            report,
            "-------------------------------------------------------------\n"
        )
        .ok();
        report
    }
}

/// Tenta obter a alíquota de PIS baseada na de COFINS usando a tabela estática.
pub fn obter_pis_da_tabela_estatica(pai: &RegistroM500, filho: &RegistroM505) -> Option<Decimal> {
    let aliq_cofins = pai.aliq_cofins?;
    match CORRELACAO_COFINS_PIS.get(&aliq_cofins) {
        Some(aliq_pis) => Some(*aliq_pis),
        None => {
            log::warn!(
                "correlacionar_pis_cofins::obter_pis_da_tabela_estatica: sem correlação para aliq_cofins={aliq_cofins}; pai={pai:?}; filho={filho:?}"
            );
            None
        }
    }
}
