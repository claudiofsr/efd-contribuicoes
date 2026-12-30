//! Filtros, ordem global e numeração das linhas de detalhe.

use rayon::prelude::*;

use crate::{AppConfig, DocsFiscais, TipoDeOperacao};

/// Decide se um registro deve ser mantido com base nos argumentos de CLI.
/// Combina a lógica de exclusão de saídas e operações de crédito.
#[inline]
pub(crate) fn should_keep_record(doc: &DocsFiscais, config: &AppConfig) -> bool {
    // Se NÃO for operação de entrada/saída, aprovamos direto (Early Return com TRUE), mantemos DocsFiscais.
    if !doc.operacoes_de_entrada_ou_saida() {
        return true; // Note o "true" (MANTER)
    }

    // Regra 1: Se a flag estiver ativa E for operação de saída, removemos.
    if config.excluir_saidas && doc.tipo_de_operacao == Some(TipoDeOperacao::Saida) {
        return false;
    }

    // Regra 2: Se a flag estiver ativa E a natureza for None, removemos.
    if config.operacoes_de_creditos && doc.natureza_bc.is_none() {
        return false;
    }

    // Se sobreviveu aos filtros, mantém.
    true
}

/// Chave de ordem global dos arquivos analisados: (cnpj_base, ano, mês,
/// ordem de entrada). O derive(Ord) compara lexicograficamente na ordem
/// dos campos, com early exit por campo — mesmo custo do comparador
/// manual, porém tipado e sem estourar o limite de argumentos do clippy.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct OrdemGlobal<'a> {
    pub cnpj: &'a str,
    pub ano: i32,
    pub mes: u32,
    pub ordem: usize,
}

/// Fonte única da ordem global entre os modos padrão e
/// `--stream`, eliminando a duplicação de critério que já
/// divergiu entre os relatórios dos dois modos.
pub(crate) trait ChaveOrdemGlobal {
    fn chave_ordem_global(&self) -> OrdemGlobal<'_>;

    /// Comparação entre dois elementos pela chave de ordem. Materializa
    /// as chaves como temporários de pilha dentro da comparação — zero
    /// alocação e o mesmo custo do derive(Ord). Existir como método da
    /// trait evita que cada call-site repita o critério.
    fn cmp_chave(&self, outra: &Self) -> std::cmp::Ordering {
        self.chave_ordem_global().cmp(&outra.chave_ordem_global())
    }
}

/// Coluna "Linhas": contagem contínua a partir de 2 sobre os documentos já
/// filtrados; `deslocamento` é o total gravado pelos lotes anteriores.
pub(crate) fn numerar_linhas(docs: &mut [DocsFiscais], deslocamento: usize) {
    docs.par_iter_mut().enumerate().for_each(|(j, doc)| {
        doc.linhas = deslocamento + j + 2;
    });
}
