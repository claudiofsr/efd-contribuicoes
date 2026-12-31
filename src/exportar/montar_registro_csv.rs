//! Monta os campos CSV de uma linha de detalhe (`DocsFiscais`).

use std::fmt::Write;

use csv::StringRecord;
use rust_decimal::Decimal;

use crate::{Chave, Cnpj, Cpf, DocsFiscais, ModeloDoc, Ncm};

/// Formata `Decimal` preservando zero (`0.0`) e toda a precisão decimal no CSV.
fn formatar_decimal_csv(decimal: Decimal, buf: &mut String) {
    buf.clear();
    let _ = write!(buf, "{}", decimal.normalize());
    if !buf.contains('.') {
        buf.push_str(".0");
    }
}

/// Preenche um campo CSV com o valor formatado, reutilizando `buf`.
#[inline]
fn push_formatado(
    record: &mut StringRecord,
    buf: &mut String,
    valor: &str,
    formatar: fn(&str, &mut String),
) {
    formatar(valor, buf);
    record.push_field(buf.as_str());
}

#[inline]
fn push_formatado_opt(
    record: &mut StringRecord,
    buf: &mut String,
    valor: Option<&str>,
    formatar: fn(&str, &mut String),
) {
    match valor {
        Some(v) => push_formatado(record, buf, v, formatar),
        None => record.push_field(""),
    }
}

impl DocsFiscais {
    /// Preenche `record` com os 42 campos CSV de `DocsFiscais` reutilizando `buf`,
    /// eliminando reflection (`Iterable`) e centenas de milhões de alocações no heap.
    pub fn preencher_registro_csv(&self, record: &mut StringRecord, buf: &mut String) {
        record.clear();

        #[inline]
        fn push_display<T: std::fmt::Display>(
            record: &mut StringRecord,
            buf: &mut String,
            opt: Option<T>,
        ) {
            match opt {
                Some(v) => {
                    buf.clear();
                    let _ = write!(buf, "{v}");
                    record.push_field(buf.as_str());
                }
                None => record.push_field(""),
            }
        }

        #[inline]
        fn push_decimal(record: &mut StringRecord, buf: &mut String, opt: Option<Decimal>) {
            match opt {
                Some(decimal) => {
                    formatar_decimal_csv(decimal, buf);
                    record.push_field(buf.as_str());
                }
                None => record.push_field(""),
            }
        }

        push_display(record, buf, Some(self.linhas));
        record.push_field(&self.arquivo_efd);
        push_display(record, buf, self.num_linha_efd);
        push_formatado(record, buf, &self.estabelecimento_cnpj, Cnpj::format);
        record.push_field(self.estabelecimento_nome.as_deref().unwrap_or_default());
        push_display(record, buf, self.periodo_de_apuracao);
        push_display(record, buf, self.ano);
        push_display(record, buf, self.trimestre);
        push_display(record, buf, self.mes.map(|m| m as u8));
        push_display(record, buf, self.tipo_de_operacao.map(|t| t as u8));
        push_display(record, buf, self.indicador_de_origem.map(|i| i as u8));
        push_display(record, buf, self.cod_credito.map(|c| c.to_u16()));
        push_display(record, buf, self.tipo_de_credito.map(|t| t as u8));
        record.push_field(&self.registro);
        push_display(record, buf, self.cst.map(|c| c as u16));
        push_display(record, buf, self.cfop);
        push_display(record, buf, self.natureza_bc.map(|n| n as u16));
        push_formatado_opt(record, buf, self.participante_cnpj.as_deref(), Cnpj::format);
        push_formatado_opt(record, buf, self.participante_cpf.as_deref(), Cpf::format);
        record.push_field(self.participante_nome.as_deref().unwrap_or_default());
        push_display(record, buf, self.num_doc);
        push_formatado_opt(record, buf, self.chave_doc.as_deref(), Chave::format);
        push_formatado_opt(
            record,
            buf,
            self.modelo_doc_fiscal.as_deref(),
            ModeloDoc::format,
        );
        push_display(record, buf, self.num_item);
        match self.tipo_item {
            Some(tipo) => {
                buf.clear();
                let _ = write!(buf, "{:02} - {}", tipo as u8, tipo);
                record.push_field(buf.as_str());
            }
            None => record.push_field(""),
        }
        record.push_field(self.descr_item.as_deref().unwrap_or_default());
        push_formatado_opt(record, buf, self.cod_ncm.as_deref(), Ncm::format);
        record.push_field(self.nat_operacao.as_deref().unwrap_or_default());
        record.push_field(self.complementar.as_deref().unwrap_or_default());
        record.push_field(self.nome_da_conta.as_deref().unwrap_or_default());
        push_display(record, buf, self.data_emissao);
        push_display(record, buf, self.data_entrada);
        push_decimal(record, buf, self.valor_item);
        push_decimal(record, buf, self.valor_bc);
        push_decimal(record, buf, self.aliq_pis);
        push_decimal(record, buf, self.aliq_cofins);
        push_decimal(record, buf, self.valor_pis);
        push_decimal(record, buf, self.valor_cofins);
        push_decimal(record, buf, self.valor_iss);
        push_decimal(record, buf, self.valor_bc_icms);
        push_decimal(record, buf, self.aliq_icms);
        push_decimal(record, buf, self.valor_icms);
    }

    pub fn get_values(&self) -> Vec<String> {
        let mut record = StringRecord::new();
        let mut buf = String::with_capacity(64);
        self.preencher_registro_csv(&mut record, &mut buf);
        record.iter().map(str::to_string).collect()
    }
}

#[cfg(test)]
#[path = "../testes/exportar/montar_registro_csv_seguro_testes.rs"]
mod montar_registro_csv_seguro_testes;

#[cfg(test)]
#[path = "../testes/exportar/montar_registro_csv_literal_testes.rs"]
mod montar_registro_csv_literal_testes;
