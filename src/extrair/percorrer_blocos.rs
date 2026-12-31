//! Percorre os registros de cada bloco e gera as linhas de detalhe.

use log::{Level, log_enabled};
use rayon::prelude::*;
use rust_decimal::Decimal;
use std::sync::Arc;

use crate::{
    Bloco1, BlocoA, BlocoC, BlocoD, BlocoF, BlocoI, BlocoM, DECIMAL_ALIQ, DecimalExt, DocsFiscais,
    NaturezaBaseCalculo, SpedContext, SpedFile, TipoDeOperacao, blocos::*, capture_cnpj,
    obter_pis_da_tabela_estatica, process_child_and_parent, process_correlations,
    process_only_child, store_pis,
};

use super::*;

// ============================================================================
// SEÇÃO 7: PROCESSADORES DE BLOCO
// Iteradores paralelos chamam esta função para processar blocos inteiros.
// ============================================================================

pub fn process_block_lines(
    bloco: char,
    file: &SpedFile,
    ctx: &SpedContext,
) -> (Vec<DocsFiscais>, Vec<String>) {
    let mut docs = Vec::new();
    let mut messages = Vec::new(); // Buffer local para mensagens deste bloco

    match bloco {
        // Numero de registro no BlocoA
        // rg -a '^\|A990\|' PISCOFINS_2021*.txt
        /*
        'A' => {
            let records = file.get_bloco_a();
            if !records.is_empty() {
                BlocoAExtractor::default().process(records, ctx, &mut docs);
            }
        }
        */
        'A' => {
            let records = file.get_bloco_a();
            if !records.is_empty() {
                // Identificador de "Pai Majoritário" para o Bloco A
                let is_major_header = |r: &BlocoA| matches!(r, BlocoA::RA100(_));

                let docs_a: Vec<DocsFiscais> = records
                    // CAMADA 1: Agrupar por Estabelecimento (A010)
                    .chunk_by(|_, next| !matches!(next, BlocoA::RA010(_)))
                    .collect::<Vec<&[BlocoA]>>()
                    .into_par_iter()
                    .with_max_len(NUM_DE_ESTABELECIMENTOS) // Nº de Estabelecimentos distintos
                    .flat_map(|establ_slice| {
                        // 1. Extração do contexto de CNPJ do estabelecimento
                        let current_cnpj = if let Some(BlocoA::RA010(r)) = establ_slice.first() {
                            SpedContext::normalizar_cnpj_estabelecimento_opt(r.cnpj.as_deref())
                        } else {
                            None
                        };

                        establ_slice
                            .chunk_by(|_current, next| !is_major_header(next))
                            .collect::<Vec<&[BlocoA]>>()
                            .into_par_iter()
                            .with_min_len(LIMITE_LINHAS) // Nº de Pais A100 distintos
                            .flat_map_iter(move |doc_chunk| {
                                /*
                                println!(
                                    "grupo do BlocoA com {n} registros (1 Pai e {f} Filhos):",
                                    n = doc_chunk.len(),
                                    f = doc_chunk.len() - 1
                                );
                                doc_chunk
                                    .iter()
                                    .enumerate()
                                    .take(5)
                                    .for_each(|(idx, reg)| {
                                        println!(" {n} {reg:?}", n = idx + 1);
                                    });
                                println!();
                                */

                                let mut local_docs = Vec::new();
                                let mut extractor = BlocoAExtractor {
                                    current_cnpj: current_cnpj.clone(),
                                    ..Default::default()
                                };
                                extractor.process(doc_chunk, ctx, &mut local_docs);
                                local_docs.into_iter()
                            })
                    })
                    .collect(); // Mantém a ordem original do arquivo

                docs.extend(docs_a);
            }
        }
        /*
        'C' => {
            let records = file.get_bloco_c();
            if !records.is_empty() {
                BlocoCExtractor::default().process(records, ctx, &mut docs);
            }
        }
        */
        'C' => {
            let records = file.get_bloco_c();
            if !records.is_empty() {
                // Auxiliar para identificar registros que "resetam" a hierarquia (Pais Majoritários)
                let is_major_header = |r: &BlocoC| {
                    matches!(
                        r,
                        BlocoC::RC100(_)
                            | BlocoC::RC180(_)
                            | BlocoC::RC190(_)
                            | BlocoC::RC380(_)
                            | BlocoC::RC395(_)
                            | BlocoC::RC400(_)
                            | BlocoC::RC490(_)
                            | BlocoC::RC500(_)
                            | BlocoC::RC600(_)
                            | BlocoC::RC860(_)
                    )
                };

                let docs_c: Vec<DocsFiscais> = records
                    // CAMADA 1: Agrupar por Estabelecimento (C010)
                    .chunk_by(|_current, next| !matches!(next, BlocoC::RC010(_)))
                    .collect::<Vec<&[BlocoC]>>()
                    .into_par_iter()
                    .with_max_len(NUM_DE_ESTABELECIMENTOS) // Nº de Estabelecimentos distintos
                    .flat_map(|establ_slice| {
                        // Captura o CNPJ do estabelecimento para este slice
                        let current_cnpj = if let Some(BlocoC::RC010(r)) = establ_slice.first() {
                            SpedContext::normalizar_cnpj_estabelecimento_opt(r.cnpj.as_deref())
                        } else {
                            None
                        };

                        // CAMADA 2: Particionar o estabelecimento em grupos de documentos
                        // Isso garante que um C100 e todos os seus C170 fiquem no mesmo chunk
                        establ_slice
                            .chunk_by(|_current, next| !is_major_header(next))
                            .collect::<Vec<_>>()
                            .into_par_iter()
                            .with_min_len(LIMITE_LINHAS) // Nº de Pais C100 (por exemplo) distintos
                            .flat_map_iter(move |doc_chunk| {
                                let mut local_docs = Vec::new();
                                let mut extractor = BlocoCExtractor {
                                    current_cnpj: current_cnpj.clone(),
                                    ..Default::default()
                                };
                                extractor.process(doc_chunk, ctx, &mut local_docs);
                                local_docs.into_iter()
                            })
                    })
                    .collect();

                docs.extend(docs_c);
            }
        }
        /*
        'D' => {
            let records = file.get_bloco_d();
            if !records.is_empty() {
                BlocoDExtractor::default().process(records, ctx, &mut docs);
            }
        }
        */
        'D' => {
            let records = file.get_bloco_d();
            if !records.is_empty() {
                // Auxiliar para identificar registros que iniciam um novo documento ou resumo
                let is_major_header = |r: &BlocoD| {
                    matches!(
                        r,
                        BlocoD::RD100(_)
                            | BlocoD::RD200(_)
                            | BlocoD::RD300(_)
                            | BlocoD::RD350(_)
                            | BlocoD::RD500(_)
                            | BlocoD::RD600(_)
                    )
                };

                let docs_d: Vec<DocsFiscais> = records
                    // CAMADA 1: Particionamento por Estabelecimento (D010)
                    .chunk_by(|_, next| !matches!(next, BlocoD::RD010(_)))
                    .collect::<Vec<_>>()
                    .into_par_iter()
                    .with_max_len(NUM_DE_ESTABELECIMENTOS) // Nº de Estabelecimentos distintos
                    .flat_map(|establ_slice| {
                        // Extração do contexto de CNPJ do estabelecimento atual
                        let current_cnpj = if let Some(BlocoD::RD010(r)) = establ_slice.first() {
                            SpedContext::normalizar_cnpj_estabelecimento_opt(r.cnpj.as_deref())
                        } else {
                            None
                        };

                        // CAMADA 2: Particionamento por Unidade de Documento
                        // Agrupa o Pai e seus respectivos Filhos para processamento na mesma thread
                        establ_slice
                            .chunk_by(|_, next| !is_major_header(next))
                            .collect::<Vec<_>>()
                            .into_par_iter()
                            .with_min_len(LIMITE_LINHAS) // Nº de Pais D100 (por exemplo) distintos
                            .flat_map_iter(move |doc_chunk| {
                                let mut local_docs = Vec::new();
                                let mut extractor = BlocoDExtractor {
                                    current_cnpj: current_cnpj.clone(),
                                    ..Default::default()
                                };
                                extractor.process(doc_chunk, ctx, &mut local_docs);
                                local_docs.into_iter()
                            })
                    })
                    .collect();

                docs.extend(docs_d);
            }
        }
        /*
        'F' => {
            let records = file.get_bloco_f();
            if !records.is_empty() {
                BlocoFExtractor::default().process(records, ctx, &mut docs);
            }
        }
        */
        // No Bloco F, os registros não dependem do anterior. Podemos processá-los em chunks.
        // O chunk_by percorre o slice e agrupa os elementos enquanto um predicado for verdadeiro.
        // Para o Bloco F, definimos que "um novo grupo deve começar sempre que encontrarmos um F010".
        'F' => {
            let records = file.get_bloco_f();
            if !records.is_empty() {
                let docs_f: Vec<DocsFiscais> = records
                    // Camada 1: Agrupa por F010 (Estabelecimentos)
                    .chunk_by(|_, next| !matches!(next, BlocoF::RF010(_)))
                    .collect::<Vec<_>>()
                    .into_par_iter()
                    .with_max_len(NUM_DE_ESTABELECIMENTOS) // Nº de Estabelecimentos distintos
                    .flat_map(|establ_slice| {
                        // Extraímos o contexto (CNPJ) do início do slice de forma segura
                        // Isso permite que cada thread interna comece já sabendo a quem pertence o dado.
                        let initial_cnpj = if let Some(BlocoF::RF010(reg)) = establ_slice.first() {
                            SpedContext::normalizar_cnpj_estabelecimento_opt(reg.cnpj.as_deref())
                        } else {
                            None
                        };

                        // Camada 2: Paralelismo aninhado para processar a massa de dados (ex: 1 milhão de F100s)
                        // Usamos par_chunks para que as 16 threads do i9 dividam o fardo deste slice gigante.
                        establ_slice
                            .par_chunks(LIMITE_LINHAS)
                            .flat_map_iter(move |chunk| {
                                let mut local_docs = Vec::with_capacity(chunk.len());
                                let mut extractor = BlocoFExtractor {
                                    current_cnpj: initial_cnpj.clone(),
                                };
                                extractor.process(chunk, ctx, &mut local_docs);
                                local_docs.into_iter()
                            })
                    })
                    .collect(); // O Rayon garante a ordem global (Pai antes de Filho e Establ. 1 antes de 2)

                docs.extend(docs_f);
            }
        }
        'I' => {
            let records = file.get_bloco_i();
            if !records.is_empty() {
                BlocoIExtractor::default().process(records, ctx, &mut docs);
            }
        }
        'M' => {
            let records = file.get_bloco_m();
            if !records.is_empty() {
                let mut bloco_m = BlocoMExtractor::default();
                bloco_m.process(records, ctx, &mut docs, &mut messages);

                // Se houve correlação global, geramos o relatório.
                if bloco_m.correlacao.correlacao_inexistente || log_enabled!(Level::Debug) {
                    // Gera o relatório uma única vez
                    let relatorio = bloco_m.correlacao.generate_report();

                    if log_enabled!(Level::Debug) {
                        print!("{}", relatorio);
                    }

                    if bloco_m.correlacao.correlacao_inexistente {
                        messages.push(relatorio);
                    }
                }
            }
        }
        '1' => {
            let records = file.get_bloco_1();
            if !records.is_empty() {
                Bloco1Extractor::default().process(records, ctx, &mut docs, &mut messages);
            }
        }
        _ => {}
    }

    (docs, messages)
}

// ============================================================================
// Implementação do Bloco A
// ============================================================================

/// --- Bloco A (Serviços) ---
#[derive(Default)]
pub(super) struct BlocoAExtractor<'a> {
    /// Mantém o registro pai (A100) em memória para os filhos (A170)
    pub(super) a100: Option<&'a RegistroA100>,
    /// CNPJ do estabelecimento atual (A010)
    pub(super) current_cnpj: Option<Arc<str>>,
}
impl<'a> BlocoAExtractor<'a> {
    pub(super) fn process(
        &mut self,
        records: &'a [BlocoA],
        ctx: &SpedContext,
        docs: &mut Vec<DocsFiscais>,
    ) {
        for bloco_a in records {
            match bloco_a {
                // A010: Identificação do Estabelecimento
                BlocoA::RA010(r) => capture_cnpj!(self.current_cnpj, r),

                // A100: Registro Pai (Documento Fiscal)
                BlocoA::RA100(r) => {
                    self.a100 = Some(r);
                }

                // A170: Registro Filho (Itens do Documento)
                BlocoA::RA170(filho) => {
                    process_child_and_parent!(docs, ctx, self.current_cnpj, filho, self.a100)
                }

                // Ignora outros registros (A001, A990, etc.) que não geram DocsFiscais
                _ => {}
            }
        }
    }
}

// ============================================================================
// Bloco C (Mercadorias - ICMS/IPI)
// ============================================================================

/// --- Bloco C (Mercadorias - Complexo) ---
#[derive(Default)]
pub(super) struct BlocoCExtractor<'a> {
    // Referências para registros Pais (rastreamento de hierarquia)
    pub(super) c100: Option<&'a RegistroC100>,
    pub(super) c180: Option<&'a RegistroC180>,
    pub(super) c190: Option<&'a RegistroC190>,
    pub(super) c380: Option<&'a RegistroC380>,
    pub(super) c395: Option<&'a RegistroC395>,
    pub(super) c400: Option<&'a RegistroC400>,
    pub(super) c405: Option<&'a RegistroC405>,
    pub(super) c490: Option<&'a RegistroC490>,
    pub(super) c500: Option<&'a RegistroC500>,
    pub(super) c600: Option<&'a RegistroC600>,
    pub(super) c860: Option<&'a RegistroC860>,

    // Estado de contexto
    pub(super) header: ParentHeader<'a>, // Struct auxiliar para dados do cabeçalho
    pub(super) correlacao: CorrelationManager, // Gerenciador de PIS/COFINS
    pub(super) c195_idxs: Vec<usize>,    // Índices para atualização tardia (C199)
    pub(super) current_cnpj: Option<Arc<str>>,
}

impl<'a> BlocoCExtractor<'a> {
    pub(super) fn process(
        &mut self,
        records: &'a [BlocoC],
        ctx: &SpedContext,
        docs: &mut Vec<DocsFiscais>,
    ) {
        for bloco_c in records {
            match bloco_c {
                // --- Estabelecimento ---
                BlocoC::RC010(r) => capture_cnpj!(self.current_cnpj, r),
                // --- Documentos Fiscais (Pai C100) ---
                BlocoC::RC100(pai) => {
                    self.correlacao.clear();
                    self.c100 = Some(pai);
                    self.header = ParentHeader::new(pai);
                }
                BlocoC::RC110(reg) => {
                    self.header.cod_inf = reg.cod_inf.as_deref();
                }
                BlocoC::RC170(filho) => {
                    let doc = DocsBuilder::from_child_and_header(
                        ctx,
                        filho,
                        self.header.clone(),
                        self.current_cnpj.clone(),
                    )
                    .resolve_pis_correlation(&mut self.correlacao, filho)
                    .build();

                    docs.push(doc)
                }
                BlocoC::RC175(reg) => {
                    if self.c100.is_some() {
                        docs.push(
                            DocsBuilder::from_child_and_header(
                                ctx,
                                reg,
                                self.header.clone(),
                                self.current_cnpj.clone(),
                            )
                            .build(),
                        );
                    }
                }
                // --- Operações com ST (C180-C185) ---
                BlocoC::RC180(pai) => {
                    self.c180 = Some(pai);
                    self.correlacao.clear();
                }
                BlocoC::RC181(r) => store_pis!(self.correlacao, r),
                BlocoC::RC185(r) => {
                    process_correlations!(
                        docs,
                        ctx,
                        self.current_cnpj,
                        &mut self.correlacao,
                        r,
                        self.c180
                    );
                }

                // --- Consolidação de Notas (C190-C199) ---
                BlocoC::RC190(pai) => {
                    self.c190 = Some(pai);
                    self.correlacao.clear();
                    self.c195_idxs.clear();
                }
                BlocoC::RC191(r) => store_pis!(self.correlacao, r),
                BlocoC::RC195(r) => {
                    if let Some(pai) = self.c190 {
                        let doc = DocsBuilder::from_child_and_parent(
                            ctx,
                            r,
                            Some(pai),
                            self.current_cnpj.clone(),
                        )
                        .resolve_pis_correlation(&mut self.correlacao, r)
                        .build();
                        docs.push(doc);
                        self.c195_idxs.push(docs.len() - 1);
                    }
                }
                BlocoC::RC199(r) => {
                    // 1. Otimização: Se não há índices para atualizar, sai cedo.
                    if !self.c195_idxs.is_empty()
                        && let Some(n) = &r.num_doc_imp
                    {
                        let info_extra = format!("Número do documento de Importação: {}", n);

                        // 2. Cria um Arc inicial para tentar reutilizar a alocação (clone barato)
                        let info_arc: Arc<str> = Arc::from(info_extra);

                        for &i in &self.c195_idxs {
                            if let Some(d) = docs.get_mut(i) {
                                d.complementar = Some(match &d.complementar {
                                    None => info_arc.clone(),
                                    Some(atual) if atual.is_empty() => info_arc.clone(),
                                    Some(atual) => format!("{atual} {info_arc}").into(),
                                });
                            }
                        }
                    }
                }

                // --- Notas Fiscais de Venda a Consumidor (C380-C385) ---
                BlocoC::RC380(pai) => {
                    self.c380 = Some(pai);
                    self.correlacao.clear();
                }
                BlocoC::RC381(r) => store_pis!(self.correlacao, r),
                BlocoC::RC385(r) => {
                    process_correlations!(
                        docs,
                        ctx,
                        self.current_cnpj,
                        &mut self.correlacao,
                        r,
                        self.c380
                    );
                }

                // --- Notas Fiscais de Serviço (C395-C396) ---
                BlocoC::RC395(pai) => self.c395 = Some(pai),
                BlocoC::RC396(r) => {
                    process_child_and_parent!(docs, ctx, self.current_cnpj, r, self.c395);
                }

                // --- Cupons Fiscais ECF (C400-C485) ---
                BlocoC::RC400(pai) => {
                    self.c400 = Some(pai);
                    self.c405 = None;
                    self.correlacao.clear();
                }
                BlocoC::RC405(pai) => {
                    self.c405 = Some(pai);
                    self.correlacao.clear();
                    // O modelo do documento é declarado no C400.
                    self.header = ParentHeader {
                        cod_mod: self.c400.and_then(|r| r.cod_mod.as_deref()).map(Arc::from),
                        ..ParentHeader::new(pai)
                    };
                }
                BlocoC::RC481(r) => store_pis!(self.correlacao, r),
                BlocoC::RC485(r) => {
                    if self.c405.is_some() {
                        let doc = DocsBuilder::from_child_and_header(
                            ctx,
                            r,
                            self.header.clone(),
                            self.current_cnpj.clone(),
                        )
                        .resolve_pis_correlation(&mut self.correlacao, r)
                        .build();
                        docs.push(doc);
                    }
                }

                // --- Resumo Diário (C490-C495) ---
                BlocoC::RC490(pai) => {
                    self.c490 = Some(pai);
                    self.correlacao.clear();
                }
                BlocoC::RC491(r) => store_pis!(self.correlacao, r),
                BlocoC::RC495(r) => {
                    process_correlations!(
                        docs,
                        ctx,
                        self.current_cnpj,
                        &mut self.correlacao,
                        r,
                        self.c490
                    );
                }

                // --- Energia/Gás/Água (C500-C505) ---
                BlocoC::RC500(pai) => {
                    self.c500 = Some(pai);
                    self.correlacao.clear();
                }
                BlocoC::RC501(r) => store_pis!(self.correlacao, r),
                BlocoC::RC505(r) => {
                    process_correlations!(
                        docs,
                        ctx,
                        self.current_cnpj,
                        &mut self.correlacao,
                        r,
                        self.c500
                    );
                }

                // --- Notas Consolidadas (C600-C605) ---
                BlocoC::RC600(pai) => {
                    self.c600 = Some(pai);
                    self.correlacao.clear();
                }
                BlocoC::RC601(r) => store_pis!(self.correlacao, r),
                BlocoC::RC605(r) => {
                    process_correlations!(
                        docs,
                        ctx,
                        self.current_cnpj,
                        &mut self.correlacao,
                        r,
                        self.c600
                    );
                }

                // --- Equipamento SAT (C860-C870) ---
                BlocoC::RC860(pai) => self.c860 = Some(pai),
                BlocoC::RC870(r) => {
                    process_child_and_parent!(docs, ctx, self.current_cnpj, r, self.c860);
                }

                // --- Registros C880 (filho de C860, com suporte a registro isolado) ---
                BlocoC::RC880(r) => {
                    docs.push(
                        DocsBuilder::from_child_and_parent(
                            ctx,
                            r,
                            self.c860,
                            self.current_cnpj.clone(),
                        )
                        .build(),
                    );
                }

                _ => {} // Outros registros do Bloco C não processados para DocsFiscais
            }
        }
    }
}

// ============================================================================
// Bloco D (Transportes)
// ============================================================================

/// --- Bloco D (Transportes e Comunicações) ---
#[derive(Default)]
pub(super) struct BlocoDExtractor<'a> {
    pub(super) d100: Option<&'a RegistroD100>,
    pub(super) d200: Option<&'a RegistroD200>,
    pub(super) d500: Option<&'a RegistroD500>,
    pub(super) d600: Option<&'a RegistroD600>,
    pub(super) correlacao: CorrelationManager,
    pub(super) current_cnpj: Option<Arc<str>>,
}

impl<'a> BlocoDExtractor<'a> {
    pub(super) fn process(
        &mut self,
        records: &'a [BlocoD],
        ctx: &SpedContext,
        docs: &mut Vec<DocsFiscais>,
    ) {
        for bloco_d in records {
            match bloco_d {
                // Identificação do estabelecimento
                BlocoD::RD010(r) => capture_cnpj!(self.current_cnpj, r),

                // --- Grupo D100 (Notas Fiscais de Serviço de Transporte) ---
                BlocoD::RD100(r) => {
                    self.d100 = Some(r);
                    self.correlacao.clear(); // Reseta correlação para novo documento pai
                }
                BlocoD::RD101(r) => store_pis!(self.correlacao, r),
                BlocoD::RD105(r) => process_correlations!(
                    docs,
                    ctx,
                    self.current_cnpj,
                    &mut self.correlacao,
                    r,
                    self.d100
                ),

                // --- Grupo D200 (Resumo de Transporte) ---
                BlocoD::RD200(r) => {
                    self.d200 = Some(r);
                    self.correlacao.clear();
                }
                BlocoD::RD201(r) => store_pis!(self.correlacao, r),
                BlocoD::RD205(r) => process_correlations!(
                    docs,
                    ctx,
                    self.current_cnpj,
                    &mut self.correlacao,
                    r,
                    self.d200
                ),

                // --- Registros Solo (D300 e D350) ---
                BlocoD::RD300(r) => process_only_child!(docs, ctx, self.current_cnpj, r),
                BlocoD::RD350(r) => process_only_child!(docs, ctx, self.current_cnpj, r),

                // --- Grupo D500 (Serviços de Comunicação) ---
                BlocoD::RD500(r) => {
                    self.d500 = Some(r);
                    self.correlacao.clear();
                }
                BlocoD::RD501(r) => store_pis!(self.correlacao, r),
                BlocoD::RD505(r) => process_correlations!(
                    docs,
                    ctx,
                    self.current_cnpj,
                    &mut self.correlacao,
                    r,
                    self.d500
                ),

                // --- Grupo D600 (Resumo de Comunicação) ---
                BlocoD::RD600(r) => {
                    self.d600 = Some(r);
                    self.correlacao.clear();
                }
                BlocoD::RD601(r) => store_pis!(self.correlacao, r),
                BlocoD::RD605(r) => process_correlations!(
                    docs,
                    ctx,
                    self.current_cnpj,
                    &mut self.correlacao,
                    r,
                    self.d600
                ),

                // Ignora outros registros (D001, D990, etc.)
                _ => {}
            }
        }
    }
}

// ============================================================================
// --- Bloco F (Demais Documentos e Operações) ---
// ============================================================================

/// Bloco F (Demais Documentos e Operações)
#[derive(Default)]
pub(super) struct BlocoFExtractor {
    /// CNPJ do estabelecimento atual rastreado via F010
    pub(super) current_cnpj: Option<Arc<str>>,
}

impl BlocoFExtractor {
    /// Processa os registros do Bloco F para gerar DocsFiscais.
    ///
    /// O Bloco F é composto majoritariamente por registros autônomos (Solo),
    /// onde cada linha gera um documento fiscal completo sem necessidade de um registro pai.
    pub(super) fn process(
        &mut self,
        records: &[BlocoF],
        ctx: &SpedContext,
        docs: &mut Vec<DocsFiscais>,
    ) {
        for bloco_f in records {
            match bloco_f {
                // F010: Identificação do Estabelecimento (Contexto de CNPJ)
                BlocoF::RF010(r) => capture_cnpj!(self.current_cnpj, r),

                // Registros Solo: Cada um chama DocsBuilder::from_child internamente via macro
                BlocoF::RF100(r) => process_only_child!(docs, ctx, self.current_cnpj, r),
                BlocoF::RF120(r) => process_only_child!(docs, ctx, self.current_cnpj, r),
                BlocoF::RF130(r) => process_only_child!(docs, ctx, self.current_cnpj, r),
                BlocoF::RF150(r) => process_only_child!(docs, ctx, self.current_cnpj, r),
                BlocoF::RF200(r) => process_only_child!(docs, ctx, self.current_cnpj, r),
                BlocoF::RF205(r) => process_only_child!(docs, ctx, self.current_cnpj, r),
                BlocoF::RF210(r) => process_only_child!(docs, ctx, self.current_cnpj, r),
                BlocoF::RF500(r) => process_only_child!(docs, ctx, self.current_cnpj, r),
                BlocoF::RF510(r) => process_only_child!(docs, ctx, self.current_cnpj, r),
                BlocoF::RF525(r) => process_only_child!(docs, ctx, self.current_cnpj, r),
                BlocoF::RF550(r) => process_only_child!(docs, ctx, self.current_cnpj, r),
                BlocoF::RF560(r) => process_only_child!(docs, ctx, self.current_cnpj, r),

                // Braço de fallback para registros do Bloco F que não geram DocsFiscais
                // (Ex: F001, F990, ou registros informativos de créditos/retenções)
                _ => {}
            }
        }
    }
}

// ============================================================================
// Bloco I (Operações Financeiras)
// ============================================================================

/// --- Bloco I (Operações Financeiras) ---
#[derive(Default)]
pub(super) struct BlocoIExtractor {
    pub(super) current_cnpj: Option<Arc<str>>,
}

impl BlocoIExtractor {
    pub(super) fn process(
        &mut self,
        records: &[BlocoI],
        ctx: &SpedContext,
        docs: &mut Vec<DocsFiscais>,
    ) {
        for bloco_i in records {
            match bloco_i {
                BlocoI::RI010(r) => capture_cnpj!(self.current_cnpj, r),
                BlocoI::RI100(r) => process_only_child!(docs, ctx, self.current_cnpj, r),
                _ => {}
            }
        }
    }
}

// ============================================================================
// BLOCO M (Apuração e Ajustes)
// ============================================================================

/// BLOCO M (Apuração e Ajustes)
#[derive(Default)]
pub(super) struct BlocoMExtractor<'a> {
    pub(super) m100: Option<&'a RegistroM100>,
    pub(super) m500: Option<&'a RegistroM500>,

    pub(super) correlacao: CreditCorrelationManager,
}

impl<'a> BlocoMExtractor<'a> {
    /// Lógica de Correlação de Alíquotas entre PIS e COFINS.
    pub(super) fn resolve_aliq_pis(
        &mut self,
        pai: &RegistroM500,
        filho: &RegistroM505,
        criteria: CreditCriteria,
        messages: &mut Vec<String>,
    ) -> Option<Decimal> {
        // Prioridade: Cache Dinâmico (Realidade do Arquivo)
        // Tenta encontrar um M105 correspondente a este M505.

        // Resultado da correlação entre as alíquotas de PIS e COFINS
        let resultado_pis = self
            .correlacao
            .resolve(pai.cod_cred, pai.aliq_cofins, criteria, messages)
            // 2. Fallback: Tabela Estática (Legislação Padrão)
            .or_else(|| obter_pis_da_tabela_estatica(pai, filho));

        // 3. Verificação e Log de Problema
        if resultado_pis.is_none() {
            let cof_str = pai.aliq_cofins.to_formatted_string(DECIMAL_ALIQ);

            // Usa polimorfismo de exibição para o CodigoDoCredito
            let cod_str = pai.cod_cred.map_or("N/I".into(), |c| c.to_string());

            let msg = format!(
                "M505: Falha na correlação PIS/COFINS (Nenhuma alíquota encontrada).\n\
                 \tDetalhes: CodCred: {:?} | CST: {:?} | NatBC: {:?} | ValorBC: {:?} | AliqCOFINS: {}",
                cod_str, filho.cst_cofins, filho.nat_bc_cred, filho.vl_bc_cofins, cof_str
            );
            messages.push(msg);
        }

        resultado_pis
    }

    pub(super) fn process(
        &mut self,
        records: &'a [BlocoM],
        ctx: &SpedContext,
        docs: &mut Vec<DocsFiscais>,
        messages: &mut Vec<String>,
    ) {
        for bloco_m in records {
            match bloco_m {
                // M100: Crédito de PIS (Pai do M105)
                BlocoM::RM100(r) => {
                    self.m100 = Some(r);
                    // Mapeador direto para gerar registros fiscais do M100
                    docs.extend(converter_apuracao::build_m100(r, ctx));
                }

                // M105: Detalhamento do Crédito de PIS
                BlocoM::RM105(filho) => {
                    // Popula o cache dinâmico com dados do M105 (Filho) e M100 (Pai)
                    // Popula o cache de correlação com dados de PIS para uso posterior no COFINS
                    if let Some(pai) = self.m100 {
                        // Cria dados normalizados de PIS
                        let criteria =
                            CreditCriteria::new(filho.nat_bc_cred, filho.cst_pis, filho.vl_bc_pis);
                        // Armazena dados do PIS
                        self.correlacao.store(pai.cod_cred, pai.aliq_pis, criteria);
                    }
                }

                // M500: Crédito de COFINS (Pai do M505)
                BlocoM::RM500(r) => {
                    self.m500 = Some(r);
                    docs.extend(converter_apuracao::build_m500(r, ctx));
                }

                // M505: Detalhamento do Crédito de COFINS
                BlocoM::RM505(filho) => {
                    if let Some(pai) = self.m500 {
                        // Cria dados normalizados de COFINS
                        let criteria = CreditCriteria::new(
                            filho.nat_bc_cred,
                            filho.cst_cofins,
                            filho.vl_bc_cofins,
                        );

                        // Tenta encontrar a alíquota de PIS correspondente
                        let aliq_pis = self.resolve_aliq_pis(pai, filho, criteria, messages);

                        // Constrói o Documento Fiscal consolidado
                        let mut b = DocsBuilder::from_child(ctx, filho, None);

                        // Dados organizacionais da Matriz (Bloco M é centralizado)
                        b.doc.estabelecimento_cnpj = ctx.matriz_estabelecimento_cnpj.clone();
                        b.doc.estabelecimento_nome = ctx.matriz_estabelecimento_nome.clone();

                        b.doc.data_emissao = ctx.periodo_de_apuracao;
                        b.doc.cod_credito = pai.cod_cred;
                        b.doc.natureza_bc =
                            filho.nat_bc_cred.and_then(NaturezaBaseCalculo::from_u16);
                        b.doc.tipo_de_operacao = Some(TipoDeOperacao::Detalhamento);

                        b.doc.aliq_pis = aliq_pis;
                        b.doc.aliq_cofins = pai.aliq_cofins;

                        docs.push(b.build());
                    }
                }

                // Tratamento dos registros de apuração (M210 e M610) inclusive versões antigas
                BlocoM::RM210(_r) => {
                    // Lógica para M210 Novo (se houver construção de Docs)
                }
                BlocoM::RM210Antigo(_r) => {
                    // Lógica para M210 Antigo
                }

                // Outros registros do Bloco M (M400, M800, etc.)
                _ => {}
            }
        }
    }
}

// ============================================================================
// Bloco 1 (Controle de Créditos)
// ============================================================================

/// --- Bloco 1 (Controle de Créditos) ---
#[derive(Default)]
pub(super) struct Bloco1Extractor {
    /// Embora não utilizado diretamente nos registros 1100/1500 no seu snippet original,
    /// mantemos o estado para consistência com os outros blocos.
    pub(super) current_cnpj: Option<Arc<str>>,
}

impl Bloco1Extractor {
    fn process(
        &mut self,
        records: &[Bloco1],
        ctx: &SpedContext,
        docs: &mut Vec<DocsFiscais>,
        messages: &mut Vec<String>,
    ) {
        // Reset do estado para garantir que dados de um arquivo não vazem para outro
        self.current_cnpj = None;

        for bloco_1 in records {
            match bloco_1 {
                // Registro 1100: Controle de Créditos Fiscais - PIS/PASEP
                Bloco1::R1100(r) => {
                    // r já é &Registro1100, sem necessidade de downcast_ref
                    if let Some((doc, msg)) = converter_apuracao::build_ctrl_credito(
                        r.line_number,
                        "1100",
                        r.vl_cred_desc_efd, // Valor do Crédito descontado neste período de escrituração.
                        r.get_cod_cred(),
                        r.get_per_apu_cred(),
                        ctx,
                    ) {
                        docs.push(doc);
                        messages.push(msg);
                    }
                }

                // Registro 1500: Controle de Créditos Fiscais - COFINS
                Bloco1::R1500(r) => {
                    // r já é &Registro1500
                    if let Some((doc, msg)) = converter_apuracao::build_ctrl_credito(
                        r.line_number,
                        "1500",
                        r.vl_cred_desc_efd,
                        r.get_cod_cred(),
                        r.get_per_apu_cred(),
                        ctx,
                    ) {
                        docs.push(doc);
                        messages.push(msg);
                    }
                }

                // Se houver algum registro que capture CNPJ no Bloco 1 (ex: 1010 se aplicável)
                // Bloco1::R1010(r) => capture_cnpj!(self.current_cnpj, r),

                // Todos os outros registros do Bloco 1 (1001, 1011, 1900, etc.)
                // que não geram DocsFiscais ou alteram estado são ignorados aqui.
                _ => {}
            }
        }
    }
}
