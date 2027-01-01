//! Natureza da Base de Cálculo dos Créditos e sua relação com o CFOP.

use std::{collections::HashMap, fmt, str::FromStr, sync::LazyLock};

use serde::{Deserialize, Serialize};

use crate::{CodigoSituacaoTributaria, EFDError, ResultExt, TipoDeOperacao, Tributo};

// ============================================================================
// Código da Natureza da Base de Cálculo dos Créditos
// ============================================================================

static CFOP_PARA_NATUREZA_BC: LazyLock<HashMap<u16, NaturezaBaseCalculo>> = LazyLock::new(|| {
    let mut info = HashMap::new();

    // Natureza 01 - Aquisição de Bens para Revenda
    let n01 = [
        1102, 1113, 1117, 1118, 1121, 1159, 1251, 1403, 1652, 2102, 2113, 2117, 2118, 2121, 2159,
        2251, 2403, 2652, 3102, 3251, 3652,
    ];

    // Natureza 02 - Aquisição de Bens Utilizados como Insumo
    let n02 = [
        1101, 1111, 1116, 1120, 1122, 1126, 1128, 1401, 1407, 1556, 1651, 1653, 2101, 2111, 2116,
        2120, 2122, 2126, 2128, 2401, 2407, 2556, 2651, 2653, 3101, 3126, 3128, 3556, 3651, 3653,
        1135, 2135, 1132, 2132, 1456, 2456,
    ];

    // Natureza 03 - Aquisição de Serviços Utilizados como Insumo
    let n03 = [1124, 1125, 1933, 2124, 2125, 2933];

    // Natureza 12 - Devolução de Vendas Sujeitas à Incidência Não-Cumulativa
    let n12 = [
        1201, 1202, 1203, 1204, 1410, 1411, 1660, 1661, 1662, 2201, 2202, 2410, 2411, 2660, 2661,
        2662, 1206, 2206, 1207, 2207, 1215, 1216, 2215, 2216,
    ];

    // Natureza 13 - Outras Operações com Direito a Crédito
    let n13 = [1922, 2922];

    for cfop in n01 {
        info.insert(cfop, NaturezaBaseCalculo::AquisicaoBensRevenda);
    }
    for cfop in n02 {
        info.insert(cfop, NaturezaBaseCalculo::AquisicaoBensInsumo);
    }
    for cfop in n03 {
        info.insert(cfop, NaturezaBaseCalculo::AquisicaoServicosInsumo);
    }
    for cfop in n12 {
        info.insert(cfop, NaturezaBaseCalculo::DevolucaoVendasNaoCumulativa);
    }
    for cfop in n13 {
        info.insert(cfop, NaturezaBaseCalculo::OutrasOperacoesComDireitoCredito);
    }

    info
});

/// Obtém a Natureza da BC baseada no CFOP e CST.
///
/// desde que:
///
/// 50 <= CST <= 56 ou 60 <= CST <= 66
///
/// e
///
/// CFOP seja um código de Operações com direito a créditos,
///
/// conforme Tabela “CFOP – Operações Geradoras de Créditos”.
pub fn obter_natureza_da_bc(
    cfop_opt: Option<u16>,
    cst_opt: Option<CodigoSituacaoTributaria>,
) -> Option<NaturezaBaseCalculo> {
    // 1. Verifica se o CST é de crédito (50..56 ou 60..66)
    if !cst_opt.is_some_and(|cst| cst.eh_base_de_credito()) {
        return None;
    }

    // 2. Busca a natureza no mapa através do CFOP
    cfop_opt.and_then(|cfop| CFOP_PARA_NATUREZA_BC.get(&cfop).copied())
}

// ============================================================================
// Natureza da Base de Cálculo dos Créditos
// ============================================================================

#[repr(u16)]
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
pub enum NaturezaBaseCalculo {
    #[serde(rename = "Aquisição de Bens para Revenda")]
    AquisicaoBensRevenda = 1,

    #[serde(rename = "Aquisição de Bens Utilizados como Insumo")]
    AquisicaoBensInsumo = 2,

    #[serde(rename = "Aquisição de Serviços Utilizados como Insumo")]
    AquisicaoServicosInsumo = 3,

    #[serde(rename = "Energia Elétrica e Térmica, Inclusive sob a Forma de Vapor")]
    EnergiaEletricaTermica = 4,

    #[serde(rename = "Aluguéis de Prédios")]
    AlugueisPredios = 5,

    #[serde(rename = "Aluguéis de Máquinas e Equipamentos")]
    AlugueisMaquinasEquipamentos = 6,

    #[serde(rename = "Armazenagem de Mercadoria e Frete na Operação de Venda")]
    ArmazenagemFreteVenda = 7,

    #[serde(rename = "Contraprestações de Arrendamento Mercantil")]
    ArrendamentoMercantil = 8,

    #[serde(rename = "Máquinas, Equipamentos ... (Crédito sobre Encargos de Depreciação)")]
    MaquinasEquipamentosDepreciacao = 9,

    #[serde(rename = "Máquinas, Equipamentos ... (Crédito com Base no Valor de Aquisição)")]
    MaquinasEquipamentosAquisicao = 10,

    #[serde(rename = "Amortizacao e Depreciação de Edificações e Benfeitorias em Imóveis")]
    AmortizacaoDepreciacaoEdificacoes = 11,

    #[serde(rename = "Devolução de Vendas Sujeitas à Incidência Não-Cumulativa")]
    DevolucaoVendasNaoCumulativa = 12,

    #[serde(rename = "Outras Operações com Direito a Crédito")]
    OutrasOperacoesComDireitoCredito = 13,

    #[serde(rename = "Atividade de Transporte de Cargas - Subcontratação")]
    TransporteCargasSubcontratacao = 14,

    #[serde(rename = "Atividade Imobiliária - Custo Incorrido de Unidade Imobiliária")]
    AtividadeImobiliariaCustoIncorrido = 15,

    #[serde(rename = "Atividade Imobiliária - Custo Orçado de Unidade não Concluída")]
    AtividadeImobiliariaCustoOrcado = 16,

    #[serde(rename = "Atividade de Prestação de Serviços de Limpeza, Conservação e Manutenção")]
    ServicosLimpezaConservacao = 17,

    #[serde(rename = "Estoque de Abertura de Bens")]
    EstoqueAberturaBens = 18,

    // Ajustes
    #[serde(rename = "Ajuste de Acréscimo (PIS/PASEP)")]
    AjusteAcrescimoPis = 31,

    #[serde(rename = "Ajuste de Acréscimo (COFINS)")]
    AjusteAcrescimoCofins = 35,

    #[serde(rename = "Ajuste de Redução (PIS/PASEP)")]
    AjusteReducaoPis = 41,

    #[serde(rename = "Ajuste de Redução (COFINS)")]
    AjusteReducaoCofins = 45,

    // Descontos
    #[serde(rename = "Desconto da Contribuição Apurada no Próprio Período (PIS/PASEP)")]
    DescontoProprioPeriodoPis = 51,

    #[serde(rename = "Desconto da Contribuição Apurada no Próprio Período (COFINS)")]
    DescontoProprioPeriodoCofins = 55,

    #[serde(rename = "Desconto Efetuado em Período Posterior (PIS/PASEP)")]
    DescontoPeriodoPosteriorPis = 61,

    #[serde(rename = "Desconto Efetuado em Período Posterior (COFINS)")]
    DescontoPeriodoPosteriorCofins = 65,

    // Agrupadores / Soma
    // Base de Cálculo dos Créditos
    #[serde(rename = "Base de Cálculo dos Créditos - Alíquota Básica (Soma)")]
    BaseSomaAliquotaBasica = 101,

    #[serde(rename = "Base de Cálculo dos Créditos - Alíquotas Diferenciadas (Soma)")]
    BaseSomaAliquotasDiferenciadas = 102,

    #[serde(rename = "Base de Cálculo dos Créditos - Alíquota por Unidade de Produto (Soma)")]
    BaseSomaAliquotaUnidade = 103,

    #[serde(rename = "Base de Cálculo dos Créditos - Estoque de Abertura (Soma)")]
    BaseSomaEstoqueAbertura = 104,

    #[serde(rename = "Base de Cálculo dos Créditos - Aquisição Embalagens para Revenda (Soma)")]
    BaseSomaAquisicaoEmbalagens = 105,

    #[serde(rename = "Base de Cálculo dos Créditos - Presumido da Agroindústria (Soma)")]
    BaseSomaPresumidoAgroindustria = 106,

    #[serde(rename = "Base de Cálculo dos Créditos - Outros Créditos Presumidos (Soma)")]
    BaseSomaOutrosCreditosPresumidos = 107,

    #[serde(rename = "Base de Cálculo dos Créditos - Importação (Soma)")]
    BaseSomaImportacao = 108,

    #[serde(rename = "Base de Cálculo dos Créditos - Atividade Imobiliária (Soma)")]
    BaseSomaAtividadeImobiliaria = 109,

    #[serde(rename = "Base de Cálculo dos Créditos - Outros (Soma)")]
    BaseSomaOutros = 199,

    #[serde(rename = "Crédito Apurado no Período (PIS/PASEP)")]
    CreditoApuradoPis = 201,

    #[serde(rename = "Crédito Apurado no Período (COFINS)")]
    CreditoApuradoCofins = 205,

    #[serde(rename = "Crédito Disponível após Ajustes (PIS/PASEP)")]
    CreditoAposAjustesPis = 211,

    #[serde(rename = "Crédito Disponível após Ajustes (COFINS)")]
    CreditoAposAjustesCofins = 215,

    #[serde(rename = "Crédito Disponível após Descontos (PIS/PASEP)")]
    CreditoAposDescontosPis = 221,

    #[serde(rename = "Crédito Disponível após Descontos (COFINS)")]
    CreditoAposDescontosCofins = 225,

    #[serde(rename = "Base de Cálculo dos Créditos - Valor Total (Soma)")]
    BaseSomaValorTotal = 300,

    #[serde(rename = "Saldo de Crédito Passível de Desconto ou Ressarcimento (PIS/PASEP)")]
    SaldoDisponivelPis = 301,

    #[serde(rename = "Saldo de Crédito Passível de Desconto ou Ressarcimento (COFINS)")]
    SaldoDisponivelCofins = 305,
}

impl NaturezaBaseCalculo {
    /// Converte u16 para o NaturezaBaseCalculo de forma segura.
    pub const fn from_u16(cod: u16) -> Option<Self> {
        match cod {
            1 => Some(Self::AquisicaoBensRevenda),
            2 => Some(Self::AquisicaoBensInsumo),
            3 => Some(Self::AquisicaoServicosInsumo),
            4 => Some(Self::EnergiaEletricaTermica),
            5 => Some(Self::AlugueisPredios),
            6 => Some(Self::AlugueisMaquinasEquipamentos),
            7 => Some(Self::ArmazenagemFreteVenda),
            8 => Some(Self::ArrendamentoMercantil),
            9 => Some(Self::MaquinasEquipamentosDepreciacao),
            10 => Some(Self::MaquinasEquipamentosAquisicao),
            11 => Some(Self::AmortizacaoDepreciacaoEdificacoes),
            12 => Some(Self::DevolucaoVendasNaoCumulativa),
            13 => Some(Self::OutrasOperacoesComDireitoCredito),
            14 => Some(Self::TransporteCargasSubcontratacao),
            15 => Some(Self::AtividadeImobiliariaCustoIncorrido),
            16 => Some(Self::AtividadeImobiliariaCustoOrcado),
            17 => Some(Self::ServicosLimpezaConservacao),
            18 => Some(Self::EstoqueAberturaBens),
            31 => Some(Self::AjusteAcrescimoPis),
            35 => Some(Self::AjusteAcrescimoCofins),
            41 => Some(Self::AjusteReducaoPis),
            45 => Some(Self::AjusteReducaoCofins),
            51 => Some(Self::DescontoProprioPeriodoPis),
            55 => Some(Self::DescontoProprioPeriodoCofins),
            61 => Some(Self::DescontoPeriodoPosteriorPis),
            65 => Some(Self::DescontoPeriodoPosteriorCofins),
            101 => Some(Self::BaseSomaAliquotaBasica),
            102 => Some(Self::BaseSomaAliquotasDiferenciadas),
            103 => Some(Self::BaseSomaAliquotaUnidade),
            104 => Some(Self::BaseSomaEstoqueAbertura),
            105 => Some(Self::BaseSomaAquisicaoEmbalagens),
            106 => Some(Self::BaseSomaPresumidoAgroindustria),
            107 => Some(Self::BaseSomaOutrosCreditosPresumidos),
            108 => Some(Self::BaseSomaImportacao),
            109 => Some(Self::BaseSomaAtividadeImobiliaria),
            199 => Some(Self::BaseSomaOutros),
            201 => Some(Self::CreditoApuradoPis),
            205 => Some(Self::CreditoApuradoCofins),
            211 => Some(Self::CreditoAposAjustesPis),
            215 => Some(Self::CreditoAposAjustesCofins),
            221 => Some(Self::CreditoAposDescontosPis),
            225 => Some(Self::CreditoAposDescontosCofins),
            300 => Some(Self::BaseSomaValorTotal),
            301 => Some(Self::SaldoDisponivelPis),
            305 => Some(Self::SaldoDisponivelCofins),
            _ => None,
        }
    }

    /// Determina a natureza de ajuste baseada no tipo de operação e tributo
    pub fn from_ajustes(tipo: TipoDeOperacao, tributo: Tributo) -> Option<Self> {
        match (tipo, tributo) {
            (TipoDeOperacao::AjusteAcrescimo, Tributo::Pis) => Some(Self::AjusteAcrescimoPis),
            (TipoDeOperacao::AjusteAcrescimo, Tributo::Cofins) => Some(Self::AjusteAcrescimoCofins),
            (TipoDeOperacao::AjusteReducao, Tributo::Pis) => Some(Self::AjusteReducaoPis),
            (TipoDeOperacao::AjusteReducao, Tributo::Cofins) => Some(Self::AjusteReducaoCofins),
            _ => None,
        }
    }

    /// Determina a natureza de desconto baseada no tipo de operação e tributo
    pub fn from_descontos(tipo: TipoDeOperacao, tributo: Tributo) -> Option<Self> {
        match (tipo, tributo) {
            (TipoDeOperacao::DescontoNoPeriodo, Tributo::Pis) => {
                Some(Self::DescontoProprioPeriodoPis)
            }
            (TipoDeOperacao::DescontoNoPeriodo, Tributo::Cofins) => {
                Some(Self::DescontoProprioPeriodoCofins)
            }
            (TipoDeOperacao::DescontoPosterior, Tributo::Pis) => {
                Some(Self::DescontoPeriodoPosteriorPis)
            }
            (TipoDeOperacao::DescontoPosterior, Tributo::Cofins) => {
                Some(Self::DescontoPeriodoPosteriorCofins)
            }
            _ => None,
        }
    }

    /// Determina a Natureza da BC com base no tipo de operação e registro SPED.
    pub fn from_tipo_de_operacao(tipo: TipoDeOperacao, registro: &str) -> Option<Self> {
        let tributo = Tributo::from_registro(registro)?;
        Self::from_ajustes(tipo, tributo).or_else(|| Self::from_descontos(tipo, tributo))
    }

    /// Retorna o valor numérico (u16)
    pub const fn code(self) -> u16 {
        self as u16
    }

    /// Verifica se o código está entre 01 e 18 (Operações geradoras de crédito)
    pub const fn eh_geradora_de_credito(&self) -> bool {
        // matches! com range é extremamente rápido (compila para uma ou duas instruções assembly)
        matches!(self.code(), 1..=18)
    }

    /// Verifica se o código está entre 101 e 199 (Operações de Soma de Base de Cálculo)
    pub const fn eh_soma_de_bc(&self) -> bool {
        matches!(self.code(), 101..=199)
    }

    /// Escreve a descrição formatada em qualquer `fmt::Write` sem alocar.
    /// Códigos <= 18 usam padding "02"; os demais escrevem a descrição pura.
    pub fn write_descricao_com_codigo(&self, f: &mut impl fmt::Write) -> fmt::Result {
        let c = self.code();
        if c <= 18 {
            write!(f, "{:02} - {}", c, self)
        } else {
            write!(f, "{self}")
        }
    }

    /// Retorna a descrição formatada.
    /// Mantém a lógica original: códigos <= 18 usam padding "02", outros usam a string pura.
    pub fn descricao_com_codigo(&self) -> String {
        let mut s = String::new();
        let _ = self.write_descricao_com_codigo(&mut s);
        s
    }

    /// Crédito Apurado ou Ajuste de PIS
    pub fn eh_ajuste_de_pis(&self) -> bool {
        matches!(
            self,
            Self::CreditoApuradoPis | Self::AjusteAcrescimoPis | Self::AjusteReducaoPis
        )
    }

    /// Crédito Apurado ou Ajuste de COFINS
    pub fn eh_ajuste_de_cofins(&self) -> bool {
        matches!(
            self,
            Self::CreditoApuradoCofins | Self::AjusteAcrescimoCofins | Self::AjusteReducaoCofins
        )
    }

    /// Crédito Após Ajuste e Descontos de PIS
    pub fn eh_desconto_de_pis(&self) -> bool {
        matches!(
            self,
            Self::CreditoAposAjustesPis
                | Self::DescontoProprioPeriodoPis
                | Self::DescontoPeriodoPosteriorPis
        )
    }

    /// Crédito Após Ajuste e Descontos de COFINS
    pub fn eh_desconto_de_cofins(&self) -> bool {
        matches!(
            self,
            Self::CreditoAposAjustesCofins
                | Self::DescontoProprioPeriodoCofins
                | Self::DescontoPeriodoPosteriorCofins
        )
    }
}

impl fmt::Display for NaturezaBaseCalculo {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        self.serialize(f)
    }
}

impl FromStr for NaturezaBaseCalculo {
    type Err = EFDError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s.trim() {
            // 01 a 18: Operações Geradoras de Crédito (comum vir com ou sem zero à esquerda)
            "1" | "01" => Ok(Self::AquisicaoBensRevenda),
            "2" | "02" => Ok(Self::AquisicaoBensInsumo),
            "3" | "03" => Ok(Self::AquisicaoServicosInsumo),
            "4" | "04" => Ok(Self::EnergiaEletricaTermica),
            "5" | "05" => Ok(Self::AlugueisPredios),
            "6" | "06" => Ok(Self::AlugueisMaquinasEquipamentos),
            "7" | "07" => Ok(Self::ArmazenagemFreteVenda),
            "8" | "08" => Ok(Self::ArrendamentoMercantil),
            "9" | "09" => Ok(Self::MaquinasEquipamentosDepreciacao),
            "10" => Ok(Self::MaquinasEquipamentosAquisicao),
            "11" => Ok(Self::AmortizacaoDepreciacaoEdificacoes),
            "12" => Ok(Self::DevolucaoVendasNaoCumulativa),
            "13" => Ok(Self::OutrasOperacoesComDireitoCredito),
            "14" => Ok(Self::TransporteCargasSubcontratacao),
            "15" => Ok(Self::AtividadeImobiliariaCustoIncorrido),
            "16" => Ok(Self::AtividadeImobiliariaCustoOrcado),
            "17" => Ok(Self::ServicosLimpezaConservacao),
            "18" => Ok(Self::EstoqueAberturaBens),

            // Ajustes
            "31" => Ok(Self::AjusteAcrescimoPis),
            "35" => Ok(Self::AjusteAcrescimoCofins),
            "41" => Ok(Self::AjusteReducaoPis),
            "45" => Ok(Self::AjusteReducaoCofins),

            // Descontos
            "51" => Ok(Self::DescontoProprioPeriodoPis),
            "55" => Ok(Self::DescontoProprioPeriodoCofins),
            "61" => Ok(Self::DescontoPeriodoPosteriorPis),
            "65" => Ok(Self::DescontoPeriodoPosteriorCofins),

            // Somatórios e Agrupadores (101 a 199)
            "101" => Ok(Self::BaseSomaAliquotaBasica),
            "102" => Ok(Self::BaseSomaAliquotasDiferenciadas),
            "103" => Ok(Self::BaseSomaAliquotaUnidade),
            "104" => Ok(Self::BaseSomaEstoqueAbertura),
            "105" => Ok(Self::BaseSomaAquisicaoEmbalagens),
            "106" => Ok(Self::BaseSomaPresumidoAgroindustria),
            "107" => Ok(Self::BaseSomaOutrosCreditosPresumidos),
            "108" => Ok(Self::BaseSomaImportacao),
            "109" => Ok(Self::BaseSomaAtividadeImobiliaria),
            "199" => Ok(Self::BaseSomaOutros),

            // Créditos e Saldos (201 a 305)
            "201" => Ok(Self::CreditoApuradoPis),
            "205" => Ok(Self::CreditoApuradoCofins),
            "211" => Ok(Self::CreditoAposAjustesPis),
            "215" => Ok(Self::CreditoAposAjustesCofins),
            "221" => Ok(Self::CreditoAposDescontosPis),
            "225" => Ok(Self::CreditoAposDescontosCofins),
            "300" => Ok(Self::BaseSomaValorTotal),
            "301" => Ok(Self::SaldoDisponivelPis),
            "305" => Ok(Self::SaldoDisponivelCofins),

            _ => Err(EFDError::KeyNotFound(s.to_string())).loc(),
        }
    }
}

pub trait NatBCOption {
    /// Retorna o valor numérico (u16)
    fn code(&self) -> Option<u16>;

    /// Retorna a descrição formatada (`None` se ausente).
    fn descricao(&self) -> Option<String>;

    /// Verifica se o código está entre 101 e 199 (Operações de Soma de Base de Cálculo)
    fn eh_soma_de_bc(&self) -> bool;
}

impl NatBCOption for Option<NaturezaBaseCalculo> {
    fn code(&self) -> Option<u16> {
        self.map(|c| c as u16)
    }

    fn descricao(&self) -> Option<String> {
        self.map(|c| c.descricao_com_codigo())
    }

    fn eh_soma_de_bc(&self) -> bool {
        self.is_some_and(|n| n.eh_soma_de_bc())
    }
}

#[cfg(test)]
#[path = "../testes/fiscal/natureza_da_base_de_calculo_testes.rs"]
mod natureza_da_base_de_calculo_testes;
