//! CSV de detalhe.

use std::{
    fs::File,
    io::{BufWriter, Write},
    path::Path,
};

use rayon::prelude::*;

use crate::{
    BUFFER_CAPACITY, DELIMITER_CHAR, DocsFiscais, EFDError, EFDResult, ExcelExtension, ResultExt,
};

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

pub fn write_csv(path_csv: &Path, data: &[DocsFiscais]) -> EFDResult<()> {
    let mut csv = EscritorCsv::criar(path_csv)?;
    csv.escrever(data)?;
    csv.concluir()
}
