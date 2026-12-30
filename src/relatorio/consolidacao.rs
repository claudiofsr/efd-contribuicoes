//! Consolidação por arquivo e global, e o texto do relatório.

use std::{io::Write, path::PathBuf};

use chrono::{Datelike, NaiveDate};

use crate::{
    AppConfig, EFDResult,
    structures::{
        analise_dos_creditos::{AcumuladoNatureza, AnaliseDosCreditos, finalizar_natureza},
        consolidacao_cst::{AcumuladoCST, ConsolidacaoCST, finalizar_cst, mesclar_cst},
    },
};

pub(crate) fn print_arquivos_selecionados(
    arquivos: &[PathBuf],
    write: &mut dyn Write,
) -> EFDResult<()> {
    let number_of_files = arquivos.len();

    writeln!(write)?;

    if number_of_files == 1 {
        writeln!(write, "Analisar o arquivo SPED EFD:\n")?;
    } else {
        writeln!(write, "Analisar os {number_of_files} arquivos SPED EFD:\n")?;
    }

    for arquivo in arquivos {
        writeln!(write, "   {}", arquivo.display())?;
    }

    writeln!(write)?;

    Ok(())
}

/// Resultado da consolidação: tabelas de texto e linhas de CST e Natureza.
pub(crate) struct Consolidacao {
    pub tabela_rb: Option<String>,
    pub tabela_cst: Option<String>,
    pub tabela_nat: Option<String>,
    pub cst: Vec<ConsolidacaoCST>,
    pub nat: Vec<AnaliseDosCreditos>,
}

/// Finaliza as consolidações por CST e por Natureza da BC a partir dos acumuladores.
/// Fonte única dos dois modos (padrão e `--stream`).
pub(crate) fn finalizar_consolidacao(
    config: &AppConfig,
    cst: AcumuladoCST,
    nat: AcumuladoNatureza,
) -> EFDResult<Consolidacao> {
    let (cst_result, nat_result) =
        rayon::join(|| finalizar_cst(cst), || finalizar_natureza(config, nat));
    let (tabela_cst, consolidacao_cst) = cst_result?;
    let (tabela_nat, tabela_rb, consolidacao_nat) = nat_result?;
    Ok(Consolidacao {
        tabela_rb,
        tabela_cst,
        tabela_nat,
        cst: consolidacao_cst,
        nat: consolidacao_nat,
    })
}

/// Dados de um arquivo para o relatório.
pub(crate) struct ArquivoRelatado<'a> {
    pub nome: &'a str,
    pub ano: i32,
    pub mes: u32,
    pub mensagens: &'a str,
}

/// Relatório em texto, montado arquivo a arquivo na ordem global
/// (cnpj_base, ano, mês, ordem de entrada): a mesma nos dois modos.
#[derive(Default)]
pub(crate) struct Relatorio {
    arquivos: usize,
    cst: AcumuladoCST,
    nat: AcumuladoNatureza,
    periodos: Vec<NaiveDate>,
}

impl Relatorio {
    /// Imprime as consolidações do arquivo e as funde nas globais.
    /// No rateio, o último valor atribuído vence.
    pub fn incluir(
        &mut self,
        config: &AppConfig,
        write: &mut dyn Write,
        arquivo: ArquivoRelatado<'_>,
        cst: AcumuladoCST,
        nat: AcumuladoNatureza,
    ) -> EFDResult<()> {
        let consolidacao = finalizar_consolidacao(config, cst.clone(), nat.clone())?;
        self.arquivos += 1;

        let ArquivoRelatado {
            nome,
            ano,
            mes,
            mensagens,
        } = arquivo;
        writeln!(write, "EFD {:02}: {nome}", self.arquivos)?;
        writeln!(write, "Período de Apuração: {mes:02}/{ano}\n")?;
        write.write_all(mensagens.as_bytes())?;
        escrever_tabelas(write, &consolidacao)?;

        mesclar_cst(&mut self.cst, cst);
        self.nat.mesclar(nat);
        self.periodos.extend(NaiveDate::from_ymd_opt(ano, mes, 1));
        Ok(())
    }

    /// Com mais de um arquivo, imprime o período total e as tabelas globais.
    pub fn concluir(self, config: &AppConfig, write: &mut dyn Write) -> EFDResult<Consolidacao> {
        imprimir_resumo_periodo(&self.periodos, write)?;
        let consolidacao = finalizar_consolidacao(config, self.cst, self.nat)?;
        if self.arquivos > 1 {
            escrever_tabelas(write, &consolidacao)?;
        }
        Ok(consolidacao)
    }
}

/// Imprime o resumo do período de apuração total.
/// Otimização: Usa min/max (O(N)) em vez de sort (O(N log N)).
fn imprimir_resumo_periodo(dates: &[NaiveDate], write: &mut dyn Write) -> EFDResult<()> {
    // Só imprime se houver mais de um arquivo/data, conforme lógica original
    if dates.len() <= 1 {
        return Ok(());
    }

    // Encontra min e max em uma única periodossagem (ou duas O(N), muito mais rápido que sort)
    let min_date = dates.iter().min();
    let max_date = dates.iter().max();

    if let (Some(first), Some(last)) = (min_date, max_date) {
        writeln!(
            write,
            "Período de Apuração Total ({} arquivos): {:02}/{} a {:02}/{}\n",
            dates.len(),
            first.month(),
            first.year(),
            last.month(),
            last.year()
        )?;
    }

    Ok(())
}

/// Imprime as tabelas de consolidação (Receita Bruta, CST e Natureza).
fn escrever_tabelas(write: &mut dyn Write, consolidacao: &Consolidacao) -> EFDResult<()> {
    if let Some(tabela) = &consolidacao.tabela_rb {
        let title =
            "Receita Bruta Apurada e Segregada Conforme CST para Fins de Rateio dos Créditos";
        writeln!(write, "{title}")?;
        writeln!(write, "{tabela}\n")?;
    }
    if let Some(tabela) = &consolidacao.tabela_cst {
        let title = "REGISTROS FISCAIS - CONSOLIDAÇÃO DAS OPERAÇÕES POR CST:";
        writeln!(write, "{title}")?;
        writeln!(write, "{tabela}\n")?;
    }
    if let Some(tabela) = &consolidacao.tabela_nat {
        let title = "Natureza da Base de Cálculo dos Créditos - CONSOLIDAÇÃO DAS OPERAÇÕES por Tipo de Crédito, CST e Alíquotas das Contribuições:";
        writeln!(write, "{title}")?;
        writeln!(write, "{tabela}\n")?;
    }
    Ok(())
}

/// Anuncia os arquivos que serão gravados.
pub(crate) fn anunciar_saidas(config: &AppConfig, write: &mut dyn Write) -> EFDResult<()> {
    if !config.no_excel {
        let path = config.path_xlsx();
        writeln!(write, "Write Excel xlsx file: {:?}\n", path.display())?;
    }
    if config.print_csv {
        let path = config.path_csv();
        writeln!(write, "Write csv file: {:?}\n", path.display())?;
    }
    Ok(())
}
