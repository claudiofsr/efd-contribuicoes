//! Converte os registros de apuração (M e 1) em linhas de detalhe.

use chrono::{Datelike, NaiveDate};
use rust_decimal::Decimal;
use rust_decimal_macros::dec;

use crate::{
    CodigoDoCredito, DECIMAL_VALOR, DecimalExt, DocsFiscais, MesesDoAno, SpedContext,
    TipoDeOperacao, blocos::*,
};

use super::*;
use crate::Tributo::{self, Cofins, Pis};
use claudiofsr_lib::{FormatStyle, thousands_separator};

pub fn build_m100(reg: &RegistroM100, ctx: &SpedContext) -> Vec<DocsFiscais> {
    let mut b = DocsBuilder::new(ctx, "M100", reg.line_number, None); // Builder base imutável

    b.doc.estabelecimento_cnpj = ctx.matriz_estabelecimento_cnpj.clone();
    b.doc.estabelecimento_nome = ctx.matriz_estabelecimento_nome.clone();

    // Configuração base (com clone barato pois usa Arc e Option<Copy>)
    let make_base = || {
        let mut builder = b.clone();
        builder.doc.data_emissao = ctx.periodo_de_apuracao;
        builder.doc.aliq_pis = reg.aliq_pis;
        builder.doc.valor_bc = reg.vl_bc_pis;
        builder.doc.cod_credito = reg.cod_cred;
        builder
    };

    // Gera os ajustes funcionalmente
    generate_adjustments(
        make_base(),
        reg.vl_ajus_acres,
        reg.vl_ajus_reduc,
        reg.vl_cred_desc,
    )
}

pub fn build_m500(reg: &RegistroM500, ctx: &SpedContext) -> Vec<DocsFiscais> {
    let mut b = DocsBuilder::new(ctx, "M500", reg.line_number, None);

    b.doc.estabelecimento_cnpj = ctx.matriz_estabelecimento_cnpj.clone();
    b.doc.estabelecimento_nome = ctx.matriz_estabelecimento_nome.clone();

    let make_base = || {
        let mut builder = b.clone();
        builder.doc.data_emissao = ctx.periodo_de_apuracao;
        builder.doc.aliq_cofins = reg.aliq_cofins;
        builder.doc.valor_bc = reg.vl_bc_cofins;
        builder.doc.cod_credito = reg.cod_cred;
        builder
    };

    generate_adjustments(
        make_base(),
        reg.vl_ajus_acres,
        reg.vl_ajus_reduc,
        reg.vl_cred_desc,
    )
}

/// Gera vetor de documentos de ajuste de forma funcional
fn generate_adjustments(
    base_builder: DocsBuilder,
    acres: Option<Decimal>,
    reduc: Option<Decimal>,
    desc: Option<Decimal>,
) -> Vec<DocsFiscais> {
    // Mapeamento: (Valor, TipoDeOperacao, Multiplicador de Sinal)
    // 3: Ajuste de Acréscimo (+)
    // 4: Ajuste de Redução (-)
    // 5: Desconto da Contribuição (-)
    [
        (desc, TipoDeOperacao::DescontoNoPeriodo, dec!(-1.0)),
        (reduc, TipoDeOperacao::AjusteReducao, dec!(-1.0)),
        (acres, TipoDeOperacao::AjusteAcrescimo, dec!(1.0)),
    ]
    .into_iter()
    .filter_map(|(val_opt, op, signal)| {
        // Filtra valores > 0.0 (ignorando nulos ou zero)
        val_opt.filter(|v| v.eh_maior_que_zero()).map(|v| {
            let mut builder = base_builder.clone();
            // Aplica valor com o sinal correto (abs * signal)
            builder.doc.valor_item = Some(v.abs() * signal);
            builder.doc.tipo_de_operacao = Some(op);
            builder.build() // Chama o build final aqui
        })
    })
    .collect()
}

/// Constrói o documento de Controle de Crédito (1100/1500).
///
/// - Filtra registros do próprio mês (tratados no Bloco M).
/// - Valida semanticamente o código do crédito (XYY).
/// - Atribui origem (Importação vs Mercado Interno).
/// - Define o valor como negativo (desconto).
///
/// Retorna uma tupla: (Documento Opcional, Mensagem de Erro Opcional)
pub fn build_ctrl_credito(
    line: usize,
    reg_name: &str,
    vl_cred_desc: Option<Decimal>, // Valor do Crédito descontado neste período de escrituração.
    cod_cred: Option<CodigoDoCredito>,
    per_apu: Option<NaiveDate>,
    ctx: &SpedContext,
) -> Option<(DocsFiscais, String)> {
    // 1. Validação de Entrada (Fail Fast)
    let codigo_do_credito = cod_cred?;

    // Obter Tributo
    let contribuicao: Tributo = match reg_name {
        "1100" => Pis,
        "1500" => Cofins,
        _ => return None,
    };

    // 2. Filtro de Data (Fail Fast - O(1))
    // Só processa se o Período de Origem (mês/ano) for DIFERENTE do Período Atual.
    // Se for o mesmo mês/ano, trata-se de crédito do próprio período (já tratado no Bloco M),
    // mesmo que `dt_ini` do registro 0000 não seja o dia 01.
    let (pa_origem, pa_atual) = match (per_apu, ctx.periodo_de_apuracao) {
        (Some(orig), Some(curr)) if (orig.year(), orig.month()) != (curr.year(), curr.month()) => {
            (orig, curr)
        }
        _ => return None,
    };

    // 3. Validação de Valor: Extrai o valor se for válido (Some e != 0)
    let credito_descontado = vl_cred_desc.map(|c| c.abs()).filter(|c| !c.is_zero())?;

    // 4. Construção do Documento
    let mut b = DocsBuilder::new(ctx, reg_name, line, None);

    // 5. Configuração dos Valores e Tipos
    b.doc.valor_item = Some(-credito_descontado); // Sinal negativo para desconto
    b.doc.cod_credito = cod_cred; // Passa o código bruto para o Builder resolver

    // Tipo 6: Desconto Efetuado em Período Posterior (Conforme Regras SPED)
    b.doc.tipo_de_operacao = Some(TipoDeOperacao::DescontoPosterior);

    // 5. Contexto Organizacional (Matriz)
    b.doc.estabelecimento_cnpj = ctx.matriz_estabelecimento_cnpj.clone();
    b.doc.estabelecimento_nome = ctx.matriz_estabelecimento_nome.clone();

    // 6. Definição Temporal
    // O registro pertence contabilmente ao passado (Origem), mas foi emitido/usado no presente (Emissão).
    b.doc.periodo_de_apuracao = Some(pa_origem);
    b.doc.mes = MesesDoAno::try_from(pa_origem.month()).ok();
    b.doc.ano = Some(pa_origem.year());
    b.doc.trimestre = Some(pa_origem.quarter());
    b.doc.data_emissao = ctx.periodo_de_apuracao;

    let doc = b.build();

    // 7. Validação Final (Segurança)
    // Se o Builder não conseguiu determinar o tipo de crédito (código inválido),
    // retornamos None para ignorar o registro, replicando o comportamento original.
    doc.tipo_de_credito?;

    // 8. Gerar Mensagem (Retorna String)
    let valor_formatado =
        thousands_separator(-credito_descontado, DECIMAL_VALOR, FormatStyle::PtBr);
    let msg = format!(
        "Verificado 'Valor do Crédito descontado neste período de escrituração', \
        porém 'Crédito Apurado em Período de Apuração Anterior'.\n\
        'Valor do Crédito descontado neste período de escrituração' --> Período de Escrituração Atual  = {:02}/{:04}.\n\
        'Crédito Apurado em Período de Apuração Anterior' --> Período de Apuração de Origem do Crédito = {:02}/{:04}.\n\
        Código do Crédito: {}\n\
        Valor das Deduções ou Descontos de {}: {}\n\n",
        pa_atual.month(),
        pa_atual.year(),
        pa_origem.month(),
        pa_origem.year(),
        codigo_do_credito,
        contribuicao,
        valor_formatado
    );

    // Retorna o documento E a mensagem
    Some((doc, msg))
}
