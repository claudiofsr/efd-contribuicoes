//! `scripts/comparar-arquivos.py`: ignora os metadados e acusa o conteúdo diferente.

use std::{path::Path, process::Command};

use rust_xlsxwriter::{DocProperties, ExcelDateTime, Workbook, XlsxError};

fn planilha(path: &Path, texto: &str, ano: u16) -> Result<(), XlsxError> {
    let mut workbook = Workbook::new();
    let data = ExcelDateTime::from_ymd(ano, 1, 1)?;
    workbook.set_properties(&DocProperties::new().set_creation_datetime(&data));
    workbook.add_worksheet().write(0, 0, texto)?;
    workbook.save(path)
}

fn comparar(a: &Path, b: &Path) -> Option<i32> {
    let script = concat!(env!("CARGO_MANIFEST_DIR"), "/scripts/comparar-arquivos.py");
    // Sem `python3` instalado não há o que testar.
    let saida = Command::new("python3")
        .arg(script)
        .args([a, b])
        .output()
        .ok()?;
    saida.status.code()
}

#[test]
fn comparar_arquivos_ignora_metadados_e_acusa_diferencas() -> Result<(), Box<dyn std::error::Error>>
{
    let dir = tempfile::tempdir()?;
    let [base, outra_data, outro_texto, ausente] =
        ["a.xlsx", "b.xlsx", "c.xlsx", "x.xlsx"].map(|nome| dir.path().join(nome));
    planilha(&base, "fictício", 2020)?;
    planilha(&outra_data, "fictício", 2025)?;
    planilha(&outro_texto, "diferente", 2020)?;

    let Some(iguais) = comparar(&base, &outra_data) else {
        return Ok(());
    };
    assert_eq!(iguais, 0);
    assert_eq!(comparar(&base, &outro_texto), Some(1));
    assert_eq!(comparar(&base, &ausente), Some(2));
    Ok(())
}
