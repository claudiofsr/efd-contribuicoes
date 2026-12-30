//! Formato e E/S dos temporários de cada arquivo.
//!
//! `.agg`: linha 1 = cabeçalho JSON (curto); linha 2 = corpo JSON.
//! `.docs`: linhas de detalhe em lotes `borsh`, lidas um lote por vez.

use std::{
    collections::HashMap,
    fs::{self, File},
    io::{self, BufRead, BufReader, BufWriter, Write},
    path::{Path, PathBuf},
};

use borsh::BorshDeserialize;
use serde::{Deserialize, Serialize};

use crate::{
    DocsFiscais,
    structures::{
        analise_dos_creditos::{AcumuladoNatureza, Chaves, Rateio, Valores},
        consolidacao_cst::{Keys, Values},
    },
};

/// Linhas de detalhe por lote: limita a RAM da gravação.
pub(super) const LINHAS_POR_LOTE: usize = 65_536;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub(super) struct CabecalhoShard {
    pub(super) cnpj_base: String,
    pub(super) ano: i32,
    pub(super) mes: u32,
    /// Nº de documentos fiscais extraídos ANTES do filtro de saída (0 = ignorado).
    pub(super) documentos: usize,
    /// Nº de documentos que sobrevivem ao filtro de saída (linhas de detalhe).
    pub(super) selecionados: usize,
}

#[derive(Debug, Serialize, Deserialize)]
pub(super) struct CorpoShard {
    pub(super) arquivo: String,
    pub(super) mensagens: String,
    pub(super) cst: Vec<(Keys, Values)>,
    pub(super) nat: NatShard,
}

#[derive(Debug, Default, Serialize, Deserialize)]
pub(super) struct NatShard {
    base: Vec<(Chaves, Valores)>,
    rateio: Vec<(Chaves, Rateio)>,
    ajustes: Vec<(Chaves, Valores)>,
    descontos: Vec<(Chaves, Valores)>,
}

/// Coleta o acumulador em ordem determinística de chave: o `.agg` precisa ser
/// byte a byte estável entre execuções, para auditoria por b3sum.
pub(super) fn ordenar_por_chave<K: Ord, V>(mapa: HashMap<K, V>) -> Vec<(K, V)> {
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

fn invalid_data<E: std::error::Error + Send + Sync + 'static>(e: E) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, e)
}

fn com_caminho(e: io::Error, path: &Path) -> io::Error {
    io::Error::new(e.kind(), format!("{}: {e}", path.display()))
}

/// Nome-base estável do checkpoint: `<nome do arquivo>-<8 hex do hash do caminho>`.
pub(super) fn nome_base(arquivo: &Path) -> String {
    let stem = arquivo
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| "efd".to_string());
    let hash = blake3::hash(arquivo.to_string_lossy().as_bytes()).to_hex();
    format!("{stem}-{}", &hash.as_str()[..8])
}

pub(super) struct CaminhosShard {
    pub(super) agg: PathBuf,
    pub(super) xlsx: PathBuf,
    pub(super) docs: PathBuf,
}

pub(super) fn caminhos_do_shard(spill_dir: &Path, arquivo: &Path) -> CaminhosShard {
    let base = nome_base(arquivo);
    CaminhosShard {
        agg: spill_dir.join(format!("{base}.agg")),
        xlsx: spill_dir.join(format!("{base}.xlsx")),
        docs: spill_dir.join(format!("{base}.docs")),
    }
}

pub(super) fn ler_cabecalho(path: &Path) -> Option<CabecalhoShard> {
    let file = File::open(path).ok()?;
    let mut linha = String::new();
    BufReader::new(file).read_line(&mut linha).ok()?;
    serde_json::from_str(linha.trim_end()).ok()
}

pub(super) fn ler_corpo(path: &Path) -> io::Result<CorpoShard> {
    let file = File::open(path).map_err(|e| com_caminho(e, path))?;
    let mut leitor = BufReader::new(file);
    let mut cabecalho = String::new();
    leitor.read_line(&mut cabecalho)?;
    serde_json::from_reader(leitor).map_err(|e| com_caminho(invalid_data(e), path))
}

/// Escrita atômica: grava em `.tmp` e renomeia (o `.agg` é o marcador de "concluído").
pub(super) fn gravar_shard(
    path: &Path,
    cab: &CabecalhoShard,
    corpo: &CorpoShard,
) -> io::Result<()> {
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

/// Grava as linhas de detalhe em lotes (ver [`LeitorDocs`]).
pub(super) fn gravar_docs(path: &Path, docs: &[DocsFiscais]) -> io::Result<()> {
    let arquivo = File::create(path).map_err(|e| com_caminho(e, path))?;
    let mut saida = BufWriter::new(arquivo);
    for lote in docs.chunks(LINHAS_POR_LOTE) {
        borsh::to_writer(&mut saida, lote)?;
    }
    saida.flush()
}

/// Devolve, na ordem de gravação, os lotes de um `.docs`.
pub(super) struct LeitorDocs {
    entrada: BufReader<File>,
}

impl LeitorDocs {
    pub(super) fn abrir(path: &Path) -> io::Result<Self> {
        let arquivo = File::open(path).map_err(|e| com_caminho(e, path))?;
        Ok(Self {
            entrada: BufReader::new(arquivo),
        })
    }
}

impl Iterator for LeitorDocs {
    type Item = io::Result<Vec<DocsFiscais>>;

    fn next(&mut self) -> Option<Self::Item> {
        match self.entrada.fill_buf() {
            Ok([]) => None,
            Ok(_) => Some(Vec::deserialize_reader(&mut self.entrada)),
            Err(erro) => Some(Err(erro)),
        }
    }
}

pub(super) fn limpar_spill(dir: &Path) -> io::Result<()> {
    remover_por_extensao(dir, &["agg", "xlsx", "docs", "tmp"])
}

/// Os `.docs` já gravados nas saídas só ocupam disco.
pub(super) fn remover_docs(dir: &Path) -> io::Result<()> {
    remover_por_extensao(dir, &["docs"])
}

fn remover_por_extensao(dir: &Path, extensoes: &[&str]) -> io::Result<()> {
    for entrada in fs::read_dir(dir)? {
        let path = entrada?.path();
        let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("");
        if path.is_file() && extensoes.contains(&ext) {
            fs::remove_file(path)?;
        }
    }
    Ok(())
}
