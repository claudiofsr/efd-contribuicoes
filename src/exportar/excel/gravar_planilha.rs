//! # Módulo de Geração de Planilhas Excel
//!
//! Orquestra a exportação das abas para XLSX conforme a estratégia de memória,
//! delegando larguras para [`auto_fit`] (antes da escrita das linhas) e o
//! bloqueio de transbordamento visual para [`overflow_guard`].

use std::{
    fs::{self, File},
    io::{BufReader, BufWriter, Read, Write},
    path::{Path, PathBuf},
    sync::Arc,
};

use claudiofsr_lib::get_style;
use indicatif::{MultiProgress, ProgressBar};
use rayon::prelude::*;
use rust_xlsxwriter::{Table, Worksheet, utility::column_number_to_name, workbook::Workbook};
use serde::{Deserialize, Serialize};
use zip::{ZipArchive, ZipWriter, write::SimpleFileOptions};

use super::{
    AllData, ColumnFormat, ExcelExtension, FONT_SIZE, FormatKey, FormatRegistry, HEADER_FONT_SIZE,
    MAX_NUMBER_OF_ROWS, RowGuard, RowStyle, SheetType, auto_fit, get_format_key, get_properties,
    medir_larguras, validar_num_colunas,
};
use crate::ExcelMemoryMode;
use crate::{
    AnaliseDosCreditos, BUFFER_CAPACITY, ConsolidacaoCST, DocsFiscais, EFDError, EFDResult,
    ResultExt,
};

/// Ponto de entrada para gerar a planilha Excel principal.
pub fn write_xlsx(
    path_xlsx: &Path,
    data_efd: &[DocsFiscais],
    data_cst: &[ConsolidacaoCST],
    data_nat: &[AnaliseDosCreditos],
    memory_mode: ExcelMemoryMode,
    dir_temporario: Option<&Path>,
) -> EFDResult<()> {
    let multiprogressbar = MultiProgress::new();
    write_xlsx_com_progresso(
        path_xlsx,
        data_efd,
        data_cst,
        data_nat,
        memory_mode,
        dir_temporario,
        &multiprogressbar,
    )
}

/// Versão interna que reutiliza um `MultiProgress` já existente (ex.: modo `--stream`).
pub(crate) fn write_xlsx_com_progresso(
    path_xlsx: &Path,
    data_efd: &[DocsFiscais],
    data_cst: &[ConsolidacaoCST],
    data_nat: &[AnaliseDosCreditos],
    memory_mode: ExcelMemoryMode,
    dir_temporario: Option<&Path>,
    multiprogressbar: &MultiProgress,
) -> EFDResult<()> {
    let file = File::create(path_xlsx).map_loc(|e| EFDError::InOut {
        source: e,
        path: path_xlsx.to_path_buf(),
    })?;

    let all_data = AllData::new(data_efd, data_cst, data_nat);
    let buffer = BufWriter::with_capacity(BUFFER_CAPACITY, file);
    let mut workbook = novo_workbook(dir_temporario)?;

    let registry = Arc::new(FormatRegistry::new());

    if memory_mode.is_parallel() {
        all_data
            .generate_worksheets_in_parallel(&registry, multiprogressbar)?
            .into_iter()
            .for_each(|worksheet| {
                workbook.push_worksheet(worksheet);
            });
    } else {
        all_data.write_sequentially_to_workbook(
            &mut workbook,
            &registry,
            multiprogressbar,
            memory_mode,
        )?;
    }

    workbook.save_to_writer(buffer)?;
    Ok(())
}

/// Workbook com as propriedades do projeto; sem `dir_temporario`, os arquivos
/// temporários vão para o diretório do sistema.
fn novo_workbook(dir_temporario: Option<&Path>) -> EFDResult<Workbook> {
    let mut workbook = Workbook::new();
    workbook.set_properties(&get_properties()?);
    if let Some(dir) = dir_temporario {
        workbook.set_tempdir(dir)?;
    }
    Ok(workbook)
}

/// Processa uma fatia de dados em abas do Excel em paralelo.
pub fn process_sheet_type<'de, T>(
    lines: &[T],
    sheet_type: SheetType,
    registry: &Arc<FormatRegistry>,
    multiprogressbar: &MultiProgress,
    index: usize,
) -> EFDResult<Vec<Worksheet>>
where
    T: Serialize + Deserialize<'de> + ExcelExtension + Sync + Send,
{
    if lines.is_empty() {
        return Ok(Vec::new());
    }

    let progressbar = multiprogressbar.insert(index, ProgressBar::new(lines.len() as u64));
    progressbar.set_style(get_style(0, 0, 33)?);
    progressbar.set_message(format!("Excel: {}", sheet_type.as_str()));

    let worksheets = lines
        .par_chunks(MAX_NUMBER_OF_ROWS)
        .enumerate()
        .map(|(k, data)| {
            let name = obter_nome_da_aba(sheet_type, k);
            generate_worksheet(data, sheet_type, &name, registry, &progressbar)
        })
        .collect::<EFDResult<Vec<_>>>()?;

    progressbar.finish();
    Ok(worksheets)
}

#[inline]
pub fn obter_nome_da_aba(sheet_type: SheetType, k: usize) -> String {
    if k == 0 {
        sheet_type.as_str().to_string()
    } else {
        format!("{} {}", sheet_type.as_str(), k + 1)
    }
}

fn generate_worksheet<'de, T>(
    lines: &[T],
    sheet_type: SheetType,
    sheet_name: &str,
    registry: &FormatRegistry,
    progressbar: &ProgressBar,
) -> EFDResult<Worksheet>
where
    T: Serialize + Deserialize<'de> + ExcelExtension + Sync,
{
    let mut worksheet = Worksheet::new();
    worksheet.set_name(sheet_name)?;

    populate_worksheet_data(&mut worksheet, lines, sheet_type, registry, progressbar)?;

    Ok(worksheet)
}

/// Cabeçalhos e formatos das colunas de um tipo de aba.
struct Colunas {
    headers: &'static [&'static str],
    num_cols: u16,
    configs: Vec<(u16, FormatKey)>,
    kinds: Vec<ColumnFormat>,
}

impl Colunas {
    fn de<'de, T>(sheet_type: SheetType) -> EFDResult<Self>
    where
        T: Serialize + Deserialize<'de> + ExcelExtension,
    {
        let headers = T::get_headers();
        let num_cols = validar_num_colunas(headers.len())?;
        let configs: Vec<(u16, FormatKey)> = headers
            .iter()
            .enumerate()
            .map(|(i, &name)| (i as u16, get_format_key(name, sheet_type)))
            .collect();
        let kinds = configs
            .iter()
            .map(|&(_, key)| key.coluna_format())
            .collect();

        Ok(Self {
            headers,
            num_cols,
            configs,
            kinds,
        })
    }

    /// Grava uma linha de dados em `row_idx`, com o estilo próprio da linha.
    fn escrever_linha<T>(
        &self,
        worksheet: &mut Worksheet,
        row_idx: u32,
        line: &T,
        registry: &FormatRegistry,
        row_buf: &mut String,
    ) -> EFDResult<()>
    where
        T: Serialize + ExcelExtension,
    {
        let style = line.row_style();

        if !line.escrever_linha_excel(worksheet, row_idx, &self.kinds, row_buf)? {
            worksheet.serialize(&RowGuard::new(line, self.headers, &self.kinds))?;
        }

        if style != RowStyle::Default {
            for (col_idx, f_key) in &self.configs {
                if let Some(fmt) = registry.get_format(*f_key, style) {
                    worksheet.set_cell_format(row_idx, *col_idx, fmt)?;
                }
            }
        }

        Ok(())
    }
}

fn populate_worksheet_data<'de, T>(
    worksheet: &mut Worksheet,
    lines: &[T],
    sheet_type: SheetType,
    registry: &FormatRegistry,
    progressbar: &ProgressBar,
) -> EFDResult<()>
where
    T: Serialize + Deserialize<'de> + ExcelExtension + Sync,
{
    let colunas = Colunas::de::<T>(sheet_type)?;
    let num_lines = u32::try_from(lines.len())?;

    setup_worksheet(
        worksheet,
        colunas.num_cols,
        num_lines,
        &colunas.configs,
        registry,
    )?;

    // Define larguras antes de gravar linhas (em ConstantMemory, `<cols>` é persistido antes dos dados).
    auto_fit(
        worksheet,
        lines,
        colunas.headers,
        &colunas.kinds,
        FONT_SIZE,
        HEADER_FONT_SIZE,
    )?;

    worksheet.deserialize_headers::<T>(0, 0)?;

    let delta: usize = (num_lines / 100).max(1) as usize;
    let delta_u64: u64 = delta.try_into()?;
    let mut row_buf = String::with_capacity(128);

    for (idx, line) in lines.iter().enumerate() {
        let row_idx = (idx + 1) as u32;
        colunas.escrever_linha(worksheet, row_idx, line, registry, &mut row_buf)?;

        if idx.is_multiple_of(delta) {
            progressbar.inc(delta_u64);
        }
    }

    Ok(())
}

/// Planilha cujas linhas de detalhe chegam em lotes (modo `--stream`): somente o
/// lote corrente fica em RAM; as células vão para arquivos temporários.
///
/// Produz as mesmas abas, na mesma ordem, de [`write_xlsx`].
pub(crate) struct ExcelEmFluxo {
    path: PathBuf,
    workbook: Workbook,
    registry: FormatRegistry,
    memory_mode: ExcelMemoryMode,
    colunas: Colunas,
    multiprogressbar: MultiProgress,
    progressbar: ProgressBar,
    /// Linhas ainda não alocadas a nenhuma aba.
    restantes: usize,
    /// Linhas de dados previstas em cada aba já aberta.
    linhas_por_aba: Vec<usize>,
    /// Linhas de dados previstas e já gravadas na aba corrente.
    capacidade: usize,
    gravadas: usize,
    larguras: Vec<f64>,
}

impl ExcelEmFluxo {
    /// `total` é o número exato de linhas de detalhe que serão enviadas.
    pub(crate) fn criar(
        path_xlsx: &Path,
        total: usize,
        memory_mode: ExcelMemoryMode,
        dir_temporario: Option<&Path>,
    ) -> EFDResult<Self> {
        let workbook = novo_workbook(dir_temporario)?;

        // `InMemory` guardaria todas as células: no fluxo, equivale a `LowMemory`.
        let memory_mode = match memory_mode {
            ExcelMemoryMode::InMemory => ExcelMemoryMode::LowMemory,
            modo => modo,
        };

        let multiprogressbar = MultiProgress::new();
        let progressbar = multiprogressbar.add(ProgressBar::new(total as u64));
        progressbar.set_style(get_style(0, 0, 33)?);
        progressbar.set_message(format!("Excel: {}", SheetType::ItensDocsFiscais.as_str()));

        Ok(Self {
            path: path_xlsx.to_path_buf(),
            workbook,
            registry: FormatRegistry::new(),
            memory_mode,
            colunas: Colunas::de::<DocsFiscais>(SheetType::ItensDocsFiscais)?,
            multiprogressbar,
            progressbar,
            restantes: total,
            linhas_por_aba: Vec::new(),
            capacidade: 0,
            gravadas: 0,
            larguras: Vec::new(),
        })
    }

    pub(crate) fn escrever(&mut self, mut linhas: &[DocsFiscais]) -> EFDResult<()> {
        while !linhas.is_empty() {
            if self.gravadas == self.capacidade {
                self.abrir_aba()?;
            }
            let n = linhas.len().min(self.capacidade - self.gravadas);
            let (lote, resto) = linhas.split_at(n);
            self.gravar_lote(lote)?;
            linhas = resto;
        }
        Ok(())
    }

    fn abrir_aba(&mut self) -> EFDResult<()> {
        if self.restantes == 0 {
            return Err(EFDError::Other(
                "mais linhas de detalhe do que o previsto para o Excel".into(),
            ));
        }
        self.capacidade = self.restantes.min(MAX_NUMBER_OF_ROWS);
        self.restantes -= self.capacidade;
        self.gravadas = 0;
        self.larguras = vec![0.0; self.colunas.headers.len()];

        let nome = obter_nome_da_aba(SheetType::ItensDocsFiscais, self.linhas_por_aba.len());
        self.linhas_por_aba.push(self.capacidade);

        let worksheet = self
            .memory_mode
            .add_worksheet_to_workbook(&mut self.workbook)?;
        worksheet.set_name(&nome)?;
        // `add_table` guarda uma entrada em RAM por célula da tabela: cria-se a
        // tabela com uma linha e o intervalo real é gravado em `salvar`.
        setup_worksheet(
            worksheet,
            self.colunas.num_cols,
            1,
            &self.colunas.configs,
            &self.registry,
        )?;
        worksheet.deserialize_headers::<DocsFiscais>(0, 0)?;
        Ok(())
    }

    fn gravar_lote(&mut self, lote: &[DocsFiscais]) -> EFDResult<()> {
        let medidas = medir_larguras(
            lote,
            self.colunas.headers,
            &self.colunas.kinds,
            FONT_SIZE,
            HEADER_FONT_SIZE,
        )?;
        for (atual, medida) in self.larguras.iter_mut().zip(medidas) {
            *atual = atual.max(medida);
        }

        let worksheet = self
            .workbook
            .worksheet_from_index(self.linhas_por_aba.len() - 1)?;
        let mut row_buf = String::with_capacity(128);
        for (idx, line) in lote.iter().enumerate() {
            let row_idx = u32::try_from(self.gravadas + idx + 1)?;
            self.colunas
                .escrever_linha(worksheet, row_idx, line, &self.registry, &mut row_buf)?;
        }
        self.gravadas += lote.len();
        self.progressbar.inc(lote.len() as u64);

        // As larguras só são definitivas com a aba completa; `<cols>` é montado ao salvar.
        if self.gravadas == self.capacidade {
            for (col, largura) in self.larguras.iter().enumerate() {
                worksheet.set_column_width(col as u16, *largura)?;
            }
        }
        Ok(())
    }

    /// Acrescenta as abas de consolidação e salva o arquivo.
    pub(crate) fn concluir(
        mut self,
        data_cst: &[ConsolidacaoCST],
        data_nat: &[AnaliseDosCreditos],
    ) -> EFDResult<()> {
        self.progressbar.finish();
        process_sheet_type_sequential(
            &mut self.workbook,
            data_cst,
            SheetType::ConsolidacaoCST,
            &self.registry,
            &self.multiprogressbar,
            1,
            self.memory_mode,
        )?;
        process_sheet_type_sequential(
            &mut self.workbook,
            data_nat,
            SheetType::AnaliseCreditos,
            &self.registry,
            &self.multiprogressbar,
            2,
            self.memory_mode,
        )?;

        self.salvar()
    }

    /// Salva em um arquivo provisório e o copia para o destino, ajustando o
    /// intervalo das tabelas das abas de detalhe (as primeiras do arquivo).
    fn salvar(mut self) -> EFDResult<()> {
        let provisorio = self.path.with_extension("xlsx.tmp");
        self.workbook.save(&provisorio)?;
        expandir_tabelas(
            &provisorio,
            &self.path,
            self.colunas.num_cols,
            &self.linhas_por_aba,
        )?;
        fs::remove_file(&provisorio)?;
        Ok(())
    }
}

/// Copia o XLSX sem recompactar, reescrevendo apenas `xl/tables/tableN.xml`
/// de 1 a `linhas_por_aba.len()`, criadas com uma única linha de dados.
fn expandir_tabelas(
    origem: &Path,
    destino: &Path,
    num_cols: u16,
    linhas_por_aba: &[usize],
) -> EFDResult<()> {
    let abrir_erro = |path: &Path| {
        let path = path.to_path_buf();
        move |source| EFDError::InOut { source, path }
    };
    let leitura = File::open(origem).map_err(abrir_erro(origem))?;
    let escrita = File::create(destino).map_err(abrir_erro(destino))?;

    let mut entrada = ZipArchive::new(BufReader::new(leitura)).map_err(erro_de_zip)?;
    let mut saida = ZipWriter::new(BufWriter::with_capacity(BUFFER_CAPACITY, escrita));
    let ultima_coluna = column_number_to_name(num_cols.saturating_sub(1));

    for indice in 0..entrada.len() {
        let parte = entrada.by_index_raw(indice).map_err(erro_de_zip)?;
        let nome = parte.name().map_err(erro_de_zip)?.into_owned();
        let linhas = nome
            .strip_prefix("xl/tables/table")
            .and_then(|resto| resto.strip_suffix(".xml"))
            .and_then(|numero| numero.parse::<usize>().ok())
            .and_then(|numero| linhas_por_aba.get(numero.checked_sub(1)?));

        let Some(&linhas) = linhas else {
            saida.raw_copy_file(parte).map_err(erro_de_zip)?;
            continue;
        };

        drop(parte);
        let mut xml = String::new();
        entrada
            .by_index(indice)
            .map_err(erro_de_zip)?
            .read_to_string(&mut xml)?;
        let xml = xml.replace(
            &format!("ref=\"A1:{ultima_coluna}2\""),
            &format!("ref=\"A1:{ultima_coluna}{}\"", linhas + 1),
        );
        saida
            .start_file(nome, SimpleFileOptions::default())
            .map_err(erro_de_zip)?;
        saida.write_all(xml.as_bytes())?;
    }

    saida.finish().map_err(erro_de_zip)?.flush()?;
    Ok(())
}

fn erro_de_zip(erro: zip::result::ZipError) -> EFDError {
    EFDError::Other(format!("falha ao ajustar o XLSX: {erro}"))
}

pub(crate) fn process_sheet_type_sequential<'de, T>(
    workbook: &mut Workbook,
    lines: &[T],
    sheet_type: SheetType,
    registry: &FormatRegistry,
    multiprogressbar: &MultiProgress,
    index: usize,
    memory_mode: ExcelMemoryMode,
) -> EFDResult<()>
where
    T: Serialize + Deserialize<'de> + ExcelExtension + Sync,
{
    if lines.is_empty() {
        return Ok(());
    }

    let progressbar = multiprogressbar.insert(index, ProgressBar::new(lines.len() as u64));
    progressbar.set_style(get_style(0, 0, 33)?);
    progressbar.set_message(format!("Excel: {}", sheet_type.as_str()));

    for (k, chunk) in lines.chunks(MAX_NUMBER_OF_ROWS).enumerate() {
        let name = obter_nome_da_aba(sheet_type, k);
        let worksheet = memory_mode.add_worksheet_to_workbook(workbook)?;
        worksheet.set_name(&name)?;
        populate_worksheet_data(worksheet, chunk, sheet_type, registry, &progressbar)?;
    }

    progressbar.finish();
    Ok(())
}

fn setup_worksheet(
    worksheet: &mut Worksheet,
    num_cols: u16,
    num_lines: u32,
    configs: &[(u16, FormatKey)],
    registry: &FormatRegistry,
) -> EFDResult<()> {
    worksheet
        .set_row_height(0, 64)?
        .set_row_format(0, &FormatRegistry::header())?
        .set_freeze_panes(1, 0)?;

    for (i, f_key) in configs {
        if let Some(fmt) = registry.get_format(*f_key, RowStyle::Default) {
            worksheet.set_column_format(*i, fmt)?;
        }
    }

    let table = Table::new().set_autofilter(true);
    worksheet.add_table(0, 0, num_lines, num_cols.saturating_sub(1), &table)?;

    Ok(())
}
