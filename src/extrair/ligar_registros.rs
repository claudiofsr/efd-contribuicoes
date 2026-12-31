//! Liga cada registro filho ao registro pai que o declara (C100 → C170, …).

use chrono::NaiveDate;
use rust_decimal::Decimal;

use crate::{
    CodigoDoCredito, CodigoSituacaoTributaria, SpedRecordTrait, blocos::*, impl_dopai, impl_filho,
};

// ============================================================================
// SEÇÃO 2: DEFINIÇÃO DE TRAITS (ABSTRAÇÃO DE REGISTROS)
// Interfaces para normalizar o acesso aos dados dos registros de forma polimórfica.
// Cobrem TODOS os campos necessários para preencher DocsFiscais.
// ============================================================================

/// Representa um registro "Pai" (Cabeçalho) que fornece contexto para os "Filhos".
///
/// Ex: C100 (Nota) fornece dados para C170 (Itens).
pub trait RegistroPai {
    // --- Datas ---

    /// Data da Emissão do Documento Fiscal
    fn get_dt_emissao(&self) -> Option<NaiveDate> {
        None
    }
    /// Data da Entrada da Mercadoria ou Início
    /// da Execução do Serviço
    fn get_dt_entrada(&self) -> Option<NaiveDate> {
        None
    }

    // --- Identificadores e Códigos ---

    /// Código Fiscal de Operação e Prestação conforme
    /// tabela indicada no item 4.2.2
    fn get_cfop(&self) -> Option<u16> {
        None
    }
    /// Chave da Nota Fiscal Eletrônica
    fn get_chave(&self) -> Option<&str> {
        None
    }
    /// Código da conta analítica contábil
    fn get_cod_cta(&self) -> Option<&str> {
        None
    }
    /// Código da informação complementar do documento fiscal (campo 02 do Registro 0450)
    fn get_cod_inf(&self) -> Option<&str> {
        None
    }
    /// Código do item (campo 02 do Registro 0200)
    fn get_cod_item(&self) -> Option<&str> {
        None
    }
    /// Código do modelo do documento fiscal, conforme Tabela 4.1.1
    fn get_cod_mod(&self) -> Option<&str> {
        None
    }
    /// Código da Nomenclatura Comum do Mercosul
    fn get_cod_ncm(&self) -> Option<&str> {
        None
    }
    /// Código do Participante
    fn get_cod_part(&self) -> Option<&str> {
        None
    }
    /// Número do documento fiscal
    fn get_num_doc(&self) -> Option<usize> {
        None
    }

    // --- Valores de Impostos Retidos/Totais ---

    /// Valor do ISS.  Ver Registro A100
    fn get_valor_iss(&self) -> Option<Decimal> {
        None
    }
    /// Valor da base de cálculo do ICMS. Ver Registro D100
    fn get_valor_bc_icms(&self) -> Option<Decimal> {
        None
    }
    /// Valor acumulado do ICMS. Ver Registro C500
    fn get_valor_icms(&self) -> Option<Decimal> {
        None
    }
}

/// Implementação padrão para tipos nulos (registros sem pai/órfãos).
impl RegistroPai for () {} // Implementação para filhos órfãos

/// Registro "Filho" contendo detalhes do item e tributação (Ex: C170, C191).
pub trait RegistroFilho: SpedRecordTrait {
    // --- Temporal ---

    fn get_dt_emissao(&self) -> Option<NaiveDate> {
        None
    }
    fn get_dt_entrada(&self) -> Option<NaiveDate> {
        None
    }
    fn get_per_apu_cred(&self) -> Option<NaiveDate> {
        None
    }

    // Identificação por Código
    fn get_cod_cta(&self) -> Option<&str> {
        None
    }
    fn get_cod_cred(&self) -> Option<CodigoDoCredito> {
        None
    }
    fn get_cod_item(&self) -> Option<&str> {
        None
    }
    fn get_cod_mod(&self) -> Option<&str> {
        None
    }
    fn get_cod_nat(&self) -> Option<&str> {
        None
    }
    fn get_cod_part(&self) -> Option<&str> {
        None
    }

    // Identificação do Item
    fn get_num_item(&self) -> Option<u16> {
        None
    }
    fn get_descr_item(&self) -> Option<&str> {
        None
    }
    fn get_descr_compl(&self) -> Option<&str> {
        None
    }
    fn get_info_compl(&self) -> Option<&str> {
        None
    }
    // Caso com CNPJ ou CPF
    fn get_part_override(&self) -> Option<&str> {
        None
    }
    // Número do documento fiscal
    fn get_num_doc(&self) -> Option<usize> {
        None
    }

    // Classificação Fiscal
    fn get_cst_pis(&self) -> Option<CodigoSituacaoTributaria> {
        None
    }
    fn get_cst_cofins(&self) -> Option<CodigoSituacaoTributaria> {
        None
    }
    fn get_cfop(&self) -> Option<u16> {
        None
    }
    fn get_nat_bc_cred(&self) -> Option<u16> {
        None
    }
    fn get_ind_orig_cred(&self) -> Option<&str> {
        None
    }

    // Valores Monetários do Item
    fn get_valor_item(&self) -> Option<Decimal> {
        None
    }
    fn get_valor_desc(&self) -> Option<Decimal> {
        None
    }

    // PIS
    fn get_valor_bc_pis(&self) -> Option<Decimal> {
        None
    }
    fn get_aliq_pis(&self) -> Option<Decimal> {
        None
    }
    fn get_valor_pis(&self) -> Option<Decimal> {
        None
    }

    // COFINS
    fn get_valor_bc_cofins(&self) -> Option<Decimal> {
        None
    }
    fn get_aliq_cofins(&self) -> Option<Decimal> {
        None
    }
    fn get_valor_cofins(&self) -> Option<Decimal> {
        None
    }

    // Outros Tributos (ICMS, ISS, IPI)
    fn get_valor_iss(&self) -> Option<Decimal> {
        None
    }
    fn get_valor_ipi(&self) -> Option<Decimal> {
        None
    }
    fn get_valor_icms(&self) -> Option<Decimal> {
        None
    }

    fn get_aliq_icms(&self) -> Option<Decimal> {
        None
    }
    fn get_valor_bc_icms(&self) -> Option<Decimal> {
        None
    }
    fn get_valor_icms_st(&self) -> Option<Decimal> {
        None
    }
    fn get_valor_bc_icms_st(&self) -> Option<Decimal> {
        None
    }
}

// ============================================================================
// SEÇÃO 4: BINDINGS (Mapeamento Struct -> Traits)
// ============================================================================

// Bloco A
impl_dopai!(RegistroA100, {
    get_dt_emissao: dt_doc, get_dt_entrada: dt_exe_serv, get_chave: chv_nfse,
    get_cod_part: cod_part, get_num_doc: num_doc, get_valor_iss: vl_iss
});
impl_filho!(RegistroA170, {
    get_num_item: num_item, get_cod_item: cod_item, get_descr_compl: descr_compl, get_valor_item: vl_item,
    get_valor_desc: vl_desc, get_nat_bc_cred: nat_bc_cred, get_ind_orig_cred: ind_orig_cred,
    get_cst_pis: cst_pis, get_valor_bc_pis: vl_bc_pis, get_aliq_pis: aliq_pis, get_valor_pis: vl_pis,
    get_cst_cofins: cst_cofins, get_valor_bc_cofins: vl_bc_cofins, get_aliq_cofins: aliq_cofins,
    get_valor_cofins: vl_cofins, get_cod_cta: cod_cta
});

// Bloco C
impl_dopai!(RegistroC100, {
    get_dt_emissao: dt_doc, get_dt_entrada: dt_e_s, get_chave: chv_nfe,
    get_cod_part: cod_part, get_cod_mod: cod_mod, get_num_doc: num_doc,
});
impl_dopai!(RegistroC110, {
    get_cod_inf: cod_inf
});
impl_filho!(RegistroC170, {
    get_num_item: num_item, get_cod_item: cod_item, get_descr_compl: descr_compl,
    get_cst_pis: cst_pis, get_cst_cofins: cst_cofins,
    get_cfop: cfop, get_cod_nat: cod_nat, get_cod_cta: cod_cta,
    get_valor_item: vl_item, get_valor_desc: vl_desc,
    get_valor_bc_pis: vl_bc_pis, get_aliq_pis: aliq_pis, get_valor_pis: vl_pis,
    get_valor_bc_cofins: vl_bc_cofins, get_aliq_cofins: aliq_cofins, get_valor_cofins: vl_cofins,
    get_valor_bc_icms: vl_bc_icms, get_aliq_icms: aliq_icms, get_valor_icms: vl_icms,
    get_valor_bc_icms_st: vl_bc_icms_st, get_valor_icms_st: vl_icms_st, get_valor_ipi: vl_ipi
});
impl_filho!(RegistroC175, {
    get_valor_item: vl_opr, get_cst_pis: cst_pis, get_cst_cofins: cst_cofins, get_cfop: cfop,
    get_valor_bc_pis: vl_bc_pis, get_aliq_pis: aliq_pis, get_valor_pis: vl_pis,
    get_valor_bc_cofins: vl_bc_cofins, get_aliq_cofins: aliq_cofins, get_valor_cofins: vl_cofins,
    get_cod_cta: cod_cta, get_info_compl: info_compl
});

// Blocos Especiais (filhos que agem como itens)
impl_dopai!(RegistroC180, {
   get_dt_emissao: dt_doc_ini, get_cod_mod: cod_mod,
   get_cod_item: cod_item, get_cod_ncm: cod_ncm
});
impl_filho!(RegistroC181, {
    get_cst_pis: cst_pis, get_cfop: cfop, get_valor_item: vl_item,
    get_valor_bc_pis: vl_bc_pis, get_aliq_pis: aliq_pis,
    get_valor_pis: vl_pis, get_cod_cta: cod_cta
});
impl_filho!(RegistroC185, {
    get_cst_cofins: cst_cofins, get_cfop: cfop, get_valor_item: vl_item,
    get_valor_bc_cofins: vl_bc_cofins, get_aliq_cofins: aliq_cofins,
    get_valor_cofins: vl_cofins, get_cod_cta: cod_cta
});

/*
Procedimento adotado para registros especiais.
O registro pai C190 possui os registros filhos: C191, C195, C198 e C199.
Os registros C198 e C199 são posteriores aos registros registros C191 e C195.
Objetivo: reter informações dos registros C198 e C199 e transmiti-las aos registros C191 e C195.

Mesmo procedimento para C499, pois os registros C499 são posteriores aos registros C491 e C495.
Mesmo procedimento para D609, pois os registros D609 são posteriores aos registros D601 e D605.
*/

impl_dopai!(RegistroC190, {
    get_dt_emissao: dt_ref_ini, get_cod_mod: cod_mod,
    get_cod_item: cod_item, get_cod_ncm: cod_ncm,
});
impl_filho!(RegistroC191, {
    get_part_override: cnpj_cpf_part, get_cfop: cfop, get_cod_cta: cod_cta,
    get_cst_pis: cst_pis, get_valor_item: vl_item, get_valor_bc_pis: vl_bc_pis,
    get_aliq_pis: aliq_pis, get_valor_pis: vl_pis,
});
impl_filho!(RegistroC195, {
    get_part_override: cnpj_cpf_part, get_cfop: cfop, get_cod_cta: cod_cta,
    get_cst_cofins: cst_cofins, get_valor_item: vl_item, get_valor_bc_cofins: vl_bc_cofins,
    get_aliq_cofins: aliq_cofins, get_valor_cofins: vl_cofins,
});

impl_dopai!(RegistroC380, { get_dt_emissao: dt_doc_ini, get_cod_mod: cod_mod });
impl_filho!(RegistroC381, {
    get_valor_item: vl_item, get_cst_pis: cst_pis, get_valor_bc_pis: vl_bc_pis,
    get_aliq_pis: aliq_pis, get_valor_pis: vl_pis, get_cod_item: cod_item, get_cod_cta: cod_cta
});
impl_filho!(RegistroC385, {
    get_valor_item: vl_item, get_cst_cofins: cst_cofins, get_aliq_cofins: aliq_cofins,
    get_valor_cofins: vl_cofins, get_valor_bc_cofins: vl_bc_cofins,
    get_cod_item: cod_item, get_cod_cta: cod_cta
});

impl_dopai!(RegistroC395, {
    get_dt_emissao: dt_doc, get_cod_part: cod_part,
    get_cod_mod: cod_mod, get_num_doc: num_doc
});
impl_filho!(RegistroC396, {
    get_cod_item: cod_item, get_valor_item: vl_item, get_nat_bc_cred: nat_bc_cred,
    get_cst_pis: cst_pis, get_valor_bc_pis: vl_bc_pis, get_aliq_pis: aliq_pis, get_valor_pis: vl_pis,
    get_cst_cofins: cst_cofins, get_valor_bc_cofins: vl_bc_cofins, get_aliq_cofins: aliq_cofins,
    get_valor_cofins: vl_cofins, get_cod_cta: cod_cta
});

impl_dopai!(RegistroC400, { get_cod_mod: cod_mod }); // Reter info para posterior uso por reg C485
impl_dopai!(RegistroC405, { get_dt_emissao: dt_doc }); // Reter info para posterior uso por reg C485
impl_filho!(RegistroC481, {
    get_valor_item: vl_item, get_cst_pis: cst_pis, get_aliq_pis: aliq_pis,
    get_valor_pis: vl_pis, get_valor_bc_pis: vl_bc_pis,
    get_cod_item: cod_item, get_cod_cta: cod_cta
});
impl_filho!(RegistroC485, {
    get_valor_item: vl_item, get_cst_cofins: cst_cofins, get_aliq_cofins: aliq_cofins,
    get_valor_cofins: vl_cofins, get_valor_bc_cofins: vl_bc_cofins,
    get_cod_item: cod_item, get_cod_cta: cod_cta
});

impl_dopai!(RegistroC490, { get_dt_emissao: dt_doc_ini, get_cod_mod: cod_mod });
impl_filho!(RegistroC491, {
    get_cod_item: cod_item, get_cfop: cfop, get_valor_item: vl_item, get_cst_pis: cst_pis,
    get_valor_bc_pis: vl_bc_pis, get_aliq_pis: aliq_pis, get_valor_pis: vl_pis, get_cod_cta: cod_cta
});
impl_filho!(RegistroC495, {
    get_cod_item: cod_item, get_valor_item: vl_item, get_cst_cofins: cst_cofins,
    get_aliq_cofins: aliq_cofins, get_valor_cofins: vl_cofins,
    get_valor_bc_cofins: vl_bc_cofins, get_cfop: cfop, get_cod_cta: cod_cta
});

impl_dopai!(RegistroC500, {
    get_dt_emissao: dt_doc, get_dt_entrada: dt_ent,
    get_cod_part: cod_part, get_cod_mod: cod_mod,
    get_num_doc: num_doc, get_valor_icms: vl_icms,
    get_cod_inf: cod_inf, get_chave: chv_doce,
});
impl_filho!(RegistroC501, {
    get_cst_pis: cst_pis, get_valor_item: vl_item, get_nat_bc_cred: nat_bc_cred,
    get_valor_bc_pis: vl_bc_pis, get_aliq_pis: aliq_pis, get_valor_pis: vl_pis,
    get_cod_cta: cod_cta
});
impl_filho!(RegistroC505, {
    get_cst_cofins: cst_cofins, get_valor_item: vl_item, get_nat_bc_cred: nat_bc_cred,
    get_valor_bc_cofins: vl_bc_cofins, get_aliq_cofins: aliq_cofins, get_valor_cofins: vl_cofins,
    get_cod_cta: cod_cta
});

impl_dopai!(RegistroC600, { get_dt_emissao: dt_doc, get_cod_mod: cod_mod });
impl_filho!(RegistroC601, {
    get_valor_item: vl_item, get_cst_pis: cst_pis, get_valor_bc_pis: vl_bc_pis,
    get_aliq_pis: aliq_pis, get_valor_pis: vl_pis, get_cod_cta: cod_cta
});
impl_filho!(RegistroC605, {
    get_valor_item: vl_item, get_cst_cofins: cst_cofins, get_aliq_cofins: aliq_cofins,
    get_valor_cofins: vl_cofins, get_valor_bc_cofins: vl_bc_cofins, get_cod_cta: cod_cta
});

impl_dopai!(RegistroC860, { get_dt_emissao: dt_doc, get_cod_mod: cod_mod });
impl_filho!(RegistroC870, {
    get_valor_item: vl_item, get_cst_pis: cst_pis, get_cst_cofins: cst_cofins, get_cfop: cfop,
    get_valor_bc_pis: vl_bc_pis, get_aliq_pis: aliq_pis, get_valor_pis: vl_pis,
    get_aliq_cofins: aliq_cofins, get_valor_cofins: vl_cofins,
    get_valor_bc_cofins: vl_bc_cofins, get_cod_item: cod_item, get_cod_cta: cod_cta
});
impl_filho!(RegistroC880, {
    get_cod_item: cod_item, get_valor_item: vl_item, get_cst_pis: cst_pis,
    get_cst_cofins: cst_cofins, get_cfop: cfop, get_valor_pis: vl_pis,
    get_valor_cofins: vl_cofins, get_cod_cta: cod_cta
});

// Bloco D
impl_dopai!(RegistroD100, {
    get_cod_part: cod_part, get_cod_mod: cod_mod,
    get_num_doc: num_doc, get_chave: chv_cte,
    get_dt_emissao: dt_doc, get_dt_entrada: dt_a_p,
    get_valor_bc_icms: vl_bc_icms, get_valor_icms: vl_icms,
    get_cod_inf: cod_inf, get_cod_cta: cod_cta,
});
impl_filho!(RegistroD101, {
    get_nat_bc_cred: nat_bc_cred, get_valor_item: vl_item, get_cst_pis: cst_pis,
    get_aliq_pis: aliq_pis, get_valor_pis: vl_pis, get_valor_bc_pis: vl_bc_pis,
    get_cod_cta: cod_cta
});
impl_filho!(RegistroD105, {
    get_nat_bc_cred: nat_bc_cred, get_valor_item: vl_item, get_cst_cofins: cst_cofins,
    get_aliq_cofins: aliq_cofins, get_valor_cofins: vl_cofins, get_valor_bc_cofins: vl_bc_cofins,
    get_cod_cta: cod_cta
});

impl_dopai!(RegistroD200, {
    get_dt_emissao: dt_ref, get_cod_mod: cod_mod, get_num_doc: num_doc_ini,
    get_cfop: cfop,
});
impl_filho!(RegistroD201, {
    get_valor_item: vl_item, get_cst_pis: cst_pis, get_valor_bc_pis: vl_bc_pis,
    get_aliq_pis: aliq_pis, get_valor_pis: vl_pis, get_cod_cta: cod_cta
});
impl_filho!(RegistroD205, {
    get_valor_item: vl_item, get_cst_cofins: cst_cofins, get_aliq_cofins: aliq_cofins,
    get_valor_cofins: vl_cofins, get_valor_bc_cofins: vl_bc_cofins, get_cod_cta: cod_cta
});

impl_filho!(RegistroD300, {
    get_dt_emissao: dt_ref, get_cfop: cfop, get_valor_item: vl_doc,
    get_cst_pis: cst_pis, get_cst_cofins: cst_cofins,
    get_valor_bc_pis: vl_bc_pis, get_aliq_pis: aliq_pis, get_aliq_cofins: aliq_cofins,
    get_valor_pis: vl_pis, get_valor_cofins: vl_cofins,
    get_valor_bc_cofins: vl_bc_cofins,
    get_cod_mod: cod_mod, get_cod_cta: cod_cta,
});
impl_filho!(RegistroD350, {
    get_dt_emissao: dt_doc, get_cod_mod: cod_mod, get_valor_item: vl_brt,
    get_cst_pis: cst_pis, get_cst_cofins: cst_cofins,
    get_valor_bc_pis: vl_bc_pis, get_aliq_pis: aliq_pis, get_valor_pis: vl_pis,
    get_aliq_cofins: aliq_cofins, get_valor_cofins: vl_cofins,
    get_valor_bc_cofins: vl_bc_cofins, get_cod_cta: cod_cta
});

impl_dopai!(RegistroD500, {
    get_dt_emissao: dt_doc, get_dt_entrada: dt_a_p, get_cod_part: cod_part,
    get_cod_mod: cod_mod, get_cod_inf: cod_inf, get_num_doc: num_doc,
});
impl_filho!(RegistroD501, {
    get_nat_bc_cred: nat_bc_cred, get_valor_item: vl_item, get_cst_pis: cst_pis,
    get_valor_bc_pis: vl_bc_pis, get_aliq_pis: aliq_pis, get_valor_pis: vl_pis,
    get_cod_cta: cod_cta
});
impl_filho!(RegistroD505, {
    get_nat_bc_cred: nat_bc_cred, get_valor_item: vl_item, get_cst_cofins: cst_cofins,
    get_aliq_cofins: aliq_cofins, get_valor_cofins: vl_cofins,
    get_valor_bc_cofins: vl_bc_cofins, get_cod_cta: cod_cta
});

impl_dopai!(RegistroD600, {
    get_dt_emissao: dt_doc_ini, get_cod_mod: cod_mod,
    get_valor_icms: vl_icms, get_valor_bc_icms: vl_bc_icms
});
impl_filho!(RegistroD601, {
    get_valor_item: vl_item, get_cst_pis: cst_pis, get_valor_bc_pis: vl_bc_pis,
    get_aliq_pis: aliq_pis, get_valor_pis: vl_pis, get_cod_cta: cod_cta
});
impl_filho!(RegistroD605, {
    get_valor_item: vl_item, get_cst_cofins: cst_cofins, get_aliq_cofins: aliq_cofins,
    get_valor_cofins: vl_cofins, get_valor_bc_cofins: vl_bc_cofins,  get_cod_cta: cod_cta
});

// Bloco F
// F100 é Híbrido: tem dados de cabeçalho e de item na mesma linha
impl_filho!(RegistroF100, {
    get_cod_part: cod_part, get_cod_item: cod_item, get_dt_emissao: dt_oper, get_valor_item: vl_oper,

    get_cst_pis: cst_pis, get_valor_bc_pis: vl_bc_pis,
    get_aliq_pis: aliq_pis, get_valor_pis: vl_pis,

    get_cst_cofins: cst_cofins, get_valor_bc_cofins: vl_bc_cofins, get_aliq_cofins: aliq_cofins,
    get_valor_cofins: vl_cofins,

    get_nat_bc_cred: nat_bc_cred, get_ind_orig_cred: ind_orig_cred,
    get_cod_cta: cod_cta, get_descr_compl: desc_doc_oper,
});

impl_filho!(RegistroF120, {
    get_valor_item: vl_oper_dep, get_descr_item: desc_bem_imob, get_nat_bc_cred: nat_bc_cred,
    get_cst_pis: cst_pis, get_cst_cofins: cst_cofins, get_aliq_pis: aliq_pis,
    get_valor_pis: vl_pis, get_aliq_cofins: aliq_cofins, get_valor_cofins: vl_cofins,
    get_valor_bc_cofins: vl_bc_cofins, get_descr_compl: desc_bem_imob, get_cod_cta: cod_cta,
    get_ind_orig_cred: ind_orig_cred,
});

impl_filho!(RegistroF130, {
    get_dt_emissao: mes_oper_aquis,
    get_nat_bc_cred: nat_bc_cred, get_cod_cta: cod_cta,
    get_valor_item: vl_bc_cofins, get_descr_item: desc_bem_imob,
    get_cst_pis: cst_pis, get_cst_cofins: cst_cofins, get_aliq_pis: aliq_pis,
    get_valor_pis: vl_pis, get_aliq_cofins: aliq_cofins, get_valor_cofins: vl_cofins,
    get_valor_bc_cofins: vl_bc_cofins, get_descr_compl: desc_bem_imob,
    get_ind_orig_cred: ind_orig_cred,
});

impl_filho!(RegistroF150, {
    get_nat_bc_cred: nat_bc_cred, get_cod_cta: cod_cta,
    get_valor_item: vl_tot_est, get_descr_item: desc_est, get_cst_pis: cst_pis,
    get_cst_cofins: cst_cofins, get_aliq_pis: aliq_pis, get_valor_pis: vl_cred_pis,
    get_aliq_cofins: aliq_cofins, get_valor_cofins: vl_cred_cofins,
    get_valor_bc_cofins: vl_bc_est, get_descr_compl: desc_est
});

impl_filho!(RegistroF200, {
    get_part_override: cpf_cnpj_adqu,
    get_dt_emissao: dt_oper, get_valor_item: vl_tot_rec, get_info_compl: inf_comp,
    get_cst_pis: cst_pis, get_cst_cofins: cst_cofins,
    get_aliq_pis: aliq_pis, get_valor_pis: vl_pis, get_aliq_cofins: aliq_cofins,
    get_valor_cofins: vl_cofins, get_valor_bc_cofins: vl_bc_cofins
});

impl_filho!(RegistroF205, {
    get_valor_item: vl_cus_inc_per_esc,
    get_cst_pis: cst_pis, get_cst_cofins: cst_cofins,
    get_aliq_pis: aliq_pis, get_aliq_cofins: aliq_cofins,
    // VL_BC_CUS_INC é acumulado: só os créditos do período são levados.
    get_valor_pis: vl_cred_pis_desc, get_valor_cofins: vl_cred_cofins_desc,
});
impl_filho!(RegistroF210, {
    get_valor_item: vl_cus_orc,
    get_cst_pis: cst_pis, get_cst_cofins: cst_cofins,
    get_aliq_pis: aliq_pis, get_aliq_cofins: aliq_cofins,
    get_valor_bc_pis: vl_bc_cred, get_valor_bc_cofins: vl_bc_cred,
    get_valor_pis: vl_cred_pis_util, get_valor_cofins: vl_cred_cofins_util,
});

impl_filho!(RegistroF500, {
    get_valor_item: vl_rec_caixa, get_info_compl: info_compl,
    get_cst_pis: cst_pis, get_cst_cofins: cst_cofins,
    get_aliq_pis: aliq_pis, get_aliq_cofins: aliq_cofins,
    get_valor_pis: vl_pis, get_valor_cofins: vl_cofins, get_cod_cta: cod_cta,
    get_valor_bc_pis: vl_bc_pis, get_valor_bc_cofins: vl_bc_cofins,
});
impl_filho!(RegistroF510, {
    get_valor_item: vl_rec_caixa, get_info_compl: info_compl,
    get_cst_pis: cst_pis, get_cst_cofins: cst_cofins,
    get_valor_pis: vl_pis, get_valor_cofins: vl_cofins,
    get_cod_mod: cod_mod, get_cfop: cfop, get_cod_cta: cod_cta,
});
impl_filho!(RegistroF525, {
    get_valor_item: vl_rec, get_info_compl: info_compl,
    get_cst_pis: cst_pis, get_cst_cofins: cst_cofins,
    get_cod_cta: cod_cta, get_num_doc: num_doc,
    get_cod_item: cod_item, get_part_override: cnpj_cpf

});
impl_filho!(RegistroF550, {
    get_valor_item: vl_rec_comp, get_info_compl: info_compl,
    get_cst_pis: cst_pis, get_cst_cofins: cst_cofins,
    get_aliq_pis: aliq_pis, get_aliq_cofins: aliq_cofins,
    get_valor_pis: vl_pis, get_valor_cofins: vl_cofins,
    get_valor_bc_pis: vl_bc_pis, get_valor_bc_cofins: vl_bc_cofins,
    get_cod_mod: cod_mod, get_cfop: cfop, get_cod_cta: cod_cta,
});
impl_filho!(RegistroF560, {
    get_valor_item: vl_rec_comp, get_info_compl: info_compl,
    get_cst_pis: cst_pis, get_cst_cofins: cst_cofins,
    get_valor_pis: vl_pis, get_valor_cofins: vl_cofins,
    get_cod_mod: cod_mod, get_cfop: cfop, get_cod_cta: cod_cta,
});

// Bloco I
impl_filho!(RegistroI100, {
    get_valor_item: vl_rec, get_info_compl: info_compl, get_cst_pis: cst_pis_cofins,
    get_cst_cofins: cst_pis_cofins, get_aliq_pis: aliq_pis, get_valor_pis: vl_pis,
    get_aliq_cofins: aliq_cofins, get_valor_cofins: vl_cofins, get_valor_bc_cofins: vl_bc_cofins
});

// Bloco M (Campos Específicos em M505)

//impl_filho!(RegistroM500, { get_cod_cred: cod_cred, get_aliq_cofins: aliq_cofins, get_valor_bc_cofins: vl_bc_cofins });
impl_filho!(RegistroM105, {
    get_cst_pis: cst_pis, get_valor_bc_pis: vl_bc_pis,
    get_nat_bc_cred: nat_bc_cred, get_info_compl: desc_cred,
});
impl_filho!(RegistroM505, {
    get_cst_cofins: cst_cofins, get_valor_bc_cofins: vl_bc_cofins,
    get_nat_bc_cred: nat_bc_cred, get_info_compl: desc_cred,
});

// Bloco 1
impl_filho!(Registro1100, { get_cod_cred: cod_cred, get_per_apu_cred: per_apu_cred });
impl_filho!(Registro1500, { get_cod_cred: cod_cred, get_per_apu_cred: per_apu_cred });
