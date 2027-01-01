//! Descrição dos CSTs.

use super::*;

#[test]
fn write_descricao_com_codigo_do_cst() {
    for cst in [
        CodigoSituacaoTributaria::OperTribAliqBasica,
        CodigoSituacaoTributaria::CredVincExclRecTribMI,
        CodigoSituacaoTributaria::OutrasOper,
    ] {
        let mut buf = String::new();
        cst.write_descricao_com_codigo(&mut buf).unwrap();
        assert_eq!(buf, cst.descricao_com_codigo());
        assert!(buf.starts_with(&format!("{:02} - ", cst.code())));
    }
}

#[test]
fn option_do_cst_retorna_some_ou_none() {
    assert_eq!(None::<CodigoSituacaoTributaria>.descricao(), None);
    assert!(
        Some(CodigoSituacaoTributaria::OperTribAliqBasica)
            .descricao()
            .is_some()
    );
}
