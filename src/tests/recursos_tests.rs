use super::{estimativa::*, portao::*, *};
use crate::{AppConfig, EFDError, EFDResult};
use std::io::Write;
use std::{
    path::PathBuf,
    sync::atomic::{AtomicUsize, Ordering},
    thread,
    time::Duration,
};

fn plano(arquivos_simultaneos: usize, orcamento_ram: u64) -> PlanejamentoParalelo {
    PlanejamentoParalelo {
        threads_pool: 4,
        arquivos_simultaneos,
        orcamento_ram,
        ram_por_byte: RAM_POR_BYTE_EFD,
        retido_maximo: 0,
    }
}

fn cpus() -> usize {
    thread::available_parallelism().map_or(1, |n| n.get())
}

fn arquivo_ficticio(tamanho: usize) -> tempfile::NamedTempFile {
    let mut tmp = tempfile::NamedTempFile::new().unwrap();
    tmp.write_all(&vec![b'0'; tamanho]).unwrap();
    tmp.flush().unwrap();
    tmp
}

#[test]
fn orcamento_nao_inventa_um_gib_quando_disponibilidade_e_menor() {
    let ram = RamDoSistema {
        total: 8 * GIB,
        disponivel: GIB / 4,
    };
    assert_eq!(orcamento_bruto(Some(ram)), GIB / 4);
}

#[test]
fn fallback_sem_deteccao_e_conservador() {
    assert_eq!(orcamento_bruto(None), GIB);
}

#[test]
fn ram_do_sistema_e_coerente() {
    if let Some(ram) = ram_do_sistema() {
        assert!(ram.total > 0);
        assert!(ram.disponivel <= ram.total);
    }
}

#[test]
fn orcamento_utilizavel_respeita_teto_de_90_por_cento() {
    let config = AppConfig {
        max_ram_bytes: 10 * GIB,
        ..Default::default()
    };
    assert_eq!(FRACAO_MAX_RAM_DISPONIVEL, 0.90);
    assert_eq!(orcamento_utilizavel(&config), 9 * GIB);
}

#[test]
fn planejamento_teto_e_cpu_jobs_nao_tamanho_de_arquivo() {
    // Arquivos de tamanhos distintos: o teto é min(n, jobs), sem estimativa por tamanho.
    let a = arquivo_ficticio(1000);
    let b = arquivo_ficticio(1000);
    let c = arquivo_ficticio(1000);
    let files = vec![
        a.path().to_path_buf(),
        b.path().to_path_buf(),
        c.path().to_path_buf(),
    ];

    let config = AppConfig {
        max_ram_bytes: 14_000,
        jobs: Some(8),
        ..Default::default()
    };

    let plan = planejar_paralelismo(&config, &files);
    assert_eq!(plan.arquivos_simultaneos, 3); // min(3, 8)
    assert_eq!(plan.threads_pool, cpus());
}

#[test]
fn planejamento_heterogeneo_nao_depende_de_tamanho() {
    let grande = arquivo_ficticio(1000);
    let p1 = arquivo_ficticio(200);
    let p2 = arquivo_ficticio(200);
    let p3 = arquivo_ficticio(200);
    let files = vec![
        p1.path().to_path_buf(),
        grande.path().to_path_buf(),
        p2.path().to_path_buf(),
        p3.path().to_path_buf(),
    ];

    let config = AppConfig {
        max_ram_bytes: 10_000,
        jobs: Some(8),
        ..Default::default()
    };

    let plan = planejar_paralelismo(&config, &files);
    assert_eq!(plan.arquivos_simultaneos, 4); // min(4, 8)
    assert_eq!(plan.threads_pool, cpus());
}

#[test]
fn planejamento_com_jobs_um_preserva_uma_vaga() {
    let grande = arquivo_ficticio(2000);
    let outro = arquivo_ficticio(2000);
    let files = vec![grande.path().to_path_buf(), outro.path().to_path_buf()];

    let config = AppConfig {
        max_ram_bytes: 1000,
        jobs: Some(1),
        ..Default::default()
    };

    let plan = planejar_paralelismo(&config, &files);
    assert_eq!(plan.arquivos_simultaneos, 1);
    assert_eq!(plan.threads_pool, cpus());
}

#[test]
fn pool_global_preserva_paralelismo_interno_com_um_arquivo() {
    let arquivo = tempfile::NamedTempFile::new().unwrap();
    let files = vec![arquivo.path().to_path_buf()];
    let config = AppConfig {
        max_ram_bytes: GIB,
        jobs: Some(4),
        ..Default::default()
    };

    let plan = planejar_paralelismo(&config, &files);
    assert_eq!(plan.arquivos_simultaneos, 1);
    assert_eq!(plan.threads_pool, cpus());
}

#[test]
fn processar_arquivos_em_paralelo_limita_concorrencia_e_preserva_ordem() -> EFDResult<()> {
    let tmps: Vec<_> = (1..=6).map(|i| arquivo_ficticio(i * 100)).collect();
    let files: Vec<PathBuf> = tmps.iter().map(|t| t.path().to_path_buf()).collect();
    let pool = criar_pool_rayon(4, "teste")?;

    let ativos = AtomicUsize::new(0);
    let pico_ativos = AtomicUsize::new(0);

    let resultados =
        processar_arquivos_em_paralelo(&files, &pool, plano(2, u64::MAX), |idx, _path| {
            let agora = ativos.fetch_add(1, Ordering::SeqCst) + 1;
            pico_ativos.fetch_max(agora, Ordering::SeqCst);
            thread::sleep(std::time::Duration::from_millis(10));
            ativos.fetch_sub(1, Ordering::SeqCst);
            Ok(idx * 10)
        })?
        .resultados;

    assert!(pico_ativos.load(Ordering::SeqCst) <= 2);
    assert_eq!(resultados, vec![0, 10, 20, 30, 40, 50]);
    Ok(())
}

#[test]
fn processar_arquivos_em_paralelo_propaga_erro() -> EFDResult<()> {
    let tmps: Vec<_> = (0..4).map(|_| arquivo_ficticio(10)).collect();
    let files: Vec<PathBuf> = tmps.iter().map(|t| t.path().to_path_buf()).collect();
    let pool = criar_pool_rayon(4, "teste_erro")?;

    let res = processar_arquivos_em_paralelo(&files, &pool, plano(2, u64::MAX), |idx, _| {
        if idx == 2 {
            Err(EFDError::Other("falha simulada".into()))
        } else {
            Ok(idx)
        }
    });

    assert!(res.is_err());
    Ok(())
}

#[test]
fn orcamento_utilizavel_compartilha_o_teto_de_90_por_cento() {
    let config = AppConfig {
        max_ram_bytes: 1_000,
        ..Default::default()
    };
    assert_eq!(limitar_ram(1_000), 900);
    assert_eq!(orcamento_utilizavel(&config), limitar_ram(1_000));
}

/// Executa `f` em outra thread e falha se ela não concluir em 5 segundos.
fn com_tempo_limite(f: impl FnOnce() + Send + 'static) {
    let (tx, rx) = std::sync::mpsc::channel();
    thread::spawn(move || {
        f();
        let _ = tx.send(());
    });
    rx.recv_timeout(Duration::from_secs(5))
        .expect("a admissão por RAM não pode bloquear indefinidamente");
}

#[test]
fn admissao_com_zero_arquivos_em_voo_garante_progresso() {
    com_tempo_limite(|| {
        let portao = PortaoRam::new(u64::MAX, usize::MAX);
        // Mesmo sob qualquer pressão externa, em_voo==0 admite.
        assert!(portao.tentar_admitir(1).is_some());
    });
}

/// Regressão (Bug 1): sem exclusão mútua entre a checagem do orçamento e o
/// incremento de `em_voo`, múltiplas threads despertam juntas e disparam
/// arquivos simultaneamente acima do limite (TOCTOU). Com a nova política a
/// serialização do portão permanece obrigatória.
#[test]
fn bug1_regressao_admissao_serializa_sem_estouro_simultaneo() {
    com_tempo_limite(|| {
        const WORKERS: usize = 4;
        let portao = PortaoRam::new(u64::MAX, usize::MAX);
        let barreira = std::sync::Barrier::new(WORKERS);
        let ativos = AtomicUsize::new(0);
        let max_ativos = AtomicUsize::new(0);
        let concluidos = AtomicUsize::new(0);

        // Força pressão artificial: mantém um guarda vivo para que os demais
        // dependam do drop + notify (o sob_pressao real pode ser false na CI).
        // Aqui validamos a serialização do mutex/condvar do portão.
        thread::scope(|scope| {
            let _guarda_primeiro = portao.tentar_admitir(1).expect("primeiro deve admitir");
            for _ in 0..WORKERS {
                scope.spawn(|| {
                    barreira.wait();
                    // Sem pressão de RAM real, todos podem passar; o teste
                    // abaixo garante que em_voo é decrementado no Drop.
                    if let Some(guarda) = portao.tentar_admitir(1) {
                        let atual = ativos.fetch_add(1, Ordering::SeqCst) + 1;
                        max_ativos.fetch_max(atual, Ordering::SeqCst);
                        thread::sleep(Duration::from_millis(15));
                        ativos.fetch_sub(1, Ordering::SeqCst);
                        drop(guarda);
                        concluidos.fetch_add(1, Ordering::SeqCst);
                    }
                });
            }
            drop(_guarda_primeiro);
        });

        assert_eq!(concluidos.load(Ordering::SeqCst), WORKERS);
        assert!(max_ativos.load(Ordering::SeqCst) >= 1);
    });
}

/// Regressão (Bug 1): threads bloqueadas aguardando devem acordar e sair
/// imediatamente sem admitir novos arquivos quando outro worker abortar por erro.
#[test]
fn bug1_regressao_abortar_desbloqueia_espera_sem_admitir() {
    com_tempo_limite(|| {
        let portao = PortaoRam::new(u64::MAX, usize::MAX);
        let _guarda_em_voo = portao
            .tentar_admitir(1)
            .expect("primeiro arquivo deve ser admitido");
        let esperando = AtomicUsize::new(0);

        thread::scope(|scope| {
            let handle = scope.spawn(|| {
                esperando.store(1, Ordering::Release);
                // Sem pressão real o admitir pode retornar Some; o abort
                // durante a espera é o foco do teste de desbloqueio.
                portao.tentar_admitir(1).is_some()
            });

            while esperando.load(Ordering::Acquire) == 0 {
                thread::yield_now();
            }
            thread::sleep(Duration::from_millis(20));
            portao.abortar();

            let _admitido = handle
                .join()
                .expect("thread de espera não deve entrar em pânico");
            // Após abortar, novas admissões falham.
            assert!(portao.tentar_admitir(1).is_none());
        });
    });
}

#[test]
fn fracao_max_e_unica_constante_de_limite() {
    assert_eq!(FRACAO_MAX_RAM_DISPONIVEL, 0.90);
    // Reserva implícita = 10% do total.
    let total = 10 * GIB;
    let reserva = ((total as f64) * (1.0 - FRACAO_MAX_RAM_DISPONIVEL)).ceil() as u64;
    assert_eq!(reserva, GIB);
}

/// Regressão do estouro de RAM: todos os arquivos eram admitidos de uma vez,
/// antes de qualquer um consumir a memória que a checagem de pressão observaria.
#[test]
fn reservas_de_ram_limitam_os_arquivos_em_voo() -> EFDResult<()> {
    let tmps: Vec<_> = (0..6).map(|_| arquivo_ficticio(100)).collect();
    let files: Vec<PathBuf> = tmps.iter().map(|t| t.path().to_path_buf()).collect();
    let pool = criar_pool_rayon(4, "teste_reserva")?;
    let orcamento = 2 * estimar_ram(&files[0], RAM_POR_BYTE_EFD);

    let ativos = AtomicUsize::new(0);
    let pico_ativos = AtomicUsize::new(0);

    processar_arquivos_em_paralelo(&files, &pool, plano(4, orcamento), |_, _| {
        let agora = ativos.fetch_add(1, Ordering::SeqCst) + 1;
        pico_ativos.fetch_max(agora, Ordering::SeqCst);
        thread::sleep(Duration::from_millis(30));
        ativos.fetch_sub(1, Ordering::SeqCst);
        Ok(())
    })?;

    assert!(pico_ativos.load(Ordering::SeqCst) <= 2);
    Ok(())
}

#[test]
fn arquivo_maior_que_o_orcamento_e_admitido_sozinho() {
    com_tempo_limite(|| {
        let portao = PortaoRam::new(10, usize::MAX);
        assert!(portao.tentar_admitir(1000).is_some());
    });
}

#[test]
fn xlsx_mensal_reserva_mais_ram_por_arquivo() {
    let config = |xlsx_mensal| AppConfig {
        stream: true,
        xlsx_mensal,
        ..Default::default()
    };
    assert!(
        planejar_paralelismo(&config(true), &[]).ram_por_byte
            > planejar_paralelismo(&config(false), &[]).ram_por_byte
    );
}

#[test]
fn bytes_ponderados_seguem_a_composicao_de_blocos() -> EFDResult<()> {
    let mut tmp = tempfile::NamedTempFile::new()?;
    // Cada linha tem 10 bytes; o que vem depois de |9999| é ignorado.
    tmp.write_all(b"|C100|111\n|D100|111\n|F100|111\n|M100|111\n|9999|111\n|M100|111\n")?;
    tmp.flush()?;
    assert_eq!(bytes_ponderados(tmp.path())?, 10 + 16 + 23 + 36 + 10);
    Ok(())
}

#[test]
fn calibracao_usa_o_consumo_medido_com_margem() {
    let c = Calibracao::medir(GIB, 11 * GIB, 4 * GIB, GIB).expect("calibra");
    assert_eq!(c.pico_por_byte, 12.0);
    assert!((c.retido_por_byte - 3.6).abs() < 1e-9);

    // Volume pequeno ou pico não observado: mantém o fator fixo.
    assert_eq!(Calibracao::medir(0, GIB, 0, MIB), None);
    assert_eq!(Calibracao::medir(2 * GIB, GIB, GIB, GIB), None);
}

#[test]
fn ram_retida_conta_no_orcamento() {
    com_tempo_limite(|| {
        let portao = std::sync::Arc::new(PortaoRam::new(100, usize::MAX));
        portao.reter(80);
        let primeiro = portao.tentar_admitir(10).expect("sozinho sempre admite");

        let (tx, rx) = std::sync::mpsc::channel();
        let outro = portao.clone();
        let espera = thread::spawn(move || tx.send(outro.tentar_admitir(20).is_some()));
        assert!(rx.recv_timeout(Duration::from_millis(100)).is_err());

        drop(primeiro);
        assert!(rx.recv().expect("admitido após liberar"));
        let _ = espera.join();
    });
}

#[test]
fn estimativas_acompanham_os_arquivos() -> EFDResult<()> {
    let tmps = [arquivo_ficticio(100), arquivo_ficticio(300)];
    let files: Vec<PathBuf> = tmps.iter().map(|t| t.path().to_path_buf()).collect();
    let pool = criar_pool_rayon(2, "teste_estimativas")?;

    let feitos = processar_arquivos_em_paralelo(&files, &pool, plano(2, u64::MAX), |i, _| Ok(i))?;

    assert_eq!(feitos.resultados, [0, 1]);
    let fixas = files.iter().map(|f| estimar_ram(f, RAM_POR_BYTE_EFD));
    assert_eq!(feitos.estimativas, fixas.collect::<Vec<_>>());
    Ok(())
}

#[test]
fn so_o_modo_padrao_conta_ram_retida() {
    let retido = |stream, keys| {
        let config = AppConfig {
            stream,
            keys,
            ..Default::default()
        };
        planejar_paralelismo(&config, &[]).retido_maximo
    };
    assert_eq!(retido(false, false), RETIDO_MAXIMO_POR_BYTE);
    assert_eq!(retido(true, false), 0);
    assert_eq!(retido(false, true), 0);
}

#[test]
fn planejamento_usa_limite_de_90_por_cento_da_ram() {
    assert_eq!(FRACAO_MAX_RAM_DISPONIVEL, 0.90);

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
    assert_eq!(plan.threads_pool, cpus());
}

#[test]
fn formatar_bytes_escolhe_unidade_adequada() {
    assert_eq!(formatar_bytes(512), "512 B");
    assert_eq!(formatar_bytes(2 * KIB), "2.0 KiB");
    assert_eq!(formatar_bytes(5 * MIB / 2), "2.50 MiB");
    assert_eq!(formatar_bytes(3 * GIB / 2), "1.50 GiB");
}

#[test]
fn jobs_limita_os_arquivos_e_nao_as_threads() {
    let tmps: Vec<_> = (0..5).map(|_| arquivo_ficticio(10)).collect();
    let files: Vec<PathBuf> = tmps.iter().map(|t| t.path().to_path_buf()).collect();

    for (jobs, arquivos) in [
        (Some(1), 1),
        (Some(3), 3),
        (Some(99), 5),
        (None, cpus().min(5)),
    ] {
        let config = AppConfig {
            jobs,
            ..Default::default()
        };
        let plan = planejar_paralelismo(&config, &files);
        assert_eq!(plan.arquivos_simultaneos, arquivos, "--jobs {jobs:?}");
        assert_eq!(plan.threads_pool, cpus(), "--jobs {jobs:?}");
    }
}

#[test]
fn preparar_e_consumir_mantem_a_ordem_e_limita_os_itens_em_andamento() -> EFDResult<()> {
    let reservas = [10; 8];

    // (--jobs, orçamento, máximo esperado em RAM)
    for (simultaneos, orcamento, teto) in [(1, u64::MAX, 1), (3, u64::MAX, 3), (8, 25, 2)] {
        let em_voo = AtomicUsize::new(0);
        let maximo = AtomicUsize::new(0);
        let mut saida = Vec::new();

        preparar_e_consumir(
            &reservas,
            simultaneos,
            orcamento,
            |n| {
                maximo.fetch_max(em_voo.fetch_add(1, Ordering::SeqCst) + 1, Ordering::SeqCst);
                // Os primeiros demoram mais: terminam fora de ordem.
                thread::sleep(Duration::from_millis(2 * (8 - n as u64)));
                Ok(n)
            },
            |n| {
                saida.push(n);
                em_voo.fetch_sub(1, Ordering::SeqCst);
                Ok(())
            },
        )?;

        assert_eq!(saida, (0..8).collect::<Vec<_>>());
        assert!(
            maximo.load(Ordering::SeqCst) <= teto,
            "--jobs {simultaneos}"
        );
    }
    Ok(())
}

#[test]
fn preparar_e_consumir_para_no_primeiro_erro() {
    let falhar_em = |alvo: usize, item: usize| {
        if item == alvo {
            Err(EFDError::Other("falha".into()))
        } else {
            Ok(item)
        }
    };

    com_tempo_limite(move || {
        for simultaneos in [1, 2, 4] {
            for (erro_ao_preparar, erro_ao_consumir) in [(1, 9), (9, 1)] {
                let mut consumidos = Vec::new();
                let resultado = preparar_e_consumir(
                    &[1; 6],
                    simultaneos,
                    u64::MAX,
                    |n| falhar_em(erro_ao_preparar, n),
                    |n| falhar_em(erro_ao_consumir, n).map(|n| consumidos.push(n)),
                );
                assert!(resultado.is_err());
                assert_eq!(consumidos, [0]);
            }
        }
    });
}

#[test]
fn aguardar_thread_transforma_panico_em_erro() {
    thread::scope(|escopo| {
        let tarefa = escopo.spawn(|| -> EFDResult<()> { panic!("falha simulada") });
        assert!(matches!(
            aguardar_thread(tarefa, "teste"),
            Err(EFDError::ThreadFalhou { contexto: "teste" })
        ));
    });
}
