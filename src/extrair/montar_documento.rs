//! Monta um `DocsFiscais` a partir do registro, do pai e do contexto.

use chrono::{Datelike, NaiveDate};
use rust_decimal::Decimal;
use rust_decimal_macros::dec;
use std::sync::Arc;

use crate::{
    ALIQ_BASICA_COF, ALIQ_BASICA_PIS, CSTOption, Cnpj, Cpf, DecimalExt, DocsFiscais,
    IndicadorDeOrigem, MesesDoAno, NaturezaBaseCalculo, SpedContext, StringParser, TipoDeCredito,
    cred_presumido, is_importacao, obter_natureza_da_bc,
};

use super::*;

pub(super) const NUM_DE_ESTABELECIMENTOS: usize = 1;
pub(super) const LIMITE_LINHAS: usize = 2_048; // Só ativa 2ª camada se houver > N documentos

// ============================================================================
// SEÇÃO 6: BUILDER PARA DocsFiscais
// Padrão Builder para construção de DocsFiscais, aplicando regras de negócio
// e recuperando dados do Contexto Global.
// ============================================================================

// ============================================================================
// SEÇÃO 6: BUILDER PARA DocsFiscais
// Padrão Builder Otimizado: Zero-Cost Abstractions & Functional Style
// ============================================================================

/// Origem da identificação do participante de um documento.
#[derive(Debug, Clone, Copy)]
pub(super) enum Participante<'a> {
    /// `COD_PART`: código livre do contribuinte, consultado somente no 0150.
    Codigo(&'a str),
    /// CNPJ ou CPF declarado no próprio registro.
    Documento(&'a str),
}

/// Estrutura auxiliar para transportar dados do Pai de forma legível.
/// Adicionado `Copy` e `Clone` para armazenamento eficiente (stack-only).
/// Estrutura auxiliar para transportar dados do Pai de forma legível.
/// Chave e modelo são alocados uma única vez por documento pai e compartilhados
/// entre os itens (`Arc<str>`); os demais campos são ponteiros e números na pilha.
#[derive(Debug, Default, Clone)]
pub(super) struct ParentHeader<'a> {
    pub(super) dt_emissao: Option<NaiveDate>,
    pub(super) dt_entrada: Option<NaiveDate>,
    pub(super) cfop: Option<u16>,
    pub(super) chave: Option<Arc<str>>,
    pub(super) cod_cta: Option<&'a str>,
    pub(super) cod_inf: Option<&'a str>,
    pub(super) cod_item: Option<&'a str>,
    pub(super) cod_mod: Option<Arc<str>>,
    pub(super) cod_ncm: Option<&'a str>,
    pub(super) cod_part: Option<&'a str>,
    pub(super) num_doc: Option<usize>,
    pub(super) vl_iss: Option<Decimal>,
    pub(super) vl_bc_icms: Option<Decimal>,
    pub(super) vl_icms: Option<Decimal>,
}

impl<'a> ParentHeader<'a> {
    /// Mapear campos de RegistroPai para ParentHeader
    ///
    /// RegistroPai -> ParentHeader
    pub(super) fn new<P>(p: &'a P) -> Self
    where
        P: RegistroPai + ?Sized,
    {
        Self {
            dt_emissao: p.get_dt_emissao(),
            dt_entrada: p.get_dt_entrada(),
            cfop: p.get_cfop(),
            chave: p.get_chave().map(Arc::from),
            cod_cta: p.get_cod_cta(),
            cod_inf: p.get_cod_inf(),
            cod_item: p.get_cod_item(),
            cod_mod: p.get_cod_mod().map(Arc::from),
            cod_ncm: p.get_cod_ncm(),
            cod_part: p.get_cod_part(),
            num_doc: p.get_num_doc(),
            vl_iss: p.get_valor_iss(),
            vl_bc_icms: p.get_valor_bc_icms(),
            vl_icms: p.get_valor_icms(),
        }
    }

    /// Extrair dados de `Option<RegistroPai>` para `ParentHeader`
    ///
    /// `Option<RegistroPai>` -> `ParentHeader`:
    /// - Se pai for None, retorna Default (Zero Cost)
    /// - Se pai existir, mapeia os campos
    pub(super) fn from_record<P>(pai: Option<&'a P>) -> Self
    where
        P: RegistroPai + ?Sized,
    {
        pai.map(Self::new).unwrap_or_default()
    }
}

#[derive(Clone)]
pub(super) struct DocsBuilder<'a> {
    pub(super) ctx: &'a SpedContext,     // [STACK] 8 bytes (ponteiro)
    pub(super) header: ParentHeader<'a>, // [STACK] ~100 bytes (apenas ponteiros e números)
    pub(super) doc: DocsFiscais,         // [STACK] Estrutura contendo Arcs (ponteiros inteligentes)
}

impl<'a> DocsBuilder<'a> {
    pub(super) fn new(
        ctx: &'a SpedContext,
        registro: &str,
        line_num: usize,
        current_cnpj: Option<Arc<str>>,
    ) -> Self {
        // Zero-copy se CNPJ não mudar
        let estabelecimento_cnpj = ctx.obter_cnpj_do_estabelecimento(current_cnpj);
        let estabelecimento_nome = ctx.obter_nome_do_estabelecimento(&estabelecimento_cnpj);

        let doc = DocsFiscais {
            linhas: 1,
            arquivo_efd: ctx.arquivo_efd.clone(),
            num_linha_efd: Some(line_num),
            registro: Arc::from(registro),
            estabelecimento_cnpj,
            estabelecimento_nome,
            periodo_de_apuracao: ctx.periodo_de_apuracao,
            ano: ctx.periodo_de_apuracao.map(|d| d.year()),
            mes: ctx
                .periodo_de_apuracao
                .and_then(|d| MesesDoAno::try_from(d.month()).ok()),
            trimestre: ctx.periodo_de_apuracao.map(|d| d.quarter()),
            ..Default::default()
        };

        Self {
            ctx,
            header: ParentHeader::default(), // Inicia com header vazio
            doc,
        }
    }

    /// Constrói o documento de forma fluente.
    /// Extrai os dados do Pai uma única vez e os propaga.
    /// O Header é calculado aqui e movido para dentro do Builder.
    pub(super) fn from_child_and_parent<F, P>(
        ctx: &'a SpedContext,
        filho: &F,
        pai: Option<&'a P>,
        current_cnpj: Option<Arc<str>>,
    ) -> Self
    where
        F: RegistroFilho + ?Sized,
        P: RegistroPai + ?Sized,
    {
        Self::from_child_and_header(ctx, filho, ParentHeader::from_record(pai), current_cnpj)
    }

    /// Núcleo comum de construção: o header do pai já vem resolvido.
    ///
    /// Pipeline funcional: cada etapa consome o builder, aplica regras de negócio
    /// e o devolve modificado (prioridade das informações: Filho -> Pai).
    pub(super) fn from_child_and_header<F>(
        ctx: &'a SpedContext,
        filho: &F,
        header: ParentHeader<'a>,
        current_cnpj: Option<Arc<str>>,
    ) -> Self
    where
        F: RegistroFilho + ?Sized,
    {
        let mut builder = Self::new(
            ctx,
            filho.registro_name(),
            filho.line_number(),
            current_cnpj,
        );
        builder.header = header;

        builder
            .with_header(filho)
            .with_itens_and_participant(filho)
            .with_values_and_classification(filho)
    }

    pub(super) fn from_child<F>(
        ctx: &'a SpedContext,
        reg: &F,
        current_cnpj: Option<Arc<str>>,
    ) -> Self
    where
        F: RegistroFilho + ?Sized,
    {
        // Passa None como pai, gerando um ParentHeader default internamente
        Self::from_child_and_parent(ctx, reg, None::<&()>, current_cnpj)
    }

    // --- Fases de Construção ---

    /// Prioridade das informações: Filho -> Pai
    pub(super) fn with_header<F>(mut self, filho: &F) -> Self
    where
        F: RegistroFilho + ?Sized,
    {
        // Informações do Filho prevalesce sobre informações do Pai
        self.doc.data_emissao = filho
            .get_dt_emissao()
            .or(self.header.dt_emissao)
            .or(self.ctx.periodo_de_apuracao);
        self.doc.data_entrada = filho.get_dt_entrada().or(self.header.dt_entrada);

        self.doc.cfop = filho.get_cfop().or(self.header.cfop);
        self.doc.chave_doc = self.header.chave.clone();
        self.doc.num_doc = filho.get_num_doc().or(self.header.num_doc);
        self.doc.cod_ncm = self.header.cod_ncm.map(Arc::from);

        self.doc.valor_iss = filho.get_valor_iss().or(self.header.vl_iss);

        self.doc.valor_bc_icms = filho.get_valor_bc_icms().or(self.header.vl_bc_icms);

        self.doc.valor_icms = filho.get_valor_icms().or(self.header.vl_icms);

        self.doc.modelo_doc_fiscal = filho
            .get_cod_mod()
            .map(Arc::from)
            .or_else(|| self.header.cod_mod.clone());

        self
    }

    pub(super) fn with_itens_and_participant<F>(mut self, filho: &F) -> Self
    where
        F: RegistroFilho + ?Sized,
    {
        // 1. Resolve Itens e Produto
        let cod_item = filho.get_cod_item().or(self.header.cod_item);
        self.apply_itens_info(cod_item);
        if self.doc.descr_item.is_none()
            && let Some(desc) = filho.get_descr_item()
        {
            self.doc.descr_item = Some(desc.into());
        }

        // 2. Resolve Participante: documento declarado no filho; senão,
        // COD_PART do filho; senão, o herdado do pai.
        let participante = filho
            .get_part_override()
            .filter(|doc| !doc.is_empty())
            .map(Participante::Documento)
            .or_else(|| {
                filho
                    .get_cod_part()
                    .or(self.header.cod_part)
                    .map(Participante::Codigo)
            });

        if let Some(participante) = participante {
            self.apply_participant_info(participante);
        }

        self
    }

    /// Aplica dados do produto se o código for válido
    pub(super) fn apply_itens_info(&mut self, cod_item: Option<&str>) {
        let Some(reg_0200) = cod_item.and_then(|c| self.ctx.produtos.get(c)) else {
            return;
        };

        // Só aplica NCM se estiver ausente OU igual a "00000000".
        if self.doc.cod_ncm.as_deref().is_none_or(|n| n == "00000000")
            && let Some(cod_ncm) = &reg_0200.cod_ncm
        {
            self.doc.cod_ncm = Some(cod_ncm.clone());
        }

        self.doc.tipo_item = reg_0200.tipo_item;

        if let Some(desc) = &reg_0200.descr_item {
            self.doc.descr_item = Some(desc.clone());
        }
    }

    /// Aplica dados do participante. Só o nome ausente é completado por CNPJ/CPF.
    pub(super) fn apply_participant_info(&mut self, participante: Participante<'_>) {
        let (cnpj, cpf, nome) = match participante {
            Participante::Codigo(cod) => {
                let Some(reg_0150) = self.ctx.participantes.get(cod) else {
                    return;
                };
                (
                    reg_0150.cnpj.clone(),
                    reg_0150.cpf.clone(),
                    reg_0150.nome.clone(),
                )
            }
            Participante::Documento(doc) => (
                Cnpj::new(doc).map(|cnpj| cnpj.as_str().into()),
                Cpf::new(doc).map(|cpf| cpf.as_str().into()),
                None,
            ),
        };

        self.doc.participante_nome = nome
            .or_else(|| self.ctx.obter_nome_por_cnpj(cnpj.as_deref()?))
            .or_else(|| self.ctx.obter_nome_por_cpf(cpf.as_deref()?));
        self.doc.participante_cnpj = cnpj;
        self.doc.participante_cpf = cpf;
    }

    pub(super) fn with_values_and_classification<F>(mut self, filho: &F) -> Self
    where
        F: RegistroFilho + ?Sized,
    {
        // 1. Identificadores e Classificação
        self.doc.num_item = filho.get_num_item();
        self.doc.cst = filho.get_cst_cofins();

        self.doc.natureza_bc = filho
            .get_nat_bc_cred()
            .and_then(NaturezaBaseCalculo::from_u16);

        self.doc.indicador_de_origem = filho.get_ind_orig_cred().parse_opt();

        // 2. Valores Base
        self.doc.valor_item = filho.get_valor_item();
        self.doc.valor_bc = filho.get_valor_bc_cofins();

        // 3. Tributos
        self.doc.aliq_pis = filho.get_aliq_pis();
        self.doc.aliq_cofins = filho.get_aliq_cofins();

        self.doc.valor_pis = filho.get_valor_pis();
        self.doc.valor_cofins = filho.get_valor_cofins();

        self.doc.aliq_icms = filho.get_aliq_icms();

        // Lookup de Natureza
        if let Some(desc) = filho
            .get_cod_nat()
            .and_then(|c| self.ctx.nat_operacao.get(c))
        {
            self.doc.nat_operacao = Some(desc.clone());
        }

        // Adicionar descrição complementar
        self.apply_info_complementar(filho.get_descr_compl().or_else(|| filho.get_info_compl()));

        // Lookup Contábil
        let codigo_da_conta = filho.get_cod_cta().or(self.header.cod_cta);
        self.apply_account_name(codigo_da_conta);

        self
    }

    /// Aplicar informação complementar
    pub(super) fn apply_info_complementar(&mut self, descr_compl: Option<&str>) {
        if let Some(info) = descr_compl {
            self.doc.complementar = Some(info.into());
        } else if let Some(info) = self
            .header
            .cod_inf
            .and_then(|c| self.ctx.complementar.get(c))
        {
            self.doc.complementar = Some(info.clone());
        }
    }

    /// Buscar e aplicar nome da conta contábil
    pub(super) fn apply_account_name(&mut self, cod_cta: Option<&str>) {
        if let Some(nome) = cod_cta.and_then(|c| self.ctx.contabil.get(c)) {
            self.doc.nome_da_conta = Some(nome.clone());
        }
    }

    pub(super) fn resolve_pis_correlation<F>(
        mut self,
        manager: &mut CorrelationManager,
        filho: &F,
    ) -> Self
    where
        F: RegistroFilho + ?Sized,
    {
        // 1. Se já tem valores, retorna cedo
        if self.doc.valor_pis.is_some_and(|p| p.eh_maior_que_zero())
            && self.doc.aliq_pis.is_some_and(|p| p.eh_maior_que_zero())
        {
            return self;
        }

        // 2. Determina o participante (Filho > Pai)
        let cod_participante = filho.get_part_override().or(self.header.cod_part);

        // 3. Tenta resolver via Manager
        let corr_ctx = CorrelationCriteria {
            // Informações de COFINS
            cod_item: filho.get_cod_item(),
            cfop: self.doc.cfop,
            nat_bc_cred: filho.get_nat_bc_cred(),
            part: cod_participante,
            cod_cta: filho.get_cod_cta(),
            vl_bc: filho.get_valor_bc_cofins(),
        };

        if let Some(pis_data) = manager.resolve(
            filho.get_cst_cofins(), // Assume-se que CST COFINS correlaciona com CST PIS armazenado
            filho.get_valor_item(),
            corr_ctx,
            filho.get_aliq_cofins(),
        ) {
            self.doc.aliq_pis = pis_data.aliq_pis;
            self.doc.valor_pis = pis_data.vl_pis;
        } else if self.doc.aliq_pis.is_none()
            && let Some(aliq_cof) = self.doc.aliq_cofins
        {
            if aliq_cof == ALIQ_BASICA_COF {
                self.doc.aliq_pis = Some(ALIQ_BASICA_PIS);
            } else if aliq_cof == dec!(3.0) {
                // Regra comum para lucro presumido/cumulativo
                self.doc.aliq_pis = Some(dec!(0.65));
            }
        }
        self
    }

    pub(super) fn resolve_tipo_de_operacao(mut self) -> Self {
        if self.doc.tipo_de_operacao.is_none() {
            self.doc.tipo_de_operacao = self.doc.cst.obter_tipo_operacao();
        }
        self
    }

    pub(super) fn resolve_natureza_bc(mut self) -> Self {
        // Se a natureza já existe, não fazemos nada.
        // Caso contrário, tentamos resolver via CFOP/CST.
        if self.doc.natureza_bc.is_none() {
            self.doc.natureza_bc = obter_natureza_da_bc(self.doc.cfop, self.doc.cst);
        }
        self
    }

    /// Resolve o indicador da origem da operação.
    ///
    /// Ordem de Precedência (Lógica Funcional):
    /// 1. Valor explícito já setado (vindo do campo `ind_orig_cred`).
    /// 2. Derivado do Código do Crédito (se terminar em 08 = Importação).
    /// 3. Derivado do CFOP (se for 3xxx = Importação).
    /// 4. Default: Mercado Interno.
    pub(super) fn resolve_indicador_de_origem(mut self) -> Self {
        self.doc.indicador_de_origem = self
            .doc
            .indicador_de_origem
            // 1. Prioridade: Se o código do crédito indica importação (YY=08)
            // .or_else é Lazy: só executa se o anterior for None
            .or_else(|| {
                self.doc
                    .cod_credito
                    .filter(|c| c.credito == TipoDeCredito::Importacao)
                    .map(|_| IndicadorDeOrigem::Importacao)
            })
            // 2. Fallback: Range de CFOP (3000-3999)
            .or_else(|| {
                self.doc
                    .cfop
                    .filter(|&c| is_importacao(c))
                    .map(|_| IndicadorDeOrigem::Importacao)
            })
            // 4. Fallback Padrão (Custo: Zero - Constante)
            // .or é aceitável aqui pois é um valor estático, mas or_else também funcionaria
            .or(Some(IndicadorDeOrigem::MercadoInterno));

        self
    }

    /// Resolve o tipo de crédito.
    ///
    /// Dependência direta: Requer que `resolve_indicador_de_origem` tenha sido executado antes.
    /// Utiliza o `IndicadorDeOrigem` resolvido para decidir entre fluxos de Importação ou Mercado Interno.
    pub(super) fn resolve_tipo_de_credito(mut self) -> Self {
        // Chamada limpa: não precisa passar argumentos, o método já conhece o 'self'
        self.doc.tipo_de_credito = self.calcular_tipo_de_credito();
        self
    }

    // ------------------------------------------------------------------------
    // Método Auxiliar Privado (Lógica de Negócio)
    // ------------------------------------------------------------------------

    /// Lógica de Negócio para determinar o Tipo de Crédito.
    ///
    /// Adota um estilo funcional de "cadeia de prioridades" (Chain of Responsibility).
    pub(super) fn calcular_tipo_de_credito(&self) -> Option<TipoDeCredito> {
        // Acesso direto aos campos via self.doc
        let cst_cofins = self.doc.cst;

        // 0. Validação Prévia: Se o CST não permite crédito, encerra imediatamente.
        if cst_cofins.is_some_and(|cst| !cst.eh_base_de_credito()) {
            return None;
        }

        // 1. Prioridade Máxima: Se houver um Código do Crédito (XYY) válido,
        // o Tipo de Crédito é extraído diretamente do campo 'credito' (YY).
        // 2. Segunda Prioridade: Heurística baseada no Indicador de Origem (Importação).
        // 3. Terceira Prioridade: Inferência baseada em Alíquotas e CST (Mercado Interno).
        self.doc
            .cod_credito
            .map(|cod| cod.credito)
            .or_else(|| self.inferir_por_origem())
            .or_else(|| self.inferir_por_aliquotas_e_cst())
    }

    // --- Métodos Auxiliares de Inferência ---

    #[inline]
    pub(super) fn inferir_por_origem(&self) -> Option<TipoDeCredito> {
        if matches!(
            self.doc.indicador_de_origem,
            Some(IndicadorDeOrigem::Importacao)
        ) {
            Some(TipoDeCredito::Importacao)
        } else {
            None
        }
    }

    pub(super) fn inferir_por_aliquotas_e_cst(&self) -> Option<TipoDeCredito> {
        let d = &self.doc;
        let cst_cofins = self.doc.cst;

        // Verifica se há alíquotas positivas (uso da trait DecimalExt/FloatExt definida anteriormente)
        let tem_aliquota = d.aliq_pis.eh_maior_que_zero() || d.aliq_cofins.eh_maior_que_zero();
        if !tem_aliquota {
            return None;
        }

        // Lógica de mapeamento baseada no CST
        match cst_cofins?.code() {
            // CSTs 50 a 56: Diferencia Básica de Diferenciada
            50..=56 => {
                let eh_aliq_basica =
                    d.aliq_pis.eh_igual(ALIQ_BASICA_PIS) && d.aliq_cofins.eh_igual(ALIQ_BASICA_COF);

                if eh_aliq_basica {
                    Some(TipoDeCredito::AliquotaBasica)
                } else {
                    Some(TipoDeCredito::AliquotasDiferenciadas)
                }
            }
            // CSTs 60 a 66: Créditos Presumidos
            60..=66 => {
                if cred_presumido(d.aliq_pis, d.aliq_cofins) {
                    Some(TipoDeCredito::PresumidoAgroindustria)
                } else {
                    Some(TipoDeCredito::OutrosCreditosPresumidos)
                }
            }
            _ => None,
        }
    }

    pub(super) fn build(self) -> DocsFiscais {
        let builder = self
            .resolve_tipo_de_operacao()
            .resolve_natureza_bc()
            .resolve_indicador_de_origem()
            .resolve_tipo_de_credito();

        builder.doc
    }
}
