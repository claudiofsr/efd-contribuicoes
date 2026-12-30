//! RAM do sistema e planejamento ótimo de paralelismo (máx. 90% da RAM disponível).
//!
//! Toda a dependência de `sysinfo` e a decisão unificada de quantos arquivos EFD
//! processar em paralelo ficam centralizadas neste arquivo (Deep DRY).
//!
//! Política de RAM:
//! * cada arquivo EFD reserva seu pico estimado (`estimar_ram`) antes de ser admitido;
//!   as reservas em voo somadas à RAM retida pelos já analisados respeitam o orçamento;
//! * com vários arquivos, o maior é analisado sozinho e o seu consumo medido calibra
//!   as estimativas dos demais, ponderadas pela composição de blocos;
//! * o orçamento é `FRACAO_MAX_RAM_DISPONIVEL` da RAM disponível no início;
//! * como segunda defesa, nada é admitido enquanto a RAM livre estiver sob pressão.

use std::{
    fs::{self, File},
    io::{BufRead, BufReader},
    path::{Path, PathBuf},
    sync::{
        Condvar, Mutex, MutexGuard,
        atomic::{AtomicUsize, Ordering},
    },
    thread,
    time::Duration,
};

use rayon::prelude::*;
use sysinfo::System;

use crate::{AppConfig, EFDError, EFDResult};

pub(crate) const KIB: u64 = 1024;
pub(crate) const MIB: u64 = 1024 * KIB;
pub(crate) const GIB: u64 = 1024 * MIB;

/// Fração máxima da RAM disponível que pode ser utilizada (90%).
///
/// Única autoridade de limite de RAM do projeto. A reserva implícita é
/// `total × (1 − FRACAO_MAX_RAM_DISPONIVEL)` (10% da RAM total).
pub const FRACAO_MAX_RAM_DISPONIVEL: f64 = 0.90;

/// Pico de RAM por byte de EFD, medido em arquivos fictícios (registros C, D, F e M).
const RAM_POR_BYTE_EFD: u64 = 24;

/// Idem, quando cada arquivo também gera o seu Excel (`--xlsx-mensal`).
const RAM_POR_BYTE_EFD_COM_XLSX: u64 = 30;

/// Parcela fixa de RAM por arquivo (buffers de leitura, escrita e tabelas do Bloco 0).
const RAM_FIXA_POR_ARQUIVO: u64 = 128 * MIB;

/// Margem de segurança aplicada ao consumo medido na calibração.
const MARGEM_DE_CALIBRACAO: f64 = 1.2;

/// Abaixo deste volume a medição é dominada por ruído e não calibra.
const MIN_BYTES_CALIBRACAO: u64 = 64 * MIB;

/// Teto da retenção por byte ponderado no modo padrão. A RAM residente medida
/// inclui o que o alocador ainda não devolveu; com os documentos de 8 meses
/// reais o pico total ficou em 3,3 vezes o tamanho dos arquivos.
const RETIDO_MAXIMO_POR_BYTE: u64 = 4;

/// Usado quando a RAM não pode ser detectada (conservador).
const RAM_SEM_DETECCAO: u64 = GIB;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RamDoSistema {
    /// RAM total (limitada pelo cgroup, se houver), em bytes.
    pub total: u64,
    /// RAM disponível agora (inclui cache reclamável), em bytes.
    pub disponivel: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PlanejamentoParalelo {
    /// Threads do pool Rayon (CPU / `--jobs`), usadas internamente por cada arquivo.
    pub threads_pool: usize,
    /// Nº máximo de arquivos EFD analisados ao mesmo tempo (teto CPU/`--jobs`).
    /// A admissão efetiva ainda obedece às reservas de RAM.
    pub arquivos_simultaneos: usize,
    /// Teto, em bytes, para a soma das reservas de RAM dos arquivos em voo.
    pub orcamento_ram: u64,
    /// Fator de estimativa do pico de RAM por byte de EFD.
    pub ram_por_byte: u64,
    /// Teto da RAM que cada arquivo analisado mantém, por byte ponderado
    /// (zero quando nada é mantido: `--stream` e `--keys`).
    pub retido_maximo: u64,
}

pub(crate) fn formatar_bytes(bytes: u64) -> String {
    if bytes >= GIB {
        format!("{:.2} GiB", bytes as f64 / GIB as f64)
    } else if bytes >= MIB {
        format!("{:.2} MiB", bytes as f64 / MIB as f64)
    } else if bytes >= KIB {
        format!("{:.1} KiB", bytes as f64 / KIB as f64)
    } else {
        format!("{bytes} B")
    }
}

/// Lê a RAM do sistema. Em Linux dentro de contêiner (cgroup), respeita o limite do cgroup.
pub fn ram_do_sistema() -> Option<RamDoSistema> {
    let mut sistema = System::new().ok()?;
    sistema.refresh_memory();
    let mut total = sistema.total_memory();
    let mut disponivel = sistema.available_memory();

    // `cgroup_limits` só existe em Linux (retorna None nos demais sistemas).
    if let Some(cgroup) = sistema.cgroup_limits()
        && cgroup.total_memory > 0
    {
        total = total.min(cgroup.total_memory);
        disponivel = disponivel.min(cgroup.free_memory);
    }

    disponivel = disponivel.min(total);
    (total > 0).then_some(RamDoSistema { total, disponivel })
}

/// Orçamento bruto de RAM disponível em bytes. Não eleva uma disponibilidade
/// baixa para 1 GiB: o planejamento posterior deve trabalhar com o limite real.
fn orcamento_bruto(ram: Option<RamDoSistema>) -> u64 {
    ram.map_or(RAM_SEM_DETECCAO, |memoria| {
        memoria.disponivel.min(memoria.total)
    })
}

/// Orçamento de RAM disponível detectada pelo sistema, em bytes
/// (ou 1 GiB conservador se a detecção falhar).
pub fn orcamento_de_ram() -> u64 {
    match ram_do_sistema() {
        Some(ram) => orcamento_bruto(Some(ram)),
        None => {
            log::warn!(
                "Não foi possível detectar a RAM do sistema: usando {} GiB.",
                RAM_SEM_DETECCAO / GIB
            );
            orcamento_bruto(None)
        }
    }
}

/// Limite máximo utilizável de RAM em bytes: 90% da RAM disponível.
pub fn orcamento_utilizavel(config: &AppConfig) -> u64 {
    limitar_ram(config.max_ram_bytes)
}

/// Teto de 90% aplicado a um orçamento de RAM em bytes.
fn limitar_ram(bytes: u64) -> u64 {
    (bytes as f64 * FRACAO_MAX_RAM_DISPONIVEL).floor() as u64
}

/// Sob pressão quando a RAM disponível cai abaixo da reserva implícita:
/// `total × (1 − FRACAO_MAX_RAM_DISPONIVEL)`.
///
/// Única regra de pressão; não há piso absoluto adicional.
pub(crate) fn sob_pressao_ram() -> bool {
    match ram_do_sistema() {
        Some(ram) if ram.total > 0 => {
            let reserva = ((ram.total as f64) * (1.0 - FRACAO_MAX_RAM_DISPONIVEL)).ceil() as u64;
            ram.disponivel < reserva
        }
        // Sem detecção: não bloqueia por RAM (o teto de arquivos simultâneos
        // continua limitado por CPU/`--jobs`).
        _ => false,
    }
}

struct EstadoAdmissao {
    em_voo: usize,
    reservado: u64,
    /// RAM que os arquivos já analisados continuam ocupando.
    retido: u64,
    abortar: bool,
}

/// Portão de admissão por RAM: serializa a checagem do orçamento com a reserva
/// (evita corrida TOCTOU) e acorda threads em espera imediatamente ao concluir
/// um arquivo ou abortar por erro.
struct PortaoRam {
    orcamento: u64,
    estado: Mutex<EstadoAdmissao>,
    condvar: Condvar,
}

struct GuardaEmVoo<'a> {
    portao: &'a PortaoRam,
    reserva: u64,
}

impl Drop for GuardaEmVoo<'_> {
    fn drop(&mut self) {
        let mut estado = self.portao.travar();
        estado.em_voo = estado.em_voo.saturating_sub(1);
        estado.reservado = estado.reservado.saturating_sub(self.reserva);
        self.portao.condvar.notify_all();
    }
}

impl PortaoRam {
    fn new(orcamento: u64) -> Self {
        Self {
            orcamento,
            estado: Mutex::new(EstadoAdmissao {
                em_voo: 0,
                reservado: 0,
                retido: 0,
                abortar: false,
            }),
            condvar: Condvar::new(),
        }
    }

    fn travar(&self) -> MutexGuard<'_, EstadoAdmissao> {
        self.estado
            .lock()
            .expect("mutex de admissão não deve ser envenenado")
    }

    fn reter(&self, bytes: u64) {
        let mut estado = self.travar();
        estado.retido = estado.retido.saturating_add(bytes);
    }

    fn esta_abortado(&self) -> bool {
        self.travar().abortar
    }

    fn abortar(&self) {
        self.travar().abortar = true;
        self.condvar.notify_all();
    }

    /// Aguarda até que `reserva` caiba no orçamento e não haja pressão de RAM.
    /// Sem arquivos em voo admite sempre (progresso garantido).
    ///
    /// A checagem de pressão lê `/proc` (I/O) e por isso roda FORA do mutex,
    /// evitando serializar as threads em espera em acesso a disco. O orçamento
    /// segue sendo validado sob a trava, com reavaliação a cada despertar do
    /// `Condvar`; a leitura de `em_voo` é apenas um snapshot para decidir se a
    /// checagem de pressão é necessária.
    fn tentar_admitir(&self, reserva: u64) -> Option<GuardaEmVoo<'_>> {
        loop {
            // Snapshot barato do estado, sem I/O.
            let em_voo = {
                let estado = self.travar();
                if estado.abortar {
                    return None;
                }
                estado.em_voo
            };

            // I/O de pressão fora do mutex; só com arquivos em voo
            // (sem arquivos em voo o progresso é garantido, como antes).
            if em_voo > 0 && sob_pressao_ram() {
                std::thread::sleep(Duration::from_millis(200));
                continue;
            }

            let mut estado = self.travar();
            if estado.abortar {
                return None;
            }
            if estado.em_voo > 0
                && estado
                    .reservado
                    .saturating_add(estado.retido)
                    .saturating_add(reserva)
                    > self.orcamento
            {
                let (guard, _) = self
                    .condvar
                    .wait_timeout(estado, Duration::from_millis(200))
                    .expect("mutex de admissão não deve ser envenenado");
                estado = guard;
                continue;
            }

            estado.em_voo += 1;
            estado.reservado = estado.reservado.saturating_add(reserva);
            log::debug!(
                "Análise admitida: reserva {}; em análise {} ({}); retido {}.",
                formatar_bytes(reserva),
                estado.em_voo,
                formatar_bytes(estado.reservado),
                formatar_bytes(estado.retido),
            );
            return Some(GuardaEmVoo {
                portao: self,
                reserva,
            });
        }
    }
}

/// Pico de RAM estimado para analisar um arquivo EFD.
fn estimar_ram(path: &Path, ram_por_byte: u64) -> u64 {
    tamanho_do_arquivo(path)
        .saturating_mul(ram_por_byte)
        .saturating_add(RAM_FIXA_POR_ARQUIVO)
}

/// Consumo relativo de RAM por byte de cada bloco, em décimos (bloco C = 10),
/// medido com arquivos fictícios. Os blocos A, I e P não têm medição própria.
fn peso_do_bloco(bloco: u8) -> u64 {
    match bloco {
        b'A' | b'D' | b'I' | b'P' => 16,
        b'F' => 23,
        b'M' => 36,
        _ => 10,
    }
}

/// Tamanho do arquivo ponderado pelo bloco de cada linha, até o registro `|9999|`.
fn bytes_ponderados(path: &Path) -> std::io::Result<u64> {
    let mut leitor = BufReader::with_capacity(1 << 20, File::open(path)?);
    let mut linha = Vec::new();
    let mut total = 0u64;

    while leitor.read_until(b'\n', &mut linha)? > 0 {
        let peso = linha.get(1).map_or(10, |&bloco| peso_do_bloco(bloco));
        total = total.saturating_add(linha.len() as u64 * peso / 10);
        if linha.starts_with(b"|9999|") {
            break;
        }
        linha.clear();
    }
    Ok(total)
}

/// RAM do processo, em bytes.
#[derive(Debug, Clone, Copy)]
struct RamDoProcesso {
    atual: u64,
    pico: u64,
}

/// Lê `VmRSS` e `VmHWM` (somente Linux; `None` mantém o fator fixo).
fn ram_do_processo() -> Option<RamDoProcesso> {
    let status = fs::read_to_string("/proc/self/status").ok()?;
    let campo = |nome: &str| {
        let linha = status.lines().find_map(|l| l.strip_prefix(nome))?;
        let kib: u64 = linha.split_whitespace().next()?.parse().ok()?;
        Some(kib * KIB)
    };
    Some(RamDoProcesso {
        atual: campo("VmRSS:")?,
        pico: campo("VmHWM:")?,
    })
}

/// Consumo por byte ponderado, medido no arquivo de calibração.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Calibracao {
    pico_por_byte: f64,
    retido_por_byte: f64,
}

impl Calibracao {
    /// `antes` e `depois` são a RAM atual em torno da análise; `pico`, o máximo.
    fn medir(antes: u64, pico: u64, depois: u64, ponderado: u64) -> Option<Self> {
        if ponderado < MIN_BYTES_CALIBRACAO || pico <= antes {
            return None;
        }
        let por_byte = |bytes: u64| {
            bytes.saturating_sub(antes) as f64 / ponderado as f64 * MARGEM_DE_CALIBRACAO
        };
        Some(Self {
            pico_por_byte: por_byte(pico),
            retido_por_byte: por_byte(depois),
        })
    }
}

fn proporcional(bytes: u64, fator: f64) -> u64 {
    (bytes as f64 * fator).ceil() as u64
}

/// Se o modo `--stream` pode preparar um arquivo enquanto grava outro: os dois
/// maiores precisam caber juntos no orçamento, com `--jobs` maior que 1.
pub(crate) fn cabem_dois_arquivos(estimativas: &[u64], planejamento: PlanejamentoParalelo) -> bool {
    let mut estimativas = estimativas.to_vec();
    estimativas.sort_unstable_by(|a, b| b.cmp(a));

    planejamento.arquivos_simultaneos > 1
        && estimativas
            .iter()
            .take(2)
            .fold(0u64, |soma, e| soma.saturating_add(*e))
            <= planejamento.orcamento_ram
        && !sob_pressao_ram()
}

pub(crate) fn tamanho_do_arquivo(path: &Path) -> u64 {
    fs::metadata(path).map(|m| m.len()).unwrap_or(0)
}

/// Decide o nº de threads do pool Rayon e o teto de arquivos simultâneos.
///
/// O teto de arquivos é `min(n_arquivos, threads_pool)` — limitado por CPU/`--jobs`.
/// A admissão efetiva em tempo de execução ainda respeita as reservas de RAM.
pub fn planejar_paralelismo(config: &AppConfig, files: &[PathBuf]) -> PlanejamentoParalelo {
    let threads_pool = config
        .jobs
        .unwrap_or_else(|| thread::available_parallelism().map_or(1, |n| n.get()))
        .max(1);

    let arquivos_simultaneos = files.len().min(threads_pool).max(1);

    if let Some(ram) = ram_do_sistema() {
        log::debug!(
            "RAM: total {}, disponível {}; reserva implícita {} (1 − {:.0}%). \
             Paralelismo: {} arquivo(s) simultâneo(s) (teto CPU/jobs), {} threads Rayon.",
            formatar_bytes(ram.total),
            formatar_bytes(ram.disponivel),
            formatar_bytes(((ram.total as f64) * (1.0 - FRACAO_MAX_RAM_DISPONIVEL)).ceil() as u64),
            FRACAO_MAX_RAM_DISPONIVEL * 100.0,
            arquivos_simultaneos,
            threads_pool
        );
    } else {
        log::debug!(
            "Paralelismo: {} arquivo(s) simultâneo(s), {} threads Rayon \
             (RAM não detectada; admissão sem bloqueio por pressão).",
            arquivos_simultaneos,
            threads_pool
        );
    }

    let orcamento_ram = orcamento_utilizavel(config);
    let ram_por_byte = if config.stream && config.xlsx_mensal {
        RAM_POR_BYTE_EFD_COM_XLSX
    } else {
        RAM_POR_BYTE_EFD
    };

    if let Some(maior) = files.iter().map(|f| estimar_ram(f, ram_por_byte)).max()
        && maior > orcamento_ram
    {
        log::warn!(
            "O maior arquivo pode exigir {} de RAM (orçamento: {}); ele será analisado sozinho.",
            formatar_bytes(maior),
            formatar_bytes(orcamento_ram)
        );
    }

    PlanejamentoParalelo {
        threads_pool,
        arquivos_simultaneos,
        orcamento_ram,
        ram_por_byte,
        retido_maximo: if config.stream || config.keys {
            0
        } else {
            RETIDO_MAXIMO_POR_BYTE
        },
    }
}

/// Cria um pool Rayon nomeado e limitado a `threads` workers.
pub fn criar_pool_rayon(threads: usize, contexto: &str) -> EFDResult<rayon::ThreadPool> {
    let threads = threads.max(1);
    rayon::ThreadPoolBuilder::new()
        .num_threads(threads)
        .build()
        .map_err(|erro| {
            EFDError::Other(format!(
                "não foi possível criar pool {contexto} ({threads} workers): {erro}"
            ))
        })
}

/// Resultados na ordem original dos arquivos e o pico de RAM estimado de cada um.
pub struct Processados<T> {
    pub resultados: Vec<T>,
    pub estimativas: Vec<u64>,
}

/// Processa `files` em paralelo conforme o `planejamento`, agendando os maiores
/// primeiro (LPT).
///
/// Cada arquivo só é admitido quando o seu pico estimado cabe no orçamento ainda
/// livre. Com zero arquivos em voo a admissão é imediata. Com mais de um worker,
/// o primeiro (o maior) é analisado sozinho e calibra as estimativas dos demais.
pub fn processar_arquivos_em_paralelo<T, F>(
    files: &[PathBuf],
    pool: &rayon::ThreadPool,
    planejamento: PlanejamentoParalelo,
    operacao: F,
) -> EFDResult<Processados<T>>
where
    T: Send,
    F: Fn(usize, &Path) -> EFDResult<T> + Sync,
{
    let tamanhos: Vec<u64> = files.iter().map(|f| tamanho_do_arquivo(f)).collect();
    let mut ordem: Vec<usize> = (0..files.len()).collect();
    ordem.sort_unstable_by(|&a, &b| tamanhos[b].cmp(&tamanhos[a]).then_with(|| a.cmp(&b)));

    let mut estimativas: Vec<u64> = files
        .iter()
        .map(|f| estimar_ram(f, planejamento.ram_por_byte))
        .collect();

    let analisar = |idx: usize| -> EFDResult<T> { pool.install(|| operacao(idx, &files[idx])) };

    let mut slots: Vec<Option<T>> = (0..files.len()).map(|_| None).collect();
    let workers_arquivo = planejamento.arquivos_simultaneos.min(files.len()).max(1);

    if workers_arquivo == 1 {
        for idx in ordem {
            slots[idx] = Some(analisar(idx)?);
        }
    } else {
        // Calibração: o maior arquivo, sozinho.
        let primeiro = ordem.remove(0);
        let ponderados: Vec<u64> = pool.install(|| {
            files
                .par_iter()
                .zip(&tamanhos)
                .map(|(f, &tamanho)| bytes_ponderados(f).unwrap_or(tamanho))
                .collect()
        });
        let antes = ram_do_processo();
        slots[primeiro] = Some(analisar(primeiro)?);

        let calibracao = antes.zip(ram_do_processo()).and_then(|(antes, depois)| {
            Calibracao::medir(antes.atual, depois.pico, depois.atual, ponderados[primeiro])
        });
        let mut retidos = vec![0; files.len()];
        match calibracao {
            Some(c) => {
                log::debug!(
                    "Calibração: pico de {:.1} e retenção de {:.1} por byte ponderado \
                     (margem de {MARGEM_DE_CALIBRACAO}).",
                    c.pico_por_byte,
                    c.retido_por_byte.min(planejamento.retido_maximo as f64)
                );
                for (idx, &ponderado) in ponderados.iter().enumerate() {
                    estimativas[idx] = proporcional(ponderado, c.pico_por_byte)
                        .saturating_add(RAM_FIXA_POR_ARQUIVO);
                    retidos[idx] = proporcional(
                        ponderado,
                        c.retido_por_byte.min(planejamento.retido_maximo as f64),
                    );
                }
            }
            None => log::debug!(
                "Sem calibração: mantido o fator fixo de {} por byte.",
                planejamento.ram_por_byte
            ),
        }

        let portao = PortaoRam::new(planejamento.orcamento_ram);
        portao.reter(retidos[primeiro]);
        let compartilhados = Mutex::new(slots);
        let proximo = AtomicUsize::new(0);
        let primeiro_erro: Mutex<Option<EFDError>> = Mutex::new(None);

        thread::scope(|scope| {
            for _ in 0..workers_arquivo {
                scope.spawn(|| {
                    while !portao.esta_abortado() {
                        let pos = proximo.fetch_add(1, Ordering::Relaxed);
                        let Some(&idx) = ordem.get(pos) else {
                            break;
                        };
                        let Some(em_voo) = portao.tentar_admitir(estimativas[idx]) else {
                            break;
                        };
                        let resultado = analisar(idx);
                        if resultado.is_ok() {
                            portao.reter(retidos[idx]);
                        }
                        drop(em_voo);
                        match resultado {
                            Ok(valor) => {
                                compartilhados
                                    .lock()
                                    .expect("mutex de slots não deve ser envenenado")[idx] =
                                    Some(valor);
                            }
                            Err(erro) => {
                                portao.abortar();
                                primeiro_erro
                                    .lock()
                                    .expect("mutex de erro não deve ser envenenado")
                                    .get_or_insert(erro);
                                break;
                            }
                        }
                    }
                });
            }
        });

        if let Some(erro) = primeiro_erro
            .into_inner()
            .expect("mutex de erro não deve ser envenenado")
        {
            return Err(erro);
        }
        slots = compartilhados
            .into_inner()
            .expect("mutex de slots não deve ser envenenado");
    }

    Ok(Processados {
        resultados: slots.into_iter().flatten().collect(),
        estimativas,
    })
}

#[cfg(test)]
#[path = "tests/sysmem_tests.rs"]
mod sysmem_tests;
