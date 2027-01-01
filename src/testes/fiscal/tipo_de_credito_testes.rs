//! Descrição dos tipos de crédito.

use super::*;

#[test]
fn write_descricao_com_codigo_do_tipo_de_credito() {
    for cred in [
        TipoDeCredito::AliquotaBasica,
        TipoDeCredito::Importacao,
        TipoDeCredito::Outros,
    ] {
        let mut buf = String::new();
        cred.write_descricao_com_codigo(&mut buf).unwrap();
        assert_eq!(buf, cred.descricao_com_codigo());
    }
}
