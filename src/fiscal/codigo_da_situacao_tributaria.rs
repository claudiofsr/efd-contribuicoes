//! Tabela 4.3.4: Código da Situação Tributária (CST) de PIS/COFINS.

use std::{fmt, str::FromStr};

use serde::{Deserialize, Serialize};

use crate::{EFDError, ReceitaBruta, ResultExt, TipoDeOperacao};

/// 4.3.4 - Tabela Código da Situação Tributária (CST) para PIS/COFINS.
///
/// - CSTs oficiais vão de 1 a 99.
///
/// - CSTs fictícios vão de 490 a 980.
///
/// **Mnemônicos Adotados:**
/// - `Oper` -> Operação | `Trib` -> Tributável | `Aliq` -> Alíquota
/// - `Rec` -> Receita | `Cred` -> Crédito | `MI` -> Mercado Interno
/// - `Exp` -> Exportação | `Aq` -> Aquisição | `ST` -> Subst. Tributária
#[repr(u16)]
#[derive(
    Debug,
    Clone,
    Copy,
    Ord,
    PartialOrd,
    Eq,
    PartialEq,
    Hash,
    Serialize,
    Deserialize,
    borsh::BorshSerialize,
    borsh::BorshDeserialize,
)]
#[borsh(use_discriminant = false)]
pub enum CodigoSituacaoTributaria {
    // --- Saídas (01-49) ---
    /// Operação Tributável com Alíquota Básica
    #[serde(rename = "Operação Tributável com Alíquota Básica")]
    OperTribAliqBasica = 1,

    /// Operação Tributável com Alíquota Diferenciada
    #[serde(rename = "Operação Tributável com Alíquota Diferenciada")]
    OperTribAliqDif = 2,

    /// Operação Tributável com Alíquota por Unidade de Medida de Produto
    #[serde(rename = "Operação Tributável com Alíquota por Unidade de Medida de Produto")]
    OperTribAliqUnidade = 3,

    /// Operação Tributável Monofásica - Revenda a Alíquota Zero
    #[serde(rename = "Operação Tributável Monofásica - Revenda a Alíquota Zero")]
    OperTribMonofasicaRevendaAliqZero = 4,

    /// Operação Tributável por Substituição Tributária
    #[serde(rename = "Operação Tributável por Substituição Tributária")]
    OperTribST = 5,

    /// Operação Tributável a Alíquota Zero
    #[serde(rename = "Operação Tributável a Alíquota Zero")]
    OperTribAliqZero = 6,

    /// Operação Isenta da Contribuição
    #[serde(rename = "Operação Isenta da Contribuição")]
    OperIsenta = 7,

    /// Operação sem Incidência da Contribuição
    #[serde(rename = "Operação sem Incidência da Contribuição")]
    OperSemIncidencia = 8,

    /// Operação com Suspensão da Contribuição
    #[serde(rename = "Operação com Suspensão da Contribuição")]
    OperSuspensao = 9,

    /// Outras Operações de Saída
    #[serde(rename = "Outras Operações de Saída")]
    OutrasOperSaida = 49,

    // --- Entradas com Direito a Crédito (50-56) ---
    /// Operação com Direito a Crédito - Vinculada Exclusivamente a Receita Tributada no Mercado Interno
    #[serde(
        rename = "Operação com Direito a Crédito - Vinculada Exclusivamente a Receita Tributada no Mercado Interno"
    )]
    CredVincExclRecTribMI = 50,

    /// Operação com Direito a Crédito - Vinculada Exclusivamente a Receita Não-Tributada no Mercado Interno
    #[serde(
        rename = "Operação com Direito a Crédito - Vinculada Exclusivamente a Receita Não-Tributada no Mercado Interno"
    )]
    CredVincExclRecNTribMI = 51,

    /// Operação com Direito a Crédito - Vinculada Exclusivamente a Receita de Exportação
    #[serde(
        rename = "Operação com Direito a Crédito - Vinculada Exclusivamente a Receita de Exportação"
    )]
    CredVincExclRecExp = 52,

    /// Operação com Direito a Crédito - Vinculada a Receitas Tributadas e Não-Tributadas no Mercado Interno
    #[serde(
        rename = "Operação com Direito a Crédito - Vinculada a Receitas Tributadas e Não-Tributadas no Mercado Interno"
    )]
    CredVincRecTribENTribMI = 53,

    /// Operação com Direito a Crédito - Vinculada a Receitas Tributadas no Mercado Interno e de Exportação
    #[serde(
        rename = "Operação com Direito a Crédito - Vinculada a Receitas Tributadas no Mercado Interno e de Exportação"
    )]
    CredVincRecTribMIExp = 54,

    /// Operação com Direito a Crédito - Vinculada a Receitas Não Tributadas no Mercado Interno e de Exportação
    #[serde(
        rename = "Operação com Direito a Crédito - Vinculada a Receitas Não Tributadas no Mercado Interno e de Exportação"
    )]
    CredVincRecNTribMIExp = 55,

    /// Operação com Direito a Crédito - Vinculada a Receitas Tributadas e Não-Tributadas no Mercado Interno e de Exportação
    #[serde(
        rename = "Operação com Direito a Crédito - Vinculada a Receitas Tributadas e Não-Tributadas no Mercado Interno e de Exportação"
    )]
    CredVincRecTribENTribMIExp = 56,

    // --- Crédito Presumido (60-67) ---
    /// Crédito Presumido - Operação de Aquisição Vinculada Exclusivamente a Receita Tributada no Mercado Interno
    #[serde(
        rename = "Crédito Presumido - Operação de Aquisição Vinculada Exclusivamente a Receita Tributada no Mercado Interno"
    )]
    CredPresAqExclRecTribMI = 60,

    /// Crédito Presumido - Operação de Aquisição Vinculada Exclusivamente a Receita Não-Tributada no Mercado Interno
    #[serde(
        rename = "Crédito Presumido - Operação de Aquisição Vinculada Exclusivamente a Receita Não-Tributada no Mercado Interno"
    )]
    CredPresAqExclRecNTribMI = 61,

    /// Crédito Presumido - Operação de Aquisição Vinculada Exclusivamente a Receita de Exportação
    #[serde(
        rename = "Crédito Presumido - Operação de Aquisição Vinculada Exclusivamente a Receita de Exportação"
    )]
    CredPresAqExclRecExp = 62,

    /// Crédito Presumido - Operação de Aquisição Vinculada a Receitas Tributadas e Não-Tributadas no Mercado Interno
    #[serde(
        rename = "Crédito Presumido - Operação de Aquisição Vinculada a Receitas Tributadas e Não-Tributadas no Mercado Interno"
    )]
    CredPresAqRecTribENTribMI = 63,

    /// Crédito Presumido - Operação de Aquisição Vinculada a Receitas Tributadas no Mercado Interno e de Exportação
    #[serde(
        rename = "Crédito Presumido - Operação de Aquisição Vinculada a Receitas Tributadas no Mercado Interno e de Exportação"
    )]
    CredPresAqRecTribMIExp = 64,

    /// Crédito Presumido - Operação de Aquisição Vinculada a Receitas Não-Tributadas no Mercado Interno e de Exportação
    #[serde(
        rename = "Crédito Presumido - Operação de Aquisição Vinculada a Receitas Não-Tributadas no Mercado Interno e de Exportação"
    )]
    CredPresAqRecNTribMIExp = 65,

    /// Crédito Presumido - Operação de Aquisição Vinculada a Receitas Tributadas e Não-Tributadas no Mercado Interno e de Exportação
    #[serde(
        rename = "Crédito Presumido - Operação de Aquisição Vinculada a Receitas Tributadas e Não-Tributadas no Mercado Interno e de Exportação"
    )]
    CredPresAqRecTribENTribMIExp = 66,

    /// Crédito Presumido - Outras Operações
    #[serde(rename = "Crédito Presumido - Outras Operações")]
    CredPresOutrasOper = 67,

    // --- Entradas sem Direito a Crédito (70-75) ---
    /// Operação de Aquisição sem Direito a Crédito
    #[serde(rename = "Operação de Aquisição sem Direito a Crédito")]
    AqSemCred = 70,

    /// Operação de Aquisição com Isenção
    #[serde(rename = "Operação de Aquisição com Isenção")]
    AqIsencao = 71,

    /// Operação de Aquisição com Suspensão
    #[serde(rename = "Operação de Aquisição com Suspensão")]
    AqSuspensao = 72,

    /// Operação de Aquisição a Alíquota Zero
    #[serde(rename = "Operação de Aquisição a Alíquota Zero")]
    AqAliqZero = 73,

    /// Operação de Aquisição sem Incidência da Contribuição
    #[serde(rename = "Operação de Aquisição sem Incidência da Contribuição")]
    AqSemIncidencia = 74,

    /// Operação de Aquisição por Substituição Tributária
    #[serde(rename = "Operação de Aquisição por Substituição Tributária")]
    AqSubstiTrib = 75,

    // --- Outros (98-99) ---
    /// Outras Operações de Entrada
    #[serde(rename = "Outras Operações de Entrada")]
    OutrasOperEntrada = 98,

    /// Outras Operações
    #[serde(rename = "Outras Operações")]
    OutrasOper = 99,

    // --- CSTs Fictícios (490-980) ---
    /// Total Receitas/Saídas
    #[serde(rename = "Total Receitas/Saídas")]
    TotalReceitasSaidas = 490,

    /// Agrupador da Base de Cálculo
    #[serde(rename = "Agrupador da Base de Cálculo")]
    AgrupadorSomaBC = 900,

    /// Soma Parcial da Base de Cálculo
    #[serde(rename = "Soma Parcial da Base de Cálculo")]
    SomaParcialDaBaseCalculo = 910,

    /// Crédito Apurado no Período (PIS/PASEP)
    #[serde(rename = "Crédito Apurado no Período (PIS/PASEP)")]
    CSTApuradoPIS = 920,

    /// Crédito Apurado no Período (COFINS)
    #[serde(rename = "Crédito Apurado no Período (COFINS)")]
    CSTApuradoCofins = 930,

    /// Agrupador de Saldo Disponível
    #[serde(rename = "Agrupador de Saldo Disponível")]
    AgrupadorSaldoDisp = 950,

    /// Total Aquisições/Custos/Despesas
    #[serde(rename = "Total Aquisições/Custos/Despesas")]
    TotalAquisicoes = 980,
}

impl CodigoSituacaoTributaria {
    /// Tenta converter um `u16` para `CodigoSituacaoTributaria`.
    ///
    /// Retorna `Some(CodigoSituacaoTributaria)` se o valor for válido,
    /// caso contrário, retorna `None`.
    pub const fn from_u16(cod: u16) -> Option<Self> {
        match cod {
            // Saídas (01-49)
            1 => Some(Self::OperTribAliqBasica),
            2 => Some(Self::OperTribAliqDif),
            3 => Some(Self::OperTribAliqUnidade),
            4 => Some(Self::OperTribMonofasicaRevendaAliqZero),
            5 => Some(Self::OperTribST),
            6 => Some(Self::OperTribAliqZero),
            7 => Some(Self::OperIsenta),
            8 => Some(Self::OperSemIncidencia),
            9 => Some(Self::OperSuspensao),
            49 => Some(Self::OutrasOperSaida),

            // Entradas com Crédito (50-56)
            50 => Some(Self::CredVincExclRecTribMI),
            51 => Some(Self::CredVincExclRecNTribMI),
            52 => Some(Self::CredVincExclRecExp),
            53 => Some(Self::CredVincRecTribENTribMI),
            54 => Some(Self::CredVincRecTribMIExp),
            55 => Some(Self::CredVincRecNTribMIExp),
            56 => Some(Self::CredVincRecTribENTribMIExp),

            // Crédito Presumido (60-67)
            60 => Some(Self::CredPresAqExclRecTribMI),
            61 => Some(Self::CredPresAqExclRecNTribMI),
            62 => Some(Self::CredPresAqExclRecExp),
            63 => Some(Self::CredPresAqRecTribENTribMI),
            64 => Some(Self::CredPresAqRecTribMIExp),
            65 => Some(Self::CredPresAqRecNTribMIExp),
            66 => Some(Self::CredPresAqRecTribENTribMIExp),
            67 => Some(Self::CredPresOutrasOper),

            // Entradas sem Crédito (70-75)
            70 => Some(Self::AqSemCred),
            71 => Some(Self::AqIsencao),
            72 => Some(Self::AqSuspensao),
            73 => Some(Self::AqAliqZero),
            74 => Some(Self::AqSemIncidencia),
            75 => Some(Self::AqSubstiTrib),
            98 => Some(Self::OutrasOperEntrada),
            99 => Some(Self::OutrasOper),

            // Fictícios
            490 => Some(Self::TotalReceitasSaidas),
            900 => Some(Self::AgrupadorSomaBC),
            910 => Some(Self::SomaParcialDaBaseCalculo),
            920 => Some(Self::CSTApuradoPIS),
            930 => Some(Self::CSTApuradoCofins),
            950 => Some(Self::AgrupadorSaldoDisp),
            980 => Some(Self::TotalAquisicoes),
            _ => None,
        }
    }

    /// Retorna o valor numérico do CST (ex: 1, 50, 99).
    pub const fn code(self) -> u16 {
        self as u16
    }

    /// Indica se o CST deve ser ocultado/limpo após a ordenação
    /// (Ex: Agrupadores técnicos vs Totais que talvez devam aparecer)
    pub fn deve_limpar_cst(&self) -> bool {
        self.code() >= 900
    }

    /// Define a ordem de apresentação da Consolidação de CST.
    pub fn get_ordem(self) -> u16 {
        match self.code() {
            1..=49 => 1,  // Saídas:   1  <= cst <= 49
            490 => 2,     // TotalReceitasSaidas
            50..=98 => 3, // Entradas: 50 <= cst <= 98 (Créditos e Aquisições)
            980 => 4,     // TotalAquisicoes
            99 => 5,      // Outras
            _ => 0,       // Fallback
        }
    }

    /// Verifica se o CST gera direito a crédito.
    ///
    /// Faixas consideradas:
    /// - 50 a 56: Operações com Direito a Crédito
    /// - 60 a 66: Crédito Presumido
    pub const fn eh_base_de_credito(&self) -> bool {
        // O cast (*self as u16) é seguro e sem custo (zero-cost) devido ao #[repr(u16)]
        matches!(self.code(), 50..=56 | 60..=66)
    }

    /// Verifica se é um CST de Receita Bruta (excluindo ou incluindo o 49 conforme flag).
    pub fn eh_receita_bruta(self, excluir_49: bool) -> bool {
        let codigo = self.code();
        if excluir_49 && codigo == 49 {
            return false;
        }
        matches!(codigo, 1..=9 | 49)
    }

    /// Escreve `"CC - Descrição"` em qualquer `fmt::Write` sem alocar.
    pub fn write_descricao_com_codigo(&self, f: &mut impl fmt::Write) -> fmt::Result {
        write!(f, "{:02} - {}", self.code(), self)
    }

    /// Retorna a descrição formatada com o código (ex: "01 - Operação Tributável com Alíquota Básica")
    pub fn descricao_com_codigo(&self) -> String {
        let mut s = String::new();
        let _ = self.write_descricao_com_codigo(&mut s);
        s
    }

    /// Classifica preliminarmente o CST de saída em sua categoria base correspondente da receita bruta.
    ///
    /// Esta classificação serve como ponto de partida (padrão) antes da validação do CFOP.
    pub const fn classificar_receita_bruta(self) -> Option<ReceitaBruta> {
        match self.code() {
            1 | 2 | 3 | 5 => Some(ReceitaBruta::RbnTrmi),
            4 | 6 | 7 | 9 | 49 => Some(ReceitaBruta::RbnNtmi),
            8 => Some(ReceitaBruta::RbnExpo),
            _ => None, // CSTs de entrada que não compõem a receita bruta não cumulativa
        }
    }
}

impl FromStr for CodigoSituacaoTributaria {
    type Err = EFDError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s.trim() {
            // --- Saídas (01-49) ---
            "1" | "01" => Ok(Self::OperTribAliqBasica),
            "2" | "02" => Ok(Self::OperTribAliqDif),
            "3" | "03" => Ok(Self::OperTribAliqUnidade),
            "4" | "04" => Ok(Self::OperTribMonofasicaRevendaAliqZero),
            "5" | "05" => Ok(Self::OperTribST),
            "6" | "06" => Ok(Self::OperTribAliqZero),
            "7" | "07" => Ok(Self::OperIsenta),
            "8" | "08" => Ok(Self::OperSemIncidencia),
            "9" | "09" => Ok(Self::OperSuspensao),
            "49" => Ok(Self::OutrasOperSaida),

            // --- Entradas com Direito a Crédito (50-56) ---
            "50" => Ok(Self::CredVincExclRecTribMI),
            "51" => Ok(Self::CredVincExclRecNTribMI),
            "52" => Ok(Self::CredVincExclRecExp),
            "53" => Ok(Self::CredVincRecTribENTribMI),
            "54" => Ok(Self::CredVincRecTribMIExp),
            "55" => Ok(Self::CredVincRecNTribMIExp),
            "56" => Ok(Self::CredVincRecTribENTribMIExp),

            // --- Crédito Presumido (60-67) ---
            "60" => Ok(Self::CredPresAqExclRecTribMI),
            "61" => Ok(Self::CredPresAqExclRecNTribMI),
            "62" => Ok(Self::CredPresAqExclRecExp),
            "63" => Ok(Self::CredPresAqRecTribENTribMI),
            "64" => Ok(Self::CredPresAqRecTribMIExp),
            "65" => Ok(Self::CredPresAqRecNTribMIExp),
            "66" => Ok(Self::CredPresAqRecTribENTribMIExp),
            "67" => Ok(Self::CredPresOutrasOper),

            // --- Entradas sem Direito a Crédito (70-75) ---
            "70" => Ok(Self::AqSemCred),
            "71" => Ok(Self::AqIsencao),
            "72" => Ok(Self::AqSuspensao),
            "73" => Ok(Self::AqAliqZero),
            "74" => Ok(Self::AqSemIncidencia),
            "75" => Ok(Self::AqSubstiTrib),

            // --- Outros (98-99) ---
            "98" => Ok(Self::OutrasOperEntrada),
            "99" => Ok(Self::OutrasOper),

            // Qualquer outro valor (incluindo fictícios 490-980) é rejeitado
            _ => Err(EFDError::KeyNotFound(s.to_string())).loc(),
        }
    }
}

pub trait CSTOption {
    fn descricao(&self) -> Option<String>;
    fn code(&self) -> Option<u16>;
    fn eh_base_de_credito(&self) -> bool;
    fn eh_receita_bruta(&self, excluir_49: bool) -> bool;

    /// Deduz o Tipo de Operação baseado no CST.
    /// Remove os "Magic Numbers" do método build.
    fn obter_tipo_operacao(&self) -> Option<TipoDeOperacao>;
}

impl CSTOption for Option<CodigoSituacaoTributaria> {
    fn descricao(&self) -> Option<String> {
        self.map(|c| c.descricao_com_codigo())
    }

    fn code(&self) -> Option<u16> {
        self.map(|c| c as u16)
    }

    fn eh_base_de_credito(&self) -> bool {
        self.is_some_and(|c| c.eh_base_de_credito())
    }

    fn eh_receita_bruta(&self, excluir_49: bool) -> bool {
        self.is_some_and(|c| c.eh_receita_bruta(excluir_49))
    }

    fn obter_tipo_operacao(&self) -> Option<TipoDeOperacao> {
        match self.code() {
            Some(1..=49) => Some(TipoDeOperacao::Saida),
            Some(50..=99) => Some(TipoDeOperacao::Entrada),
            _ => None,
        }
    }
}

// Implementação do Display usando o Serializer do Serde para exibir a descrição
impl fmt::Display for CodigoSituacaoTributaria {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        // Isso utiliza o texto definido em #[serde(rename = "...")]
        self.serialize(f)
    }
}

#[cfg(test)]
#[path = "../testes/fiscal/codigo_da_situacao_tributaria_testes.rs"]
mod codigo_da_situacao_tributaria_testes;
