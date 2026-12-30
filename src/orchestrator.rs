//! Orquestrador compartilhado entre o modo padrão (`analyze_all`) e o modo
//! streaming (`spill`): consolidação global (CST + Natureza), períodos
//! apurados e emissão do relatório por arquivo.
//!
//! Elimina a duplicação do *reduce* entre os dois modos (classe de bug em
//! que um laço evoluía e o outro não). O *map* permanece específico de
//! cada modo (documentos em RAM vs checkpoints `.agg`).

use std::io::Write;

use chrono::NaiveDate;

use crate::{
    AppConfig, EFDResult,
    analyze_all::{Consolidacao, escrever_cabecalho, escrever_tabelas, finalizar_consolidacao},
    structures::{
        analise_dos_creditos::AcumuladoNatureza,
        consolidacao_cst::{AcumuladoCST, mesclar_cst},
    },
};

/// Consolidação global construída na ordem global dos arquivos
/// (cnpj_base, ano, mês, ordem de entrada) — a mesma ordem dos dois modos.
#[derive(Default)]
pub(crate) struct ConsolidacaoGlobal {
    cst: AcumuladoCST,
    nat: AcumuladoNatureza,
    periodos: Vec<NaiveDate>,
}

impl ConsolidacaoGlobal {
    pub fn new() -> Self {
        Self::default()
    }

    /// Períodos de apuração dos arquivos já incluídos, na ordem global.
    pub fn periodos(&self) -> &[NaiveDate] {
        &self.periodos
    }

    /// Incorpora os acumuladores de um arquivo já na ordem global.
    ///
    /// `periodo` é `None` quando o arquivo não tem período válido (caso
    /// possível apenas no modo streaming).
    pub fn incluir(
        &mut self,
        cst: AcumuladoCST,
        nat: AcumuladoNatureza,
        periodo: Option<NaiveDate>,
    ) {
        mesclar_cst(&mut self.cst, cst);
        self.nat.mesclar(nat);
        if let Some(data) = periodo {
            self.periodos.push(data);
        }
    }

    /// Finaliza a consolidação global (clones internos: os acumuladores
    /// são pequenos em relação aos documentos).
    pub fn finalizar(&self, config: &AppConfig) -> EFDResult<Consolidacao> {
        finalizar_consolidacao(config, self.cst.clone(), self.nat.clone())
    }
}

/// Imprime o relatório de um arquivo: cabeçalho, mensagens e as três tabelas
/// de consolidação. Fonte única do texto por arquivo nos dois modos.
pub(crate) fn escrever_relatorio_arquivo(
    write: &mut dyn Write,
    numero: usize,
    arquivo: &str,
    mes: u32,
    ano: i32,
    mensagens: &str,
    consolidacao: &Consolidacao,
) -> EFDResult<()> {
    escrever_cabecalho(write, numero, arquivo, mes, ano, mensagens)?;
    escrever_tabelas(write, consolidacao)
}
