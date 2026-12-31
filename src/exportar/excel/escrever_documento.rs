//! Escreve uma linha de detalhe (`DocsFiscais`) diretamente na planilha.

use chrono::{Datelike, NaiveDate};
use rust_decimal::{Decimal, prelude::ToPrimitive};
use rust_xlsxwriter::{ExcelDateTime, Worksheet};

use crate::{
    Chave, Cnpj, ColumnFormat, Cpf, DocsFiscais, EFDError, EFDResult, ExcelExtension, FieldKind,
    IndicadorDeOrigem, MesesDoAno, ModeloDoc, Ncm, OverflowGuard, TipoDeOperacao, TipoDoItem,
};

impl ExcelExtension for DocsFiscais {
    fn escrever_linha_excel(
        &self,
        worksheet: &mut Worksheet,
        row: u32,
        kinds: &[ColumnFormat],
        buf: &mut String,
    ) -> EFDResult<bool> {
        self.escrever_linha_excel_direta(worksheet, row, kinds, buf)?;
        Ok(true)
    }
}

/// Escritor direto para `DocsFiscais` com bloqueio de transbordamento em passagem única.
struct DiretaWriter<'a> {
    worksheet: &'a mut Worksheet,
    row: u32,
    col: u16,
    guard: OverflowGuard,
    kinds: &'a [ColumnFormat],
}

impl<'a> DiretaWriter<'a> {
    fn new(worksheet: &'a mut Worksheet, row: u32, kinds: &'a [ColumnFormat]) -> Self {
        Self {
            worksheet,
            row,
            col: 0,
            guard: OverflowGuard::new(),
            kinds,
        }
    }

    #[inline]
    fn esquerda_texto(&self) -> bool {
        self.col > 0 && self.kinds.get(usize::from(self.col - 1)) == Some(&ColumnFormat::Text)
    }

    fn write_str(&mut self, s: &str) -> EFDResult<()> {
        let kind = FieldKind::from_str_value(s);
        if self.guard.bloquear(self.esquerda_texto(), kind) {
            self.worksheet.write_string(self.row, self.col, " ")?;
        } else if !s.is_empty() {
            self.worksheet.write_string(self.row, self.col, s)?;
        }
        self.col += 1;
        Ok(())
    }

    fn write_str_opt(&mut self, s_opt: Option<&str>) -> EFDResult<()> {
        match s_opt {
            Some(s) => self.write_str(s),
            None => self.write_str(""),
        }
    }

    fn write_formatado(
        &mut self,
        valor: &str,
        buf: &mut String,
        formatar: fn(&str, &mut String),
    ) -> EFDResult<()> {
        formatar(valor, buf);
        self.write_str(buf.as_str())
    }

    fn write_formatado_opt(
        &mut self,
        valor: Option<&str>,
        buf: &mut String,
        formatar: fn(&str, &mut String),
    ) -> EFDResult<()> {
        match valor {
            Some(v) => self.write_formatado(v, buf, formatar),
            None => self.write_str(""),
        }
    }

    fn write_fmt_opt<T, F>(&mut self, opt: Option<T>, buf: &mut String, fill: F) -> EFDResult<()>
    where
        F: FnOnce(T, &mut String),
    {
        match opt {
            Some(v) => {
                buf.clear();
                fill(v, buf);
                self.write_str(buf.as_str())
            }
            None => self.write_str(""),
        }
    }

    fn write_number_opt(&mut self, val_opt: Option<f64>) -> EFDResult<()> {
        let kind = if val_opt.is_some() {
            FieldKind::Other
        } else {
            FieldKind::Empty
        };
        if self.guard.bloquear(self.esquerda_texto(), kind) {
            self.worksheet.write_string(self.row, self.col, " ")?;
        } else if let Some(v) = val_opt {
            self.worksheet.write_number(self.row, self.col, v)?;
        }
        self.col += 1;
        Ok(())
    }

    fn write_decimal_opt(&mut self, val_opt: Option<Decimal>) -> EFDResult<()> {
        let float_opt = match val_opt {
            Some(d) => Some(d.to_f64().ok_or_else(|| {
                EFDError::Other("Decimal fora do intervalo numérico do Excel".into())
            })?),
            None => None,
        };
        self.write_number_opt(float_opt)
    }

    fn write_date_opt(&mut self, data_opt: Option<NaiveDate>) -> EFDResult<()> {
        let kind = if data_opt.is_some() {
            FieldKind::Other
        } else {
            FieldKind::Empty
        };
        if self.guard.bloquear(self.esquerda_texto(), kind) {
            self.worksheet.write_string(self.row, self.col, " ")?;
        } else if let Some(d) = data_opt {
            let ano = u16::try_from(d.year()).map_err(|_| {
                EFDError::Other(format!("Ano fora do intervalo do Excel: {}", d.year()))
            })?;
            let dt = ExcelDateTime::from_ymd(ano, d.month() as u8, d.day() as u8)?;
            self.worksheet.write_datetime(self.row, self.col, &dt)?;
        }
        self.col += 1;
        Ok(())
    }
}

impl DocsFiscais {
    /// Escreve os 42 campos diretamente na planilha por índice de coluna (sem Serde HashMap).
    pub fn escrever_linha_excel_direta(
        &self,
        worksheet: &mut Worksheet,
        row: u32,
        kinds: &[ColumnFormat],
        buf: &mut String,
    ) -> EFDResult<()> {
        let mut w = DiretaWriter::new(worksheet, row, kinds);

        w.write_number_opt(Some(self.linhas as f64))?;
        w.write_str(&self.arquivo_efd)?;
        w.write_number_opt(self.num_linha_efd.map(|v| v as f64))?;
        w.write_formatado(&self.estabelecimento_cnpj, buf, Cnpj::format)?;
        w.write_str_opt(self.estabelecimento_nome.as_deref())?;
        w.write_date_opt(self.periodo_de_apuracao)?;
        w.write_number_opt(self.ano.map(f64::from))?;
        w.write_number_opt(self.trimestre.map(f64::from))?;
        w.write_str_opt(self.mes.map(MesesDoAno::as_str))?;
        w.write_str_opt(self.tipo_de_operacao.as_ref().map(TipoDeOperacao::as_str))?;
        w.write_str_opt(self.indicador_de_origem.map(IndicadorDeOrigem::as_str))?;
        w.write_number_opt(self.cod_credito.map(|c| f64::from(c.to_u16())))?;
        w.write_fmt_opt(self.tipo_de_credito, buf, |t, b| {
            let _ = t.write_descricao_com_codigo(b);
        })?;
        w.write_str(&self.registro)?;
        w.write_fmt_opt(
            self.cst.filter(|c| (1..100).contains(&c.code())),
            buf,
            |cst, b| {
                let _ = cst.write_descricao_com_codigo(b);
            },
        )?;
        w.write_number_opt(self.cfop.map(f64::from))?;
        w.write_fmt_opt(self.natureza_bc, buf, |nat, b| {
            let _ = nat.write_descricao_com_codigo(b);
        })?;
        w.write_formatado_opt(self.participante_cnpj.as_deref(), buf, Cnpj::format)?;
        w.write_formatado_opt(self.participante_cpf.as_deref(), buf, Cpf::format)?;
        w.write_str_opt(self.participante_nome.as_deref())?;
        w.write_number_opt(self.num_doc.map(|v| v as f64))?;
        w.write_formatado_opt(self.chave_doc.as_deref(), buf, Chave::format)?;
        w.write_formatado_opt(self.modelo_doc_fiscal.as_deref(), buf, ModeloDoc::format)?;
        w.write_number_opt(self.num_item.map(f64::from))?;
        w.write_str_opt(self.tipo_item.map(TipoDoItem::as_str))?;
        w.write_str_opt(self.descr_item.as_deref())?;
        w.write_formatado_opt(self.cod_ncm.as_deref(), buf, Ncm::format)?;
        w.write_str_opt(self.nat_operacao.as_deref())?;
        w.write_str_opt(self.complementar.as_deref())?;
        w.write_str_opt(self.nome_da_conta.as_deref())?;
        w.write_date_opt(self.data_emissao)?;
        w.write_date_opt(self.data_entrada)?;
        w.write_decimal_opt(self.valor_item)?;
        w.write_decimal_opt(self.valor_bc)?;
        w.write_decimal_opt(self.aliq_pis)?;
        w.write_decimal_opt(self.aliq_cofins)?;
        w.write_decimal_opt(self.valor_pis)?;
        w.write_decimal_opt(self.valor_cofins)?;
        w.write_decimal_opt(self.valor_iss)?;
        w.write_decimal_opt(self.valor_bc_icms)?;
        w.write_decimal_opt(self.aliq_icms)?;
        w.write_decimal_opt(self.valor_icms)?;
        Ok(())
    }
}
