//! Regra 14 do AGENTS.md: a direção das dependências e o `//!` de cada arquivo.

use std::{
    collections::{BTreeSet, HashMap},
    fs,
    path::{Path, PathBuf},
};

use regex::Regex;

/// Camada de cada pasta (ou arquivo) de `src/`: só se usa a própria ou uma anterior.
const CAMADAS: [(&str, u8); 10] = [
    ("comum", 0),
    ("erros", 0),
    ("fiscal", 0),
    ("configurar", 1),
    ("paralelizar", 2),
    ("ler", 3),
    ("extrair", 4),
    ("consolidar", 5),
    ("exportar", 6),
    ("executar", 7),
];

struct Fonte {
    nome: String,
    pasta: String,
    texto: String,
}

fn listar(dir: &Path, arquivos: &mut Vec<PathBuf>) -> std::io::Result<()> {
    for entrada in fs::read_dir(dir)? {
        let caminho = entrada?.path();
        if caminho.is_dir() && !caminho.ends_with("tests") {
            listar(&caminho, arquivos)?;
        } else if caminho.extension().is_some_and(|e| e == "rs") {
            arquivos.push(caminho);
        }
    }
    Ok(())
}

fn fontes() -> Result<Vec<Fonte>, Box<dyn std::error::Error>> {
    let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut arquivos = Vec::new();
    listar(&src, &mut arquivos)?;

    arquivos
        .into_iter()
        .map(|caminho| {
            let relativo = caminho.strip_prefix(&src)?.to_string_lossy().into_owned();
            let pasta = relativo.split(['/', '\\', '.']).next().unwrap_or_default();
            Ok(Fonte {
                pasta: pasta.to_string(),
                texto: fs::read_to_string(&caminho)?,
                nome: relativo,
            })
        })
        .collect()
}

fn camada(pasta: &str) -> Option<u8> {
    CAMADAS.iter().find(|(nome, _)| *nome == pasta).map(|c| c.1)
}

/// Um nome público definido em uma só camada não pode aparecer numa camada anterior.
/// Comentários, textos e o que vem depois do primeiro `#[cfg(test)]` são ignorados.
#[test]
fn cada_etapa_usa_somente_as_anteriores() -> Result<(), Box<dyn std::error::Error>> {
    let ignorar = Regex::new(
        r##"//[^\n]*|/\*[\s\S]*?\*/|r#"[\s\S]*?"#|"(?:\\[\s\S]|[^"\\])*"|'(?:\\.|[^'\\\n])'"##,
    )?;
    let definicao = Regex::new(
        r"(?m)^(?:pub(?:\(crate\))? (?:const fn|fn|struct|enum|trait|const|static|type)|macro_rules!) +([A-Za-z_]\w*)",
    )?;
    let palavra = Regex::new(r"\b[A-Za-z_]\w*\b")?;

    let codigo: Vec<(Fonte, String)> = fontes()?
        .into_iter()
        .filter(|f| camada(&f.pasta).is_some())
        .map(|f| {
            let producao = f.texto.split("#[cfg(test)]").next().unwrap_or_default();
            let limpo = ignorar.replace_all(producao, " ").into_owned();
            (f, limpo)
        })
        .collect();

    let mut donos: HashMap<&str, BTreeSet<&str>> = HashMap::new();
    for (fonte, limpo) in &codigo {
        for (_, [nome]) in definicao.captures_iter(limpo).map(|c| c.extract()) {
            donos.entry(nome).or_default().insert(&fonte.pasta);
        }
    }

    let mut violacoes = BTreeSet::new();
    for (fonte, limpo) in &codigo {
        for nome in palavra.find_iter(limpo).map(|m| m.as_str()) {
            let Some(pastas) = donos.get(nome).filter(|p| p.len() == 1) else {
                continue;
            };
            if let Some(dona) = pastas.first()
                && camada(dona) > camada(&fonte.pasta)
            {
                violacoes.insert(format!("{} usa `{nome}` de {dona}/", fonte.nome));
            }
        }
    }

    assert!(violacoes.is_empty(), "{violacoes:#?}");
    Ok(())
}

#[test]
fn cada_arquivo_diz_o_que_faz() -> Result<(), Box<dyn std::error::Error>> {
    let sem_descricao: Vec<String> = fontes()?
        .into_iter()
        .filter(|f| !f.nome.contains("blocos"))
        .filter(|f| !f.texto.starts_with("//!") && !f.texto.starts_with("/*!"))
        .map(|f| f.nome)
        .collect();

    assert!(sem_descricao.is_empty(), "sem `//!`: {sem_descricao:#?}");
    Ok(())
}
