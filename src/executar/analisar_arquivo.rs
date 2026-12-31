//! Análise de um arquivo EFD: coordena a leitura e a extração.

use std::{path::Path, sync::Arc};

use chrono::NaiveDate;
use indicatif::MultiProgress;
use rayon::prelude::*;

use crate::{
    DocsFiscais, EFDError, EFDResult, ResultExt, SpedContext, process_block_lines,
    read_and_parse_file,
};

#[derive(Debug, Clone)]
pub struct Informacoes {
    pub cnpj_base: Arc<str>,
    pub periodo_de_apuracao: NaiveDate,
    pub messages: String,
    pub all_docs: Vec<DocsFiscais>,
}

/// Analisa um único arquivo EFD, extraindo informações e gerando
/// documentos fiscais, DocsFiscais.
///
/// O processo é dividido em:
/// 1. Leitura e Parsing Paralelo do arquivo para memória (`SpedFile`).
/// 2. Ordenação dos registros para garantir integridade hierárquica.
/// 3. Criação do Contexto (Lookup Tables) baseado no Bloco 0.
/// 4. Processamento Paralelo dos Blocos de Movimento (A, C, D, F, I, M, P, 1, 9).
pub fn analyze_one_file(
    multiprogressbar: &MultiProgress,
    arquivo: &Path,
    index: usize,
    total: usize,
) -> EFDResult<Informacoes> {
    // 1. Leitura e Parsing do Arquivo (IO + CPU Paralelo)
    let mut sped_file = read_and_parse_file(arquivo, multiprogressbar, index, total)?;

    // 2. Ordenação (Essencial para garantir hierarquia Pai -> Filho)
    // Crucial: Garante que C100 venha antes de C170, mesmo após parse paralelo.
    // O processamento paralelo de leitura pode embaralhar as linhas dentro dos blocos.
    sped_file.sort_records_by_line_number();

    // 3. Construção do Contexto (tabelas globais) passando o Bloco0.
    // Necessário processar sequencialmente o Bloco0 antes dos demais.
    // Ao final desta função, Bloco0 sairá de escopo e será LIBERADO da memória.
    // Passa bloco0 POR VALOR (move ownership).
    let context = Arc::new(SpedContext::new(sped_file.take_bloco_0(), arquivo)?);

    // Aqui, Bloco0 já foi destruído automaticamente pelo Rust!
    // A memória está limpa para o Rayon começar o trabalho pesado.

    // 4. Agora o sped_file (sem o Bloco0) vai para o Arc.
    // As threads do Rayon não carregarão o peso do Bloco0 morto.
    // Encapsula em Arc para compartilhamento barato entre threads
    let sped_file_arc = Arc::new(sped_file);

    // 5. Processamento dos Blocos em Paralelo
    // Definimos a ordem de blocos. Bloco 0 já foi processado no contexto.
    let blocks_to_process = ['A', 'C', 'D', 'F', 'I', 'M', '1'];

    // 1. Scatter (Paralelo)
    // O unzip() ou collect() aqui é muito eficiente e mantém a ordem dos blocos
    // unzip() separa os (Vec<Docs>, Vec<String>) em dois Vec<Vec<...>>
    let (docs_vecs, msgs_vecs): (Vec<Vec<DocsFiscais>>, Vec<Vec<String>>) = blocks_to_process
        .into_par_iter()
        .map(|bloco| process_block_lines(bloco, &sped_file_arc, &context))
        .unzip();

    // 2. Gather de Documentos (Sequencial e Otimizado)
    let total_docs: usize = docs_vecs.iter().map(|v| v.len()).sum();
    let mut all_docs = Vec::with_capacity(total_docs);
    for mut docs in docs_vecs {
        all_docs.append(&mut docs); // Move os ponteiros, zero cópia de dados
    }

    // 3. Gather de Mensagens (Sequencial e Otimizado)
    let total_msg_len: usize = msgs_vecs
        .iter()
        .flat_map(|v| v.iter().map(|s| s.len()))
        .sum();
    let mut all_messages = String::with_capacity(total_msg_len);
    for msgs in msgs_vecs {
        for msg in msgs {
            all_messages.push_str(&msg);
        }
    }

    // 3. Agregação final das mensagens
    // Se o relatório existir, adicionamos ao final das mensagens acumuladas
    if let Some(registro_0111) = &context.registro_0111 {
        all_messages.push_str(&registro_0111.generate_report());
        all_messages.push('\n');
    }

    let cnpj_base = Arc::clone(&context.estabelecimento_cnpj_base);

    // Return the aggregated results.
    Ok(Informacoes {
        cnpj_base,
        periodo_de_apuracao: context.periodo_de_apuracao.unwrap_or_default(),
        messages: all_messages, // Mensagens acumuladas
        all_docs,
    })
}

/// Análise de um arquivo, com o seu nome no erro.
pub(super) fn analisar_arquivo(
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

#[cfg(test)]
#[path = "../testes/executar/analisar_arquivo_testes.rs"]
mod analisar_arquivo_testes;
