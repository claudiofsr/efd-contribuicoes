//! Modo streaming (`--stream`): processa um número ilimitado de arquivos EFD
//! com memória limitada, gerando os mesmos arquivos do modo padrão.
//!
//! MAP (paralelo): para cada arquivo -> análise -> acumuladores (somas por chave)
//! -> temporário `.agg` em `novo/spill` -> descarta tudo.
//!
//! REDUCE: funde os acumuladores e imprime as consolidações. Depois relê um
//! arquivo por vez, na ordem global, acrescentando o detalhe ao CSV e ao Excel.
//!
//! Formato do `.agg`: linha 1 = cabeçalho JSON (curto); linha 2 = corpo JSON.
//! As chaves de consolidação (`Keys` e `Chaves`) serializam sem perda diretamente.

use std::{
    collections::HashMap,
    fs::{self, File},
    io::{self, BufRead, BufReader, BufWriter, Write},
    path::{Path, PathBuf},
    time::Instant,
};

use chrono::{Datelike, NaiveDate};
use indicatif::{MultiProgress, ProgressDrawTarget};
use serde::{Deserialize, Serialize};

use crate::{
    AppConfig, DocsFiscais, EFDError, EFDResult, ExcelEmFluxo, Informacoes, ResultExt,
    analyze_all::{
        ChaveOrdemGlobal, Consolidacao, EscritorCsv, OrdemGlobal, escrever_cabecalho,
        escrever_tabelas, finalizar_consolidacao, imprimir_resumo_periodo, numerar_linhas,
        print_arquivos_selecionados, should_keep_record,
    },
    analyze_one_file,
    structures::{
        analise_dos_creditos::{AcumuladoNatureza, Chaves, Rateio, Valores, acumular_natureza},
        consolidacao_cst::{AcumuladoCST, Keys, Values, acumular_cst, mesclar_cst},
    },
    sysmem::{
        PlanejamentoParalelo, cabem_dois_arquivos, criar_pool_rayon, planejar_paralelismo,
        processar_arquivos_em_paralelo,
    },
    write_xlsx_com_progresso,
};

// ============================================================================
// Formato dos checkpoints
// ============================================================================

#[derive(Debug, Clone, Serialize, Deserialize)]
struct CabecalhoShard {
    cnpj_base: String,
    ano: i32,
    mes: u32,
    /// Nº de documentos fiscais extraídos ANTES do filtro de saída (0 = ignorado).
    documentos: usize,
    /// Nº de documentos que sobrevivem ao filtro de saída (linhas de detalhe).
    selecionados: usize,
}

#[derive(Debug, Serialize, Deserialize)]
struct CorpoShard {
    arquivo: String,
    mensagens: String,
    cst: Vec<(Keys, Values)>,
    nat: NatShard,
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct NatShard {
    base: Vec<(Chaves, Valores)>,
    rateio: Vec<(Chaves, Rateio)>,
    ajustes: Vec<(Chaves, Valores)>,
    descontos: Vec<(Chaves, Valores)>,
}

/// Coleta o acumulador em ordem determinística de chave: o `.agg` precisa ser
/// byte a byte estável entre execuções, para auditoria por b3sum.
fn ordenar_por_chave<K: Ord, V>(mapa: HashMap<K, V>) -> Vec<(K, V)> {
    let mut itens: Vec<(K, V)> = mapa.into_iter().collect();
    itens.sort_unstable_by(|a, b| a.0.cmp(&b.0));
    itens
}

impl From<AcumuladoNatureza> for NatShard {
    fn from(a: AcumuladoNatureza) -> Self {
        Self {
            base: ordenar_por_chave(a.base),
            rateio: ordenar_por_chave(a.rateio),
            ajustes: ordenar_por_chave(a.ajustes),
            descontos: ordenar_por_chave(a.descontos),
        }
    }
}

impl From<NatShard> for AcumuladoNatureza {
    fn from(s: NatShard) -> Self {
        Self {
            base: s.base.into_iter().collect(),
            rateio: s.rateio.into_iter().collect(),
            ajustes: s.ajustes.into_iter().collect(),
            descontos: s.descontos.into_iter().collect(),
        }
    }
}

// ============================================================================
// Arquivos auxiliares (checkpoint, nomes)
// ============================================================================

fn invalid_data<E: std::error::Error + Send + Sync + 'static>(e: E) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, e)
}

fn com_caminho(e: io::Error, path: &Path) -> io::Error {
    io::Error::new(e.kind(), format!("{}: {e}", path.display()))
}

/// Nome-base estável do checkpoint: `<nome do arquivo>-<8 hex do hash do caminho>`.
fn nome_base(arquivo: &Path) -> String {
    let stem = arquivo
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| "efd".to_string());
    let hash = blake3::hash(arquivo.to_string_lossy().as_bytes()).to_hex();
    format!("{stem}-{}", &hash.as_str()[..8])
}

struct CaminhosShard {
    agg: PathBuf,
    xlsx: PathBuf,
}

fn caminhos_do_shard(spill_dir: &Path, arquivo: &Path) -> CaminhosShard {
    let base = nome_base(arquivo);
    CaminhosShard {
        agg: spill_dir.join(format!("{base}.agg")),
        xlsx: spill_dir.join(format!("{base}.xlsx")),
    }
}

fn ler_cabecalho(path: &Path) -> Option<CabecalhoShard> {
    let file = File::open(path).ok()?;
    let mut linha = String::new();
    BufReader::new(file).read_line(&mut linha).ok()?;
    serde_json::from_str(linha.trim_end()).ok()
}

fn ler_corpo(path: &Path) -> io::Result<CorpoShard> {
    let file = File::open(path).map_err(|e| com_caminho(e, path))?;
    let mut leitor = BufReader::new(file);
    let mut cabecalho = String::new();
    leitor.read_line(&mut cabecalho)?;
    serde_json::from_reader(leitor).map_err(|e| com_caminho(invalid_data(e), path))
}

/// Escrita atômica: grava em `.tmp` e renomeia (o `.agg` é o marcador de "concluído").
fn gravar_shard(path: &Path, cab: &CabecalhoShard, corpo: &CorpoShard) -> io::Result<()> {
    let tmp = path.with_extension("agg.tmp");
    {
        let mut w = BufWriter::new(File::create(&tmp).map_err(|e| com_caminho(e, &tmp))?);
        serde_json::to_writer(&mut w, cab).map_err(invalid_data)?;
        w.write_all(b"\n")?;
        serde_json::to_writer(&mut w, corpo).map_err(invalid_data)?;
        w.write_all(b"\n")?;
        w.flush()?;
    }
    fs::rename(&tmp, path)
}

fn limpar_spill(dir: &Path) -> io::Result<()> {
    for entrada in fs::read_dir(dir)? {
        let path = entrada?.path();
        let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("");
        if path.is_file() && matches!(ext, "agg" | "xlsx" | "tmp") {
            fs::remove_file(path)?;
        }
    }
    Ok(())
}

// ============================================================================
// MAP: um arquivo
// ============================================================================

fn analisar(
    multi: &MultiProgress,
    arquivo: &Path,
    index: usize,
    total: usize,
) -> EFDResult<Informacoes> {
    analyze_one_file(multi, arquivo, index, total).map_loc(|error| EFDError::AnalyzeFileError {
        source: Box::new(error),
        arquivo: arquivo.to_path_buf(),
    })
}

fn processar_arquivo(
    config: &AppConfig,
    spill_dir: &Path,
    multi: &MultiProgress,
    arquivo: &Path,
    index: usize,
    total: usize,
) -> EFDResult<()> {
    let paths = caminhos_do_shard(spill_dir, arquivo);

    let mut info = analisar(multi, arquivo, index, total)?;
    let documentos = info.all_docs.len();

    // Acumuladores sobre TODAS as linhas (o filtro de saída vem depois).
    let cst = acumular_cst(&info.all_docs);
    let nat = acumular_natureza(&info.all_docs);

    let selecionados = info
        .all_docs
        .iter()
        .filter(|doc| should_keep_record(doc, config))
        .count();

    if documentos > 0 && config.xlsx_mensal {
        let consolidacao = finalizar_consolidacao(config, cst.clone(), nat.clone())?;
        info.all_docs.retain(|doc| should_keep_record(doc, config));
        numerar_linhas(&mut info.all_docs, 0);

        let tmp = paths.xlsx.with_extension("xlsx.tmp");
        write_xlsx_com_progresso(
            &tmp,
            &info.all_docs,
            &consolidacao.cst,
            &consolidacao.nat,
            config.memory_mode,
            config.dir_temporario(),
            multi,
        )?;
        fs::rename(&tmp, &paths.xlsx)?;
    }

    let cab = CabecalhoShard {
        cnpj_base: info.cnpj_base.to_string(),
        ano: info.periodo_de_apuracao.year(),
        mes: info.periodo_de_apuracao.month(),
        documentos,
        selecionados,
    };

    let corpo = CorpoShard {
        arquivo: arquivo.display().to_string(),
        mensagens: info.messages,
        cst: ordenar_por_chave(cst),
        nat: NatShard::from(nat),
    };

    gravar_shard(&paths.agg, &cab, &corpo)?;
    Ok(())
}

fn mapear(
    config: &AppConfig,
    spill_dir: &Path,
    files: &[PathBuf],
    planejamento: PlanejamentoParalelo,
) -> EFDResult<Vec<u64>> {
    let total = files.len();
    let multi = MultiProgress::new();
    let pool = criar_pool_rayon(planejamento.threads_pool, "streaming")?;

    let inicio = Instant::now();
    let processados =
        processar_arquivos_em_paralelo(files, &pool, planejamento, |index, arquivo| {
            processar_arquivo(config, spill_dir, &multi, arquivo, index, total)
        })?;
    log::debug!(
        "MAP streaming: {} arquivos, {} simultâneo(s), {} threads Rayon, {:?}.",
        files.len(),
        planejamento.arquivos_simultaneos,
        planejamento.threads_pool,
        inicio.elapsed()
    );
    Ok(processados.estimativas)
}

// ============================================================================
// REDUCE
// ============================================================================

struct ItemShard {
    index: usize,
    cab: CabecalhoShard,
    agg: PathBuf,
    arquivo: PathBuf,
}

impl ChaveOrdemGlobal for ItemShard {
    fn chave_ordem_global(&self) -> OrdemGlobal<'_> {
        OrdemGlobal {
            cnpj: &self.cab.cnpj_base,
            ano: self.cab.ano,
            mes: self.cab.mes,
            ordem: self.index,
        }
    }
}

/// Lê só a 1ª linha de cada `.agg` e devolve os arquivos com documentos na ordem
/// do modo padrão: (cnpj base, ano, mês, ordem dos arquivos).
fn listar_itens(spill_dir: &Path, files: &[PathBuf]) -> EFDResult<Vec<ItemShard>> {
    let mut itens = Vec::with_capacity(files.len());

    for (index, arquivo) in files.iter().enumerate() {
        let agg = caminhos_do_shard(spill_dir, arquivo).agg;
        let cab = ler_cabecalho(&agg).map_loc(|_| EFDError::ShardCorrupto { path: agg.clone() })?;
        if cab.documentos > 0 {
            itens.push(ItemShard {
                index,
                cab,
                agg,
                arquivo: arquivo.clone(),
            });
        }
    }

    itens.sort_by(|a, b| a.cmp_chave(b));

    Ok(itens)
}

/// Funde os checkpoints de `itens` (já na ordem global) e finaliza a consolidação.
/// O texto enviado a `write` reproduz o do modo padrão: por arquivo (cabeçalho,
/// mensagens e tabelas), resumo do período e, com mais de um arquivo, as globais.
fn consolidar_itens(
    config: &AppConfig,
    itens: &[ItemShard],
    write: &mut dyn Write,
) -> EFDResult<Consolidacao> {
    let mut cst: AcumuladoCST = HashMap::new();
    let mut nat = AcumuladoNatureza::default();
    let mut periodos: Vec<NaiveDate> = Vec::with_capacity(itens.len());

    for (n, item) in itens.iter().enumerate() {
        let corpo = ler_corpo(&item.agg)?;

        escrever_cabecalho(
            write,
            n + 1,
            &corpo.arquivo,
            item.cab.mes,
            item.cab.ano,
            &corpo.mensagens,
        )?;

        let cst_arquivo: AcumuladoCST = corpo.cst.into_iter().collect();
        let nat_arquivo: AcumuladoNatureza = corpo.nat.into();

        // Consolidação individual por arquivo (sempre impressa, como no modo padrão).
        let consolidacao =
            finalizar_consolidacao(config, cst_arquivo.clone(), nat_arquivo.clone())?;
        escrever_tabelas(write, &consolidacao)?;

        mesclar_cst(&mut cst, cst_arquivo);
        nat.mesclar(nat_arquivo);

        if let Some(data) = NaiveDate::from_ymd_opt(item.cab.ano, item.cab.mes, 1) {
            periodos.push(data);
        }
    }

    imprimir_resumo_periodo(&periodos, write)?;

    let consolidacao = finalizar_consolidacao(config, cst, nat)?;

    // Tabelas globais somente com mais de um arquivo (como no modo padrão).
    if itens.len() > 1 {
        escrever_tabelas(write, &consolidacao)?;
    }

    Ok(consolidacao)
}

/// A barra do Excel é a única visível enquanto ele é gravado: um segundo
/// controlador no mesmo terminal faria as linhas se repetirem.
fn barras_da_releitura(excel_ativo: bool, alvo: ProgressDrawTarget) -> MultiProgress {
    MultiProgress::with_draw_target(if excel_ativo {
        ProgressDrawTarget::hidden()
    } else {
        alvo
    })
}

/// Chama `consumir` com cada item preparado, em ordem. Com `antecipar`, o item
/// seguinte é preparado em outra thread enquanto o atual é consumido, e não há
/// mais do que esses dois em RAM.
fn preparar_e_consumir<I: Sync, T: Send>(
    itens: &[I],
    antecipar: bool,
    mut preparar: impl FnMut(usize, &I) -> EFDResult<T> + Send,
    mut consumir: impl FnMut(T) -> EFDResult<()>,
) -> EFDResult<()> {
    if !antecipar {
        for (n, item) in itens.iter().enumerate() {
            consumir(preparar(n, item)?)?;
        }
        return Ok(());
    }

    std::thread::scope(|escopo| {
        // Capacidade zero: o preparador só prossegue quando o item é retirado.
        let (envio, recebimento) = std::sync::mpsc::sync_channel(0);
        escopo.spawn(move || {
            for (n, item) in itens.iter().enumerate() {
                let preparado = preparar(n, item);
                let falhou = preparado.is_err();
                if envio.send(preparado).is_err() || falhou {
                    break;
                }
            }
        });
        for preparado in recebimento {
            consumir(preparado?)?;
        }
        Ok(())
    })
}

/// Grava o Excel e o CSV do modo padrão com no máximo dois arquivos EFD em RAM.
fn gravar_saidas(
    config: &AppConfig,
    itens: &[ItemShard],
    consolidacao: &Consolidacao,
    planejamento: PlanejamentoParalelo,
    estimativas: &[u64],
    write: &mut dyn Write,
) -> EFDResult<()> {
    let path_xlsx = config.path_xlsx();
    let path_csv = config.path_csv();
    if !config.no_excel {
        writeln!(write, "Write Excel xlsx file: {:?}\n", path_xlsx.display())?;
    }
    if config.print_csv {
        writeln!(write, "Write csv file: {:?}\n", path_csv.display())?;
    }
    if config.no_excel && !config.print_csv {
        return Ok(());
    }

    let total_linhas = itens.iter().map(|item| item.cab.selecionados).sum();
    let mut excel = (!config.no_excel)
        .then(|| {
            ExcelEmFluxo::criar(
                &path_xlsx,
                total_linhas,
                config.memory_mode,
                config.dir_temporario(),
            )
        })
        .transpose()?;
    let mut csv = config
        .print_csv
        .then(|| EscritorCsv::criar(&path_csv))
        .transpose()?;

    let pool = criar_pool_rayon(planejamento.threads_pool, "streaming (saídas)")?;
    let multi = barras_da_releitura(excel.is_some(), ProgressDrawTarget::stderr());
    let antecipar = cabem_dois_arquivos(estimativas, planejamento);
    log::debug!("Leitura antecipada na gravação: {antecipar}.");
    let mut deslocamento = 0;

    let preparar = |n: usize, item: &ItemShard| -> EFDResult<Vec<DocsFiscais>> {
        let mut info = pool.install(|| analisar(&multi, &item.arquivo, n, itens.len()))?;
        if info.all_docs.len() != item.cab.documentos {
            return Err(EFDError::Other(format!(
                "arquivo alterado durante o processamento: {}",
                item.arquivo.display()
            )));
        }

        info.all_docs.retain(|doc| should_keep_record(doc, config));
        numerar_linhas(&mut info.all_docs, deslocamento);
        deslocamento += info.all_docs.len();
        Ok(info.all_docs)
    };

    preparar_e_consumir(itens, antecipar, preparar, |docs: Vec<DocsFiscais>| {
        std::thread::scope(|escopo| {
            let tarefa_csv = csv
                .as_mut()
                .map(|csv| escopo.spawn(|| pool.install(|| csv.escrever(&docs))));
            if let Some(excel) = excel.as_mut() {
                excel.escrever(&docs)?;
            }
            tarefa_csv.map_or(Ok(()), |tarefa| {
                tarefa.join().unwrap_or({
                    Err(EFDError::ThreadFalhou {
                        contexto: "escrita do CSV",
                    })
                })
            })
        })
    })?;

    if let Some(excel) = excel {
        excel.concluir(&consolidacao.cst, &consolidacao.nat)?;
    }
    if let Some(csv) = csv {
        csv.concluir()?;
    }
    Ok(())
}

// ============================================================================
// Ponto de entrada
// ============================================================================

pub(crate) fn executar_streaming(config: &AppConfig, write: &mut dyn Write) -> EFDResult<()> {
    let spill_dir = config.spill_dir();
    for dir in [&config.output_dir, &spill_dir] {
        fs::create_dir_all(dir)
            .map_loc(|e| EFDError::DirectoryCreationFailed(dir.display().to_string(), e))?;
    }

    limpar_spill(&spill_dir)?;

    let files: &[PathBuf] = &config.all_files;
    let planejamento = planejar_paralelismo(config, files);

    // Mesmo texto inicial do modo padrão (lista dos arquivos selecionados).
    print_arquivos_selecionados(files, write)?;

    log::debug!(
        "Modo streaming: {} arquivos, {} simultâneo(s), {} threads Rayon. Spill: {}",
        files.len(),
        planejamento.arquivos_simultaneos,
        planejamento.threads_pool,
        spill_dir.display()
    );

    let estimativas = mapear(config, &spill_dir, files, planejamento)?;

    let itens = listar_itens(&spill_dir, files)?;
    let consolidacao = consolidar_itens(config, &itens, write)?;
    gravar_saidas(
        config,
        &itens,
        &consolidacao,
        planejamento,
        &estimativas,
        write,
    )
}

//----------------------------------------------------------------------------//
//                                   Tests                                    //
//----------------------------------------------------------------------------//

/// Run tests with:
/// cargo test -- --show-output spill_tests
#[cfg(test)]
#[path = "tests/spill_tests.rs"]
mod spill_tests;
