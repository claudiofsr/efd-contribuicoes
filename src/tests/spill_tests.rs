use super::*;
use crate::sysmem::{GIB, KIB, MIB, formatar_bytes, sob_pressao_ram};
use crate::{
    CodigoSituacaoTributaria, TipoDeOperacao,
    structures::{
        analise_dos_creditos::{consolidar_natureza_da_base_de_calculo, finalizar_natureza},
        consolidacao_cst::{consolidar_operacoes_por_cst, finalizar_cst},
    },
};
use crate::{ExcelMemoryMode, mesclar_cst};
use indicatif::ProgressDrawTarget;
use rust_decimal_macros::dec;
use std::{collections::BTreeMap, io::Read};

const TIPOS: [TipoDeOperacao; 7] = [
    TipoDeOperacao::Entrada,
    TipoDeOperacao::Saida,
    TipoDeOperacao::AjusteAcrescimo,
    TipoDeOperacao::AjusteReducao,
    TipoDeOperacao::DescontoNoPeriodo,
    TipoDeOperacao::DescontoPosterior,
    TipoDeOperacao::Detalhamento,
];

#[test]
fn chaves_preserva_tipo_de_operacao() {
    for tipo in TIPOS {
        let chaves = Chaves {
            cnpj_base: "12345678".into(),
            ano: Some(2020),
            tipo_de_operacao: Some(tipo),
            aliq_pis: Some(dec!(1.65)),
            ..Default::default()
        };

        // Ida e volta pelo JSON, como no checkpoint.
        let json = serde_json::to_string(&chaves).unwrap();
        let volta: Chaves = serde_json::from_str(&json).unwrap();

        assert_eq!(volta, chaves, "tipo: {tipo:?}");
    }
}

#[test]
fn rateio_o_ultimo_vence() {
    let mut a = Rateio::default();
    a.atribuir(crate::TipoDeRateio::RecBrutaNCumTribMercInterno, dec!(1));

    let mut b = Rateio::default();
    b.atribuir(crate::TipoDeRateio::RecBrutaNCumTribMercInterno, dec!(2));
    b.atribuir(crate::TipoDeRateio::RecBrutaNCumDeExportacao, dec!(3));

    a.sobrepor(b);

    assert_eq!(a.trib, Some(dec!(2)));
    assert_eq!(a.exp, Some(dec!(3)));
    assert_eq!(a.ntrib, None);
}

#[test]
fn corpo_shard_ida_e_volta_json() {
    let chave = Keys {
        cnpj_base: "12345678".into(),
        ano: Some(2020),
        cst: Some(CodigoSituacaoTributaria::TotalReceitasSaidas),
        ..Default::default()
    };
    let corpo = CorpoShard {
        arquivo: "a.txt".into(),
        mensagens: "linha 1\nlinha \"2\"\n".into(),
        cst: vec![(chave.clone(), Values::default())],
        nat: NatShard::default(),
    };

    let json = serde_json::to_string(&corpo).unwrap();
    let volta: CorpoShard = serde_json::from_str(&json).unwrap();

    assert_eq!(volta.cst[0].0, chave);
    assert_eq!(volta.mensagens, corpo.mensagens);
    assert_eq!(serde_json::to_string(&volta).unwrap(), json);
}

/// Fundir acumuladores de duas metades == consolidar tudo de uma vez.
#[test]
fn acumuladores_fundidos_equivalem_a_consolidacao_global() -> EFDResult<()> {
    let multi = MultiProgress::with_draw_target(ProgressDrawTarget::hidden());
    let info = analyze_one_file(&multi, Path::new("examples/efd_data_random"), 0, 1)?;
    let docs = info.all_docs;
    let config = AppConfig::default();

    let (_, cst_global) = consolidar_operacoes_por_cst(&docs)?;
    let (_, _, nat_global) = consolidar_natureza_da_base_de_calculo(&config, &docs)?;

    let (a, b) = docs.split_at(docs.len() / 2);

    let mut cst = acumular_cst(a);
    mesclar_cst(&mut cst, acumular_cst(b));
    let (_, cst_fundido) = finalizar_cst(cst)?;

    let mut nat = acumular_natureza(a);
    nat.mesclar(acumular_natureza(b));
    let (_, _, nat_fundido) = finalizar_natureza(&config, nat)?;

    assert_eq!(
        serde_json::to_string(&cst_global).unwrap(),
        serde_json::to_string(&cst_fundido).unwrap()
    );
    assert_eq!(
        serde_json::to_string(&nat_global).unwrap(),
        serde_json::to_string(&nat_fundido).unwrap()
    );

    Ok(())
}

/// Partes internas do XLSX, sem `docProps` (que registra o instante da geração).
fn partes_do_xlsx(path: &Path) -> BTreeMap<String, Vec<u8>> {
    let mut zip = zip::ZipArchive::new(File::open(path).unwrap()).unwrap();
    (0..zip.len())
        .filter_map(|i| {
            let mut parte = zip.by_index(i).unwrap();
            let nome = parte.name().unwrap().into_owned();
            let mut bytes = Vec::new();
            parte.read_to_end(&mut bytes).unwrap();
            (!nome.starts_with("docProps/")).then_some((nome, bytes))
        })
        .collect()
}

/// Regressão: `--stream` gerava um Excel sem as abas de detalhe e só gravava o
/// CSV final com uma opção extra. O mesmo arquivo duas vezes exercita a junção das
/// larguras e o deslocamento da coluna "Linhas".
#[test]
fn stream_gera_os_mesmos_arquivos_do_modo_padrao() -> EFDResult<()> {
    let base = tempfile::tempdir()?;
    let arquivo = PathBuf::from("examples/efd_data_random");

    for memory_mode in [ExcelMemoryMode::LowMemory, ExcelMemoryMode::ConstantMemory] {
        for operacoes_de_creditos in [false, true] {
            let executar = |stream: bool| -> EFDResult<(AppConfig, String)> {
                let config = AppConfig {
                    all_files: vec![arquivo.clone(), arquivo.clone()],
                    output_dir: base.path().join(format!("{stream}")),
                    print_csv: true,
                    memory_mode,
                    operacoes_de_creditos,
                    stream,
                    // Arquivo repetido: um worker, pois ambos usam o mesmo `.agg`.
                    jobs: Some(1),
                    ..Default::default()
                };
                let mut log: Vec<u8> = Vec::new();
                crate::executar_programa(&config, &mut log)?;
                let texto = String::from_utf8_lossy(&log)
                    .replace(&config.output_dir.display().to_string(), "");
                Ok((config, texto))
            };

            let (padrao, texto_padrao) = executar(false)?;
            let (stream, texto_stream) = executar(true)?;

            assert_eq!(texto_padrao, texto_stream);
            assert_eq!(fs::read(padrao.path_csv())?, fs::read(stream.path_csv())?);
            assert_eq!(
                partes_do_xlsx(&padrao.path_xlsx()),
                partes_do_xlsx(&stream.path_xlsx()),
                "{memory_mode:?}, -o: {operacoes_de_creditos}"
            );
        }
    }

    Ok(())
}

#[test]
fn nome_base_e_estavel_e_distingue_caminhos() {
    let a = nome_base(Path::new("x/PISCOFINS_1.txt"));
    let b = nome_base(Path::new("y/PISCOFINS_1.txt"));
    assert_eq!(a, nome_base(Path::new("x/PISCOFINS_1.txt")));
    assert_ne!(a, b);
    assert!(a.starts_with("PISCOFINS_1-"));
}

#[test]
fn planejamento_usa_limite_de_90_por_cento_da_ram() {
    assert_eq!(crate::sysmem::FRACAO_MAX_RAM_DISPONIVEL, 0.90);

    let mut arquivo = tempfile::NamedTempFile::new().unwrap();
    arquivo.write_all(&[b'x'; 100]).unwrap();
    arquivo.flush().unwrap();
    let files = vec![arquivo.path().to_path_buf()];
    let config = AppConfig {
        max_ram_bytes: 100,
        jobs: Some(4),
        ..Default::default()
    };
    let plan = planejar_paralelismo(&config, &files);
    assert_eq!(plan.arquivos_simultaneos, 1);
    assert_eq!(plan.threads_pool, 4);
}

#[test]
fn pool_global_preserva_paralelismo_interno_com_um_arquivo() {
    let arquivo = tempfile::NamedTempFile::new().unwrap();
    let files = vec![arquivo.path().to_path_buf()];
    let config = AppConfig {
        max_ram_bytes: crate::sysmem::GIB,
        jobs: Some(4),
        ..Default::default()
    };

    let plan = planejar_paralelismo(&config, &files);
    assert_eq!(plan.arquivos_simultaneos, 1);
    assert_eq!(plan.threads_pool, 4);
}

#[test]
fn cabecalho_shard_preserva_raiz_cnpj_alfanumerica() {
    let cabecalho = CabecalhoShard {
        cnpj_base: "12ABC345".into(),
        ano: 2026,
        mes: 7,
        documentos: 1,
        selecionados: 1,
    };
    let json = serde_json::to_string(&cabecalho).unwrap();
    let restaurado: CabecalhoShard = serde_json::from_str(&json).unwrap();
    assert_eq!(restaurado.cnpj_base, "12ABC345");
}

#[test]
fn formatar_bytes_escolhe_unidade_adequada() {
    assert_eq!(formatar_bytes(512), "512 B");
    assert_eq!(formatar_bytes(2 * KIB), "2.0 KiB");
    assert_eq!(formatar_bytes(5 * MIB / 2), "2.50 MiB");
    assert_eq!(formatar_bytes(3 * GIB / 2), "1.50 GiB");
}

#[test]
fn xlsx_mensal_e_gerado_no_spill_e_limpo_por_limpar_spill() -> EFDResult<()> {
    let base = std::env::temp_dir().join(format!("efd_xlsx_mensal_test_{}", std::process::id()));
    let _ = fs::remove_dir_all(&base);

    let arquivo = PathBuf::from("examples/efd_data_random");
    let config = AppConfig {
        all_files: vec![arquivo.clone()],
        output_dir: base.clone(),
        no_excel: true,
        stream: true,
        xlsx_mensal: true,
        jobs: Some(1),
        ..Default::default()
    };

    let mut log: Vec<u8> = Vec::new();
    crate::executar_programa(&config, &mut log)?;

    let paths = caminhos_do_shard(&config.spill_dir(), &arquivo);
    assert!(
        paths.xlsx.is_file(),
        "xlsx mensal não foi gerado em {}",
        paths.xlsx.display()
    );
    assert!(
        !config.path_xlsx().exists(),
        "-n não deve gerar o Excel principal"
    );

    limpar_spill(&config.spill_dir())?;
    assert!(!paths.xlsx.exists(), "limpar_spill deve remover .xlsx");

    let _ = fs::remove_dir_all(&base);
    Ok(())
}

#[test]
fn ordenar_por_chave_e_deterministico() {
    let mapa: HashMap<Keys, Values> = (1990..2030)
        .map(|ano| {
            (
                Keys {
                    cnpj_base: "00.000.000".into(),
                    ano: Some(ano),
                    ..Default::default()
                },
                Values::default(),
            )
        })
        .collect();
    let a = ordenar_por_chave(mapa.clone());
    let b = ordenar_por_chave(mapa);
    assert_eq!(a.len(), 40);
    assert_eq!(a, b);
    assert!(a.windows(2).all(|w| w[0].0 < w[1].0));
}

/// Regressão: os `.agg` eram serializados na ordem de iteração do HashMap
/// (semente aleatória por instanciação), impedindo a auditoria por b3sum.
#[test]
fn agg_e_byte_a_byte_identico_entre_duas_execucoes() -> EFDResult<()> {
    let base = std::env::temp_dir().join(format!("efd_agg_estavel_{}", std::process::id()));
    let _ = fs::remove_dir_all(&base);
    let arquivo = PathBuf::from("examples/efd_data_random");
    let mut bytes = Vec::new();
    for pasta in ["a", "b"] {
        let config = AppConfig {
            all_files: vec![arquivo.clone()],
            output_dir: base.join(pasta),
            no_excel: true,
            stream: true,
            jobs: Some(1),
            ..Default::default()
        };
        let mut log: Vec<u8> = Vec::new();
        crate::executar_programa(&config, &mut log)?;
        let agg = caminhos_do_shard(&config.spill_dir(), &arquivo).agg;
        let corpo = ler_corpo(&agg)?;
        assert!(
            corpo.cst.windows(2).all(|w| w[0].0 <= w[1].0),
            "cst deve ser serializado em ordem de chave"
        );
        bytes.push(fs::read(&agg)?);
    }
    let _ = fs::remove_dir_all(&base);
    assert_eq!(
        bytes[0], bytes[1],
        "o .agg deve ser estável entre execuções"
    );
    Ok(())
}

/// `--tmp-dir` define onde ficam os temporários do Excel; sem ele, `--stream` usa
/// a pasta de saída e o modo padrão usa o diretório do sistema. O teste se reexecuta com um `TMPDIR` inexistente.
#[test]
fn tmp_dir_define_onde_ficam_os_temporarios_do_excel() -> EFDResult<()> {
    const FILHO: &str = "EFD_TESTE_SEM_TMP";

    if std::env::var_os(FILHO).is_none() {
        let saida = std::process::Command::new(std::env::current_exe()?)
            .arg("tmp_dir_define_onde_ficam_os_temporarios_do_excel")
            .env(FILHO, "1")
            .env("TMPDIR", "/diretorio/inexistente")
            .output()?;
        let texto = String::from_utf8_lossy(&saida.stdout);
        assert!(
            saida.status.success() && texto.contains("1 passed"),
            "{texto}"
        );
        return Ok(());
    }

    let base = tempfile::tempdir_in(".")?;
    let executar = |stream, xlsx_mensal, memory_mode, tmp_dir| {
        let config = AppConfig {
            all_files: vec![PathBuf::from("examples/efd_data_random")],
            output_dir: base.path().join("saida"),
            memory_mode,
            stream,
            xlsx_mensal,
            tmp_dir,
            ..Default::default()
        };
        crate::executar_programa(&config, &mut Vec::new()).map(drop)
    };

    let tmp = base.path().join("tmp");
    for (stream, xlsx_mensal) in [(false, false), (true, false), (true, true)] {
        for modo in [
            ExcelMemoryMode::LowMemory,
            ExcelMemoryMode::ConstantMemory,
            ExcelMemoryMode::InMemory,
        ] {
            executar(stream, xlsx_mensal, modo, Some(tmp.clone()))?;
        }
        let modo = ExcelMemoryMode::LowMemory;
        // O `TMPDIR` inválido só afeta quem usa o diretório do sistema.
        assert_eq!(executar(stream, xlsx_mensal, modo, None).is_ok(), stream);
    }

    Ok(())
}

#[test]
fn tmp_dir_invalido_falha_antes_da_analise() -> EFDResult<()> {
    let base = tempfile::tempdir()?;
    let arquivo = base.path().join("nao-e-diretorio");
    fs::write(&arquivo, "")?;

    let config = AppConfig {
        all_files: vec![PathBuf::from("examples/efd_data_random")],
        output_dir: base.path().join("saida"),
        tmp_dir: Some(arquivo),
        ..Default::default()
    };

    assert!(crate::executar_programa(&config, &mut Vec::new()).is_err());
    assert!(!config.output_dir.exists());
    Ok(())
}

/// Valores da coluna "Linhas" do CSV.
fn coluna_linhas(path: &Path) -> Vec<usize> {
    let mut leitor = csv::ReaderBuilder::new()
        .delimiter(crate::DELIMITER_CHAR as u8)
        .from_path(path)
        .unwrap();
    let coluna = leitor.headers().unwrap().iter().position(|h| h == "Linhas");
    leitor
        .records()
        .map(|registro| registro.unwrap()[coluna.unwrap()].parse().unwrap())
        .collect()
}

/// Regressão: os filtros deixavam "buracos" na coluna "Linhas".
#[test]
fn coluna_linhas_e_continua_apos_filtros() -> EFDResult<()> {
    let base = tempfile::tempdir()?;
    let arquivo = PathBuf::from("examples/efd_data_random");
    let mut totais = Vec::new();

    for (excluir_saidas, operacoes_de_creditos) in
        [(false, false), (true, false), (false, true), (true, true)]
    {
        for arquivos in [1, 2] {
            let executar = |stream: bool| -> EFDResult<AppConfig> {
                let config = AppConfig {
                    all_files: vec![arquivo.clone(); arquivos],
                    output_dir: base.path().join(format!("{stream}")),
                    print_csv: true,
                    excluir_saidas,
                    operacoes_de_creditos,
                    stream,
                    xlsx_mensal: stream,
                    jobs: Some(1),
                    ..Default::default()
                };
                crate::executar_programa(&config, &mut Vec::new())?;
                Ok(config)
            };

            let padrao = executar(false)?;
            let stream = executar(true)?;

            let linhas = coluna_linhas(&padrao.path_csv());
            let esperadas: Vec<usize> = (2..linhas.len() + 2).collect();
            assert_eq!(linhas, esperadas);
            assert_eq!(coluna_linhas(&stream.path_csv()), esperadas);
            totais.push(linhas.len());

            // Cada Excel mensal reinicia em 2: igual ao padrão de um só arquivo.
            if arquivos == 1 {
                let mensal = caminhos_do_shard(&stream.spill_dir(), &arquivo).xlsx;
                assert_eq!(partes_do_xlsx(&mensal), partes_do_xlsx(&padrao.path_xlsx()));
            }
        }
    }

    // Os filtros precisam remover linhas para o teste ter efeito.
    assert!(totais.iter().min() < totais.iter().max());
    assert!(totais[2] < totais[0], "{totais:?}");
    Ok(())
}

#[test]
fn dir_temporario_depende_do_modo_e_de_tmp_dir() {
    let mut config = AppConfig::default();
    assert_eq!(config.dir_temporario(), None);
    config.stream = true;
    assert_eq!(config.dir_temporario(), Some(config.output_dir.as_path()));

    config.tmp_dir = Some(PathBuf::from("zzz"));
    for stream in [false, true] {
        config.stream = stream;
        assert_eq!(config.dir_temporario(), Some(Path::new("zzz")));
    }
}

/// Regressão: as barras da releitura sobrescreviam a barra do Excel.
#[test]
fn releitura_so_desenha_barras_sem_o_excel() {
    for excel_ativo in [true, false] {
        let terminal = indicatif::InMemoryTerm::new(10, 80);
        let alvo = ProgressDrawTarget::term_like(Box::new(terminal.clone()));
        let multi = barras_da_releitura(excel_ativo, alvo);
        let barra = multi.add(indicatif::ProgressBar::new(1));
        barra.inc(1);
        barra.finish();

        assert_eq!(terminal.contents().is_empty(), excel_ativo);
    }
}

#[test]
fn preparar_e_consumir_mantem_a_ordem_e_limita_os_itens_em_voo() -> EFDResult<()> {
    use std::sync::atomic::{AtomicUsize, Ordering::SeqCst};
    let itens: Vec<usize> = (0..8).collect();

    for (antecipar, teto) in [(false, 1), (true, 2)] {
        let em_voo = AtomicUsize::new(0);
        let maximo = AtomicUsize::new(0);
        let mut saida = Vec::new();

        preparar_e_consumir(
            &itens,
            antecipar,
            |_, item| {
                maximo.fetch_max(em_voo.fetch_add(1, SeqCst) + 1, SeqCst);
                Ok(*item)
            },
            |item| {
                std::thread::sleep(std::time::Duration::from_millis(5));
                saida.push(item);
                em_voo.fetch_sub(1, SeqCst);
                Ok(())
            },
        )?;

        assert_eq!(saida, itens);
        assert!(maximo.load(SeqCst) <= teto, "antecipar: {antecipar}");
    }
    Ok(())
}

#[test]
fn preparar_e_consumir_para_no_primeiro_erro() {
    let itens = [0, 1, 2, 3];
    let falhar_em = |alvo: usize, item: usize| {
        if item == alvo {
            Err(EFDError::Other("falha".into()))
        } else {
            Ok(item)
        }
    };

    for antecipar in [false, true] {
        for (erro_ao_preparar, erro_ao_consumir) in [(1, 9), (9, 1)] {
            let mut consumidos = Vec::new();
            let resultado = preparar_e_consumir(
                &itens,
                antecipar,
                |_, item| falhar_em(erro_ao_preparar, *item),
                |item| falhar_em(erro_ao_consumir, item).map(|item| consumidos.push(item)),
            );
            assert!(resultado.is_err());
            assert_eq!(consumidos, [0]);
        }
    }
}

#[test]
fn leitura_antecipada_respeita_o_orcamento_de_ram() {
    let estimativas = [100, 300, 200];
    let mut planejamento = PlanejamentoParalelo {
        threads_pool: 2,
        arquivos_simultaneos: 2,
        orcamento_ram: u64::MAX,
        ram_por_byte: 1,
        retido_maximo: 0,
    };
    assert!(cabem_dois_arquivos(&estimativas, planejamento) || sob_pressao_ram());

    planejamento.orcamento_ram = 499;
    assert!(!cabem_dois_arquivos(&estimativas, planejamento));

    planejamento.orcamento_ram = u64::MAX;
    planejamento.arquivos_simultaneos = 1;
    assert!(!cabem_dois_arquivos(&estimativas, planejamento));
}

/// Com arquivos distintos e a leitura antecipada, as saídas seguem iguais às do
/// modo padrão.
#[test]
fn stream_com_leitura_antecipada_gera_as_mesmas_saidas() -> EFDResult<()> {
    let base = tempfile::tempdir()?;
    let copias: Vec<PathBuf> = (0..4)
        .map(|i| base.path().join(format!("efd{i}.txt")))
        .collect();
    for copia in &copias {
        fs::copy("examples/efd_data_random", copia)?;
    }

    let executar = |stream: bool| -> EFDResult<AppConfig> {
        let config = AppConfig {
            all_files: copias.clone(),
            output_dir: base.path().join(format!("{stream}")),
            print_csv: true,
            stream,
            jobs: Some(4),
            max_ram_bytes: u64::MAX,
            ..Default::default()
        };
        crate::executar_programa(&config, &mut Vec::new())?;
        Ok(config)
    };

    let padrao = executar(false)?;
    let stream = executar(true)?;
    assert_eq!(fs::read(padrao.path_csv())?, fs::read(stream.path_csv())?);
    assert_eq!(
        partes_do_xlsx(&padrao.path_xlsx()),
        partes_do_xlsx(&stream.path_xlsx())
    );
    Ok(())
}

/// Filtros que esvaziam um arquivo não podem impedir o cabeçalho do relatório.
#[test]
fn arquivo_todo_filtrado_mantem_o_cabecalho() -> EFDResult<()> {
    let base = tempfile::tempdir()?;
    let exemplo = fs::read("examples/efd_data_random")?;

    // Bloco 0 e, do bloco C, somente os documentos de saída (C100) e seus filhos.
    let mut em_saida = false;
    let mut recorte = Vec::new();
    for linha in exemplo.split_inclusive(|&b| b == b'\n') {
        let campos: Vec<&[u8]> = linha.split(|&b| b == b'|').collect();
        let registro = campos.get(1).copied().unwrap_or_default();
        if matches!(
            registro,
            b"C100"
                | b"C180"
                | b"C190"
                | b"C380"
                | b"C395"
                | b"C400"
                | b"C490"
                | b"C500"
                | b"C600"
                | b"C800"
                | b"C860"
        ) {
            em_saida = registro == b"C100" && campos.get(2) == Some(&&b"1"[..]);
        }
        let manter = match registro.first() {
            Some(b'0' | b'9') => true,
            Some(b'C') => em_saida || matches!(registro, b"C001" | b"C010" | b"C990"),
            _ => false,
        };
        if manter {
            recorte.extend_from_slice(linha);
        }
    }
    let arquivo = base.path().join("saidas.txt");
    fs::write(&arquivo, recorte)?;

    let executar = |excluir_saidas: bool| -> EFDResult<(usize, String)> {
        let config = AppConfig {
            all_files: vec![arquivo.clone()],
            output_dir: base.path().join(format!("{excluir_saidas}")),
            excluir_saidas,
            no_excel: true,
            ..Default::default()
        };
        let mut log = Vec::new();
        let linhas = crate::executar_programa(&config, &mut log)?.len();
        Ok((linhas, String::from_utf8_lossy(&log).into_owned()))
    };

    assert!(executar(false)?.0 > 0);
    let (linhas, relatorio) = executar(true)?;
    assert_eq!(linhas, 0);
    assert!(relatorio.contains("EFD 01: "));
    Ok(())
}
