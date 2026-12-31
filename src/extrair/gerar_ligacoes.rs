//! Macros que ligam registros pai e filho e geram as linhas de detalhe.

/// Implementa RegistroPai para mapear campos da Struct para a Trait
#[macro_export]
macro_rules! impl_dopai {
    ($struct:ident, { $($trait_fn:ident : $field:ident),* $(,)? }) => {
        impl $crate::RegistroPai for $struct {
            $( $crate::impl_dopai!(@map $trait_fn, $field); )*
        }
    };
    // Datas e Decimais (Copy types) retornam valor
    // Datas de Emissão e Entrada
    (@map get_dt_emissao, $v:ident) => { fn get_dt_emissao(&self) -> Option<NaiveDate> { self.$v } };
    (@map get_dt_entrada, $v:ident) => { fn get_dt_entrada(&self) -> Option<NaiveDate> { self.$v } };

    // Métodos que retornam referência (&str)
    (@map get_cfop, $v:ident) => { fn get_cfop(&self) -> Option<u16> { self.$v } };
    (@map get_chave, $v:ident) => { fn get_chave(&self) -> Option<&str> { self.$v.as_deref() } };
    (@map get_cod_cta, $v:ident) => { fn get_cod_cta(&self) -> Option<&str> { self.$v.as_deref() } };
    (@map get_cod_inf, $v:ident) => { fn get_cod_inf(&self) -> Option<&str> { self.$v.as_deref() } };
    (@map get_cod_item, $v:ident) => { fn get_cod_item(&self) -> Option<&str> { self.$v.as_deref() } };
    (@map get_cod_mod, $v:ident) => { fn get_cod_mod(&self) -> Option<&str> { self.$v.as_deref() } };
    (@map get_cod_ncm, $v:ident) => { fn get_cod_ncm(&self) -> Option<&str> { self.$v.as_deref() } };
    (@map get_cod_part, $v:ident) => { fn get_cod_part(&self) -> Option<&str> { self.$v.as_deref() } };
    (@map get_num_doc, $v:ident) => { fn get_num_doc(&self) -> Option<usize> { self.$v } };
    (@map get_valor_iss, $v:ident) => { fn get_valor_iss(&self) -> Option<Decimal> { self.$v } };
    (@map get_valor_bc_icms, $v:ident) => { fn get_valor_bc_icms(&self) -> Option<Decimal> { self.$v } };
    (@map get_valor_icms, $v:ident) => { fn get_valor_icms(&self) -> Option<Decimal> { self.$v } };

    // Safety catch
    (@map $other:ident, $v:ident) => { compile_error!(concat!("Chave desconhecida '", stringify!($other), "' em impl_dopai!")); };
}

/// Implementa RegistroFilho para mapear campos da Struct para a Trait
#[macro_export]
macro_rules! impl_filho {
    ($struct:ident, { $($trait_fn:ident : $field:ident),* $(,)? }) => {
        impl $crate::RegistroFilho for $struct {
            $( $crate::impl_filho!(@map $trait_fn, $field); )*
        }
    };
    // Datas de Emissão e Entrada
    (@map get_dt_emissao, $v:ident) => { fn get_dt_emissao(&self) -> Option<NaiveDate> { self.$v } };
    (@map get_dt_entrada, $v:ident) => { fn get_dt_entrada(&self) -> Option<NaiveDate> { self.$v } };
    (@map get_per_apu_cred, $v:ident) => { fn get_per_apu_cred(&self) -> Option<NaiveDate> { self.$v } };

    // Identificação por Código
    (@map get_cod_cred, $v:ident) => { fn get_cod_cred(&self) -> Option<$crate::CodigoDoCredito> { self.$v } };
    (@map get_cod_item, $v:ident) => { fn get_cod_item(&self) -> Option<&str> { self.$v.as_deref() } };
    (@map get_cod_mod, $v:ident) => { fn get_cod_mod(&self) -> Option<&str> { self.$v.as_deref() } };
    (@map get_cod_nat, $v:ident) => { fn get_cod_nat(&self) -> Option<&str> { self.$v.as_deref() } };
    (@map get_cod_part, $v:ident) => { fn get_cod_part(&self) -> Option<&str> { self.$v.as_deref() } };
    (@map get_cod_cta, $v:ident) => { fn get_cod_cta(&self) -> Option<&str> { self.$v.as_deref() } };

    // Identificação do Item
    (@map get_num_item, $v:ident) => { fn get_num_item(&self) -> Option<u16> { self.$v } };
    (@map get_descr_item, $v:ident) => { fn get_descr_item(&self) -> Option<&str> { self.$v.as_deref() } };
    (@map get_descr_compl, $v:ident) => { fn get_descr_compl(&self) -> Option<&str> { self.$v.as_deref() } };
    (@map get_info_compl, $v:ident) => { fn get_info_compl(&self) -> Option<&str> { self.$v.as_deref() } };
    (@map get_part_override, $v:ident) => { fn get_part_override(&self) -> Option<&str> { self.$v.as_deref() } };
    (@map get_num_doc, $v:ident) => { fn get_num_doc(&self) -> Option<usize> { self.$v } };

    // Classificação Fiscal
    (@map get_cst_pis, $v:ident) => { fn get_cst_pis(&self) -> Option<$crate::CodigoSituacaoTributaria> { self.$v } };
    (@map get_cst_cofins, $v:ident) => { fn get_cst_cofins(&self) -> Option<$crate::CodigoSituacaoTributaria> { self.$v } };
    (@map get_cfop, $v:ident) => { fn get_cfop(&self) -> Option<u16> { self.$v } };
    (@map get_nat_bc_cred, $v:ident) => { fn get_nat_bc_cred(&self) -> Option<u16> { self.$v } };
    (@map get_ind_orig_cred, $v:ident) => { fn get_ind_orig_cred(&self) -> Option<&str> { self.$v.as_deref() } };

    // Decimal/Copy
    (@map get_valor_item, $v:ident) => { fn get_valor_item(&self) -> Option<Decimal> { self.$v } };
    (@map get_valor_desc, $v:ident) => { fn get_valor_desc(&self) -> Option<Decimal> { self.$v } };

    // PIS
    (@map get_valor_bc_pis, $v:ident) => { fn get_valor_bc_pis(&self) -> Option<Decimal> { self.$v } };
    (@map get_aliq_pis, $v:ident) => { fn get_aliq_pis(&self) -> Option<Decimal> { self.$v } };
    (@map get_valor_pis, $v:ident) => { fn get_valor_pis(&self) -> Option<Decimal> { self.$v } };

    // COFINS
    (@map get_valor_bc_cofins, $v:ident) => { fn get_valor_bc_cofins(&self) -> Option<Decimal> { self.$v } };
    (@map get_aliq_cofins, $v:ident) => { fn get_aliq_cofins(&self) -> Option<Decimal> { self.$v } };
    (@map get_valor_cofins, $v:ident) => { fn get_valor_cofins(&self) -> Option<Decimal> { self.$v } };

    // Outros Tributos (ICMS, ISS, IPI)
    (@map get_valor_iss, $v:ident) => { fn get_valor_iss(&self) -> Option<Decimal> { self.$v } };
    (@map get_valor_ipi, $v:ident) => { fn get_valor_ipi(&self) -> Option<Decimal> { self.$v } };
    (@map get_valor_icms, $v:ident) => { fn get_valor_icms(&self) -> Option<Decimal> { self.$v } };

    (@map get_aliq_icms, $v:ident) => { fn get_aliq_icms(&self) -> Option<Decimal> { self.$v } };
    (@map get_valor_bc_icms, $v:ident) => { fn get_valor_bc_icms(&self) -> Option<Decimal> { self.$v } };
    (@map get_valor_icms_st, $v:ident) => { fn get_valor_icms_st(&self) -> Option<Decimal> { self.$v } };
    (@map get_valor_bc_icms_st, $v:ident) => { fn get_valor_bc_icms_st(&self) -> Option<Decimal> { self.$v } };

    // Safety catch
    (@map $other:ident, $v:ident) => { compile_error!(concat!("Chave desconhecida '", stringify!($other), "' em impl_filho!")); };
}

/// Captura o CNPJ do estabelecimento atual (Ex: A010, C010, D010).
/// $rec aqui já é a referência para a struct (ex: &RegistroA010)
#[macro_export]
macro_rules! capture_cnpj {
    ($target:expr, $rec:expr) => {
        $target = $crate::SpedContext::normalizar_cnpj_estabelecimento_opt($rec.cnpj.as_deref())
    };
}

/// Processa registros "Solo" (sem pai hierárquico no Builder). Ex: F100, C880.
#[macro_export]
macro_rules! process_only_child {
    ($docs:expr, $ctx:expr, $cnpj:expr, $filho:expr) => {
        // $filho já é a referência tipada (ex: &RegistroF100)
        $docs.push(DocsBuilder::from_child($ctx, $filho, $cnpj.clone()).build())
    };
}

/// Processa registros Filhos (vinculados a um Pai). Ex: C170 -> C100.
#[macro_export]
macro_rules! process_child_and_parent {
    ($docs:expr, $ctx:expr, $cnpj:expr, $filho:expr, $pai:expr) => {
        // $pai é um Option<&RegistroPai> (ex: self.c100)
        // $filho é uma referência direta à struct (ex: &RegistroC170)
        if let Some(p) = $pai {
            $docs.push(
                DocsBuilder::from_child_and_parent($ctx, $filho, Some(p), $cnpj.clone()).build(),
            );
        }
    };
}

/// Processa registros Filhos com resolução de correlação PIS/COFINS. Ex: C185, D105.
#[macro_export]
macro_rules! process_correlations {
    ($docs:expr, $ctx:expr, $cnpj:expr, $mgr:expr, $filho:expr, $pai:expr) => {
        if let Some(p) = $pai {
            $docs.push(
                DocsBuilder::from_child_and_parent($ctx, $filho, Some(p), $cnpj.clone())
                    .resolve_pis_correlation($mgr, $filho)
                    .build(),
            );
        }
    };
}

/// Armazena dados de PIS no CorrelationManager para futura vinculação com COFINS.
#[macro_export]
macro_rules! store_pis {
    ($mgr:expr, $reg:expr) => {
        // $reg é a referência tipada (ex: &RegistroC181 ou &RegistroM210)
        // Tentamos criar a chave de correlação (CST + Valor)
        if let Some(key) = $crate::CorrelationKey::new($reg.cst_pis, $reg.vl_item) {
            let criteria = $crate::CorrelationCriteria {
                cod_item: $reg.get_cod_item(),
                cfop: $reg.get_cfop(),
                nat_bc_cred: $reg.get_nat_bc_cred(),
                part: $reg.get_part_override(),
                cod_cta: $reg.get_cod_cta(),
                vl_bc: $reg.get_valor_bc_pis(),
            };
            $mgr.store(key, criteria, $reg.aliq_pis, $reg.vl_pis);
        }
    };
}
