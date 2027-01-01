//! Descrição da natureza e sua obtenção a partir do CFOP.

use super::*;

#[test]
fn write_descricao_com_codigo_da_natureza() {
    for nat in [
        NaturezaBaseCalculo::AquisicaoBensRevenda,
        NaturezaBaseCalculo::EstoqueAberturaBens,
        NaturezaBaseCalculo::AjusteAcrescimoPis,
        NaturezaBaseCalculo::SaldoDisponivelCofins,
    ] {
        let mut buf = String::new();
        nat.write_descricao_com_codigo(&mut buf).unwrap();
        assert_eq!(buf, nat.descricao_com_codigo());
        if nat.code() <= 18 {
            assert!(buf.starts_with(&format!("{:02} - ", nat.code())));
        } else {
            assert_eq!(buf, nat.to_string());
        }
    }
}

#[test]
fn obter_natureza_da_bc_respeita_faixa_de_credito() {
    assert_eq!(
        obter_natureza_da_bc(
            Some(1102),
            Some(CodigoSituacaoTributaria::CredVincExclRecTribMI)
        ),
        Some(NaturezaBaseCalculo::AquisicaoBensRevenda)
    );
    assert_eq!(
        obter_natureza_da_bc(Some(1102), Some(CodigoSituacaoTributaria::AqSemCred)),
        None
    );
    assert_eq!(
        obter_natureza_da_bc(
            Some(5102),
            Some(CodigoSituacaoTributaria::OperTribAliqBasica)
        ),
        None
    );
}

#[test]
fn option_da_natureza_retorna_some_ou_none() {
    assert_eq!(None::<NaturezaBaseCalculo>.descricao(), None);
    assert!(
        Some(NaturezaBaseCalculo::AquisicaoBensRevenda)
            .descricao()
            .is_some()
    );
}
