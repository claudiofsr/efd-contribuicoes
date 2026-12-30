use chrono::{Datelike, NaiveDate};
use indicatif::MultiProgress;
use rayon::prelude::*;
use std::{
    fs::{self, File},
    io::{BufWriter, Write},
    path::{Path, PathBuf},
    sync::Arc,
};

use crate::{
    AppConfig, BUFFER_CAPACITY, DELIMITER_CHAR, DocsFiscais, EFDError, EFDResult, ExcelExtension,
    Informacoes, ResultExt, TipoDeOperacao, analyze_one_file,
    structures::{
        analise_dos_creditos::{
            AcumuladoNatureza, AnaliseDosCreditos, acumular_natureza, finalizar_natureza,
        },
        consolidacao_cst::{
            AcumuladoCST, ConsolidacaoCST, acumular_cst, finalizar_cst, mesclar_cst,
        },
    },
    sysmem::{
        PlanejamentoParalelo, criar_pool_rayon, planejar_paralelismo,
        processar_arquivos_em_paralelo,
    },
    write_xlsx,
};

// ============================================================================
// Executar programa
// ============================================================================

pub fn executar_programa(config: &AppConfig, write: &mut dyn Write) -> EFDResult<Vec<DocsFiscais>> {
    if let Some(dir) = &config.tmp_dir {
        preparar_dir_temporario(dir)?;
    }

    // Modo streaming possui planejamento próprio, limitado por RAM e --jobs.
    if config.stream {
        crate::spill::executar_streaming(config, write)?;
        return Ok(Vec::new());
    }

    fs::create_dir_all(&config.output_dir).map_loc(|e| {
        EFDError::DirectoryCreationFailed(config.output_dir.display().to_string(), e)
    })?;

    let planejamento = planejar_paralelismo(config, &config.all_files);
    let pool = criar_pool_rayon(planejamento.threads_pool, "não-streaming")?;
    log::debug!(
        "Paralelismo não-streaming: {} arquivo(s) simultâneo(s), {} workers Rayon.",
        planejamento.arquivos_simultaneos,
        pool.current_num_threads()
    );

    let (mut filtered_lines, consolidacao_cst, consolidacao_nat) =
        analyze_all_files(config, write, &pool, planejamento)?;

    pool.install(|| numerar_linhas(&mut filtered_lines, 0));

    let path_csv = config.path_csv();
    let path_xlsx = config.path_xlsx();
    if !config.no_excel {
        writeln!(write, "Write Excel xlsx file: {:?}\n", path_xlsx.display())?;
    }
    if config.print_csv {
        writeln!(write, "Write csv file: {:?}\n", path_csv.display())?;
    }

    // Em LowMemory/ConstantMemory, write_xlsx usa apenas 1 thread na maior parte do tempo;
    // executar write_csv (limitado a ~80 MiB de buffer) nos workers ociosos oculta o tempo do CSV.
    let paralelo_xlsx_csv = !config.no_excel
        && config.print_csv
        && config.memory_mode != crate::ExcelMemoryMode::InMemory
        && pool.current_num_threads() >= 2;

    let (res_xlsx, res_csv) = if paralelo_xlsx_csv {
        std::thread::scope(|scope| {
            let handle_csv = scope.spawn(|| {
                let inicio = std::time::Instant::now();
                let res = pool.install(|| write_csv(&path_csv, &filtered_lines));
                log::debug!("Geração CSV: {:?}.", inicio.elapsed());
                res
            });

            let inicio_xlsx = std::time::Instant::now();
            let res_xlsx = pool.install(|| {
                write_xlsx(
                    &path_xlsx,
                    &filtered_lines,
                    &consolidacao_cst,
                    &consolidacao_nat,
                    config.memory_mode,
                    config.dir_temporario(),
                )
            });
            log::debug!("Geração XLSX: {:?}.", inicio_xlsx.elapsed());

            let res_csv = handle_csv.join().unwrap_or({
                Err(EFDError::ThreadFalhou {
                    contexto: "escrita do CSV",
                })
            });
            (res_xlsx, res_csv)
        })
    } else {
        let inicio_xlsx = std::time::Instant::now();
        let res_xlsx = if config.no_excel {
            Ok(())
        } else {
            pool.install(|| {
                write_xlsx(
                    &path_xlsx,
                    &filtered_lines,
                    &consolidacao_cst,
                    &consolidacao_nat,
                    config.memory_mode,
                    config.dir_temporario(),
                )
            })
        };
        if !config.no_excel {
            log::debug!("Geração XLSX: {:?}.", inicio_xlsx.elapsed());
        }

        drop(consolidacao_cst);
        drop(consolidacao_nat);

        let inicio_csv = std::time::Instant::now();
        let res_csv = if config.print_csv {
            pool.install(|| write_csv(&path_csv, &filtered_lines))
        } else {
            Ok(())
        };
        if config.print_csv {
            log::debug!("Geração CSV: {:?}.", inicio_csv.elapsed());
        }
        (res_xlsx, res_csv)
    };

    if let Err(erro_xlsx) = res_xlsx {
        if let Err(erro_csv) = res_csv {
            // XLSX e CSV podem ter rodado em paralelo; ambas as causas
            // importam para o diagnóstico e não devem ser perdidas.
            log::error!("Falha adicional na geração do CSV: {erro_csv}");
        }
        return Err(erro_xlsx);
    }
    res_csv?;
    Ok(filtered_lines)
}

/// Falha antes da análise se não for possível gravar em `--tmp-dir`.
fn preparar_dir_temporario(dir: &Path) -> EFDResult<()> {
    fs::create_dir_all(dir)
        .and_then(|()| tempfile::tempfile_in(dir))
        .map_loc(|e| EFDError::InOut {
            source: e,
            path: dir.to_path_buf(),
        })?;
    Ok(())
}

// ============================================================================
// Helpers & Predicados
// ============================================================================

/// Decide se um registro deve ser mantido com base nos argumentos de CLI.
/// Combina a lógica de exclusão de saídas e operações de crédito.
#[inline]
pub(crate) fn should_keep_record(doc: &DocsFiscais, config: &AppConfig) -> bool {
    // Se NÃO for operação de entrada/saída, aprovamos direto (Early Return com TRUE), mantemos DocsFiscais.
    if !doc.operacoes_de_entrada_ou_saida() {
        return true; // Note o "true" (MANTER)
    }

    // Regra 1: Se a flag estiver ativa E for operação de saída, removemos.
    if config.excluir_saidas && doc.tipo_de_operacao == Some(TipoDeOperacao::Saida) {
        return false;
    }

    // Regra 2: Se a flag estiver ativa E a natureza for None, removemos.
    if config.operacoes_de_creditos && doc.natureza_bc.is_none() {
        return false;
    }

    // Se sobreviveu aos filtros, mantém.
    true
}

/// Imprime o resumo do período de apuração total.
/// Otimização: Usa min/max (O(N)) em vez de sort (O(N log N)).
pub(crate) fn imprimir_resumo_periodo(dates: &[NaiveDate], write: &mut dyn Write) -> EFDResult<()> {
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

// ============================================================================
// Analyze all Sped EFD files
// ============================================================================

/// Chave de ordem global dos arquivos analisados: (cnpj_base, ano, mês,
/// ordem de entrada). O derive(Ord) compara lexicograficamente na ordem
/// dos campos, com early exit por campo — mesmo custo do comparador
/// manual, porém tipado e sem estourar o limite de argumentos do clippy.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct OrdemGlobal<'a> {
    pub cnpj: &'a str,
    pub ano: i32,
    pub mes: u32,
    pub ordem: usize,
}

/// Fonte única da ordem global entre os modos padrão (`analyze_all`) e
/// `--stream` (`spill`), eliminando a duplicação de critério que já
/// divergiu entre os relatórios dos dois modos.
pub(crate) trait ChaveOrdemGlobal {
    fn chave_ordem_global(&self) -> OrdemGlobal<'_>;

    /// Comparação entre dois elementos pela chave de ordem. Materializa
    /// as chaves como temporários de pilha dentro da comparação — zero
    /// alocação e o mesmo custo do derive(Ord). Existir como método da
    /// trait evita que cada call-site repita o critério.
    fn cmp_chave(&self, outra: &Self) -> std::cmp::Ordering {
        self.chave_ordem_global().cmp(&outra.chave_ordem_global())
    }
}

struct ArquivoAnalisado {
    ordem_original: usize,
    /// Nome do arquivo, preservado mesmo que os filtros removam todas as linhas.
    arquivo_efd: Arc<str>,
    info: Informacoes,
    cst: AcumuladoCST,
    nat: AcumuladoNatureza,
}

impl ChaveOrdemGlobal for ArquivoAnalisado {
    fn chave_ordem_global(&self) -> OrdemGlobal<'_> {
        OrdemGlobal {
            cnpj: &self.info.cnpj_base,
            ano: self.info.periodo_de_apuracao.year(),
            mes: self.info.periodo_de_apuracao.month(),
            ordem: self.ordem_original,
        }
    }
}

fn analyze_all_files(
    config: &AppConfig,
    write: &mut dyn Write,
    pool: &rayon::ThreadPool,
    planejamento: PlanejamentoParalelo,
) -> EFDResult<(
    Vec<DocsFiscais>,
    Vec<ConsolidacaoCST>,
    Vec<AnaliseDosCreditos>,
)> {
    let arquivos_efd: &[PathBuf] = &config.all_files;
    print_arquivos_selecionados(arquivos_efd, write)?;

    let total_files_count: usize = arquivos_efd.len();
    let multiprogressbar: MultiProgress = MultiProgress::new();

    // Parsing, análise e acumulação por arquivo: uma única varredura de `all_docs`.
    let inicio_analise = std::time::Instant::now();
    let mut analisados: Vec<ArquivoAnalisado> =
        processar_arquivos_em_paralelo(arquivos_efd, pool, planejamento, |index, arquivo| {
            let mut info = analyze_one_file(&multiprogressbar, arquivo, index, total_files_count)
                .map_loc(|error| EFDError::AnalyzeFileError {
                source: Box::new(error),
                arquivo: arquivo.to_path_buf(),
            })?;
            let Some(arquivo_efd) = info.all_docs.first().map(|doc| doc.arquivo_efd.clone()) else {
                return Ok(None);
            };
            let (cst, nat) = rayon::join(
                || acumular_cst(&info.all_docs),
                || acumular_natureza(&info.all_docs),
            );
            // Os acumuladores veem todas as linhas; o que os filtros removem é
            // liberado já ao fim da análise de cada arquivo.
            info.all_docs.retain(|doc| should_keep_record(doc, config));
            info.all_docs.shrink_to_fit();
            Ok(Some(ArquivoAnalisado {
                ordem_original: index,
                arquivo_efd,
                info,
                cst,
                nat,
            }))
        })?
        .resultados
        .into_iter()
        .flatten()
        .collect();
    log::debug!(
        "Análise de {} arquivos: {:?}.",
        total_files_count,
        inicio_analise.elapsed()
    );

    if analisados.is_empty() {
        return Ok((Vec::new(), Vec::new(), Vec::new()));
    }

    // Mesma ordem global do modo `--stream`: (cnpj_base, ano, mes, ordem_original).
    pool.install(|| {
        analisados.par_sort_unstable_by(|a, b| a.cmp_chave(b));
    });

    // Arquivo único: finaliza uma só vez, sem clonar acumuladores.
    if analisados.len() == 1 {
        let item = analisados.pop().expect("len == 1");
        escrever_cabecalho(
            write,
            1,
            &item.arquivo_efd,
            item.info.periodo_de_apuracao.month(),
            item.info.periodo_de_apuracao.year(),
            &item.info.messages,
        )?;
        let consolidacao = pool.install(|| finalizar_consolidacao(config, item.cst, item.nat))?;
        escrever_tabelas(write, &consolidacao)?;
        let all_data = item.info.all_docs;
        return Ok((all_data, consolidacao.cst, consolidacao.nat));
    }

    let mut cst_global = AcumuladoCST::new();
    let mut nat_global = AcumuladoNatureza::default();
    let mut pa_total = Vec::with_capacity(analisados.len());
    let mut all_data: Vec<DocsFiscais> = Vec::new();

    for (index, mut item) in analisados.into_iter().enumerate() {
        escrever_cabecalho(
            write,
            index + 1,
            &item.arquivo_efd,
            item.info.periodo_de_apuracao.month(),
            item.info.periodo_de_apuracao.year(),
            &item.info.messages,
        )?;

        // Consolidação individual por arquivo (clones pequenos dos acumuladores).
        let consolidacao =
            pool.install(|| finalizar_consolidacao(config, item.cst.clone(), item.nat.clone()))?;
        escrever_tabelas(write, &consolidacao)?;

        // Fusão na ordem global: no rateio, o último valor atribuído vence.
        mesclar_cst(&mut cst_global, item.cst);
        nat_global.mesclar(item.nat);
        pa_total.push(item.info.periodo_de_apuracao);
        all_data.append(&mut item.info.all_docs);
    }

    imprimir_resumo_periodo(&pa_total, write)?;

    let consolidacao = pool.install(|| finalizar_consolidacao(config, cst_global, nat_global))?;
    escrever_tabelas(write, &consolidacao)?;

    Ok((all_data, consolidacao.cst, consolidacao.nat))
}

/// Cabeçalho de cada arquivo no relatório (compartilhado com o modo `--stream`).
pub(crate) fn escrever_cabecalho(
    write: &mut dyn Write,
    numero: usize,
    arquivo: &str,
    mes: u32,
    ano: i32,
    mensagens: &str,
) -> EFDResult<()> {
    writeln!(write, "EFD {numero:02}: {arquivo}")?;
    writeln!(write, "Período de Apuração: {mes:02}/{ano}\n")?;
    write.write_all(mensagens.as_bytes())?;
    Ok(())
}

// ============================================================================
// Funções Auxiliares (Helpers Funcionais)
// ============================================================================

/// Coluna "Linhas": contagem contínua a partir de 2 sobre os documentos já
/// filtrados; `deslocamento` é o total gravado pelos lotes anteriores.
pub(crate) fn numerar_linhas(docs: &mut [DocsFiscais], deslocamento: usize) {
    docs.par_iter_mut().enumerate().for_each(|(j, doc)| {
        doc.linhas = deslocamento + j + 2;
    });
}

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

/// Imprime as tabelas de consolidação (Receita Bruta, CST e Natureza).
pub(crate) fn escrever_tabelas(
    write: &mut dyn Write,
    consolidacao: &Consolidacao,
) -> EFDResult<()> {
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

fn formatar_chunk_csv(chunk: &[DocsFiscais]) -> EFDResult<Vec<u8>> {
    let mut wtr = csv::WriterBuilder::new()
        .delimiter(DELIMITER_CHAR as u8)
        .has_headers(false)
        .quote_style(csv::QuoteStyle::NonNumeric)
        .from_writer(Vec::with_capacity(chunk.len() * 512));

    let mut record = csv::StringRecord::new();
    let mut buf = String::with_capacity(128);
    for doc in chunk {
        doc.preencher_registro_csv(&mut record, &mut buf);
        wtr.write_record(&record)?;
    }

    wtr.into_inner().map_err(|e| EFDError::Io(e.into_error()))
}

/// CSV gravado em lotes sucessivos: fonte única dos modos padrão e `--stream`.
/// Formatação paralela em ondas (~80 MiB de buffer máx.) e IO bufferizado.
pub(crate) struct EscritorCsv {
    saida: BufWriter<File>,
}

impl EscritorCsv {
    /// Cria o arquivo e grava o cabeçalho.
    pub(crate) fn criar(path_csv: &Path) -> EFDResult<Self> {
        let file = File::create(path_csv).map_loc(|e| EFDError::InOut {
            source: e,
            path: path_csv.to_path_buf(),
        })?;
        let mut saida = BufWriter::with_capacity(BUFFER_CAPACITY, file);

        let mut cabecalho = csv::WriterBuilder::new()
            .delimiter(DELIMITER_CHAR as u8)
            .quote_style(csv::QuoteStyle::NonNumeric)
            .from_writer(&mut saida);
        cabecalho.write_record(&DocsFiscais::header_record())?;
        cabecalho.flush()?;
        drop(cabecalho);

        Ok(Self { saida })
    }

    pub(crate) fn escrever(&mut self, data: &[DocsFiscais]) -> EFDResult<()> {
        const CSV_CHUNK_ROWS: usize = 4_096;
        const CSV_WAVE_ROWS: usize = 131_072;

        for wave in data.chunks(CSV_WAVE_ROWS) {
            let buffers = wave
                .par_chunks(CSV_CHUNK_ROWS)
                .map(formatar_chunk_csv)
                .collect::<EFDResult<Vec<Vec<u8>>>>()?;

            for chunk_bytes in buffers {
                self.saida.write_all(&chunk_bytes)?;
            }
        }
        Ok(())
    }

    pub(crate) fn concluir(mut self) -> EFDResult<()> {
        self.saida.flush()?;
        Ok(())
    }
}

pub(crate) fn write_csv(path_csv: &Path, data: &[DocsFiscais]) -> EFDResult<()> {
    let mut csv = EscritorCsv::criar(path_csv)?;
    csv.escrever(data)?;
    csv.concluir()
}

//----------------------------------------------------------------------------//
//                                   Tests                                    //
//----------------------------------------------------------------------------//
//
// cargo test -- --help
// cargo test -- --nocapture
// cargo test -- --show-output

/// Run tests with:
/// cargo test -- --show-output analyze_all
#[cfg(test)]
#[path = "tests/analyze_all_tests.rs"]
mod analyze_all_tests;
