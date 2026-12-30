# efd-contribuicoes

Analisador de arquivos **SPED EFD Contribuições** (PIS/Pasep e Cofins) em linha de comando, escrito em Rust. O programa lê vários arquivos TXT e gera relatórios em Excel e CSV. O executável chama-se `efd-contribuicoes`.

## Recursos

- Planilha Excel com as abas **Itens de Docs Fiscais**, **Consolidação CST** e **Análise dos Créditos**.
- Exportação opcional em CSV, com campos separados por `|`.
- Filtros para excluir saídas ou reter, entre entradas e saídas, somente operações de crédito.
- Extração das chaves de acesso de documentos fiscais.
- Processamento paralelo, com planejamento conforme a RAM disponível.
- Modo streaming para grandes volumes de arquivos.
- Suporte ao **CNPJ alfanumérico** (e chaves de acesso com CNPJ alfanumérico, NT 2026.004).
- Catálogos oficiais integrados de **CFOP** (NF-e IT 2023.002) e **NCM** (Siscomex/RFB) com busca binária `O(log N)` sem alocação no heap.

## Instalação

Requer Rust **1.101.0** ou superior (`rustup update stable`).

```console
git clone https://github.com/claudiofsr/efd-contribuicoes
cd efd-contribuicoes
cargo install --path .
```

O executável é instalado em `$HOME/.cargo/bin`. Se necessário, inclua esse diretório no `PATH` (em `~/.bashrc` ou `~/.zshrc`):

```bash
export PATH="$HOME/.cargo/bin:$PATH"
```

Para apenas compilar, use `cargo build --release`. O binário fica em `target/release/`.

## Uso rápido

Execute o programa no diretório que contém os arquivos SPED.

```console
efd-contribuicoes -X              # exibe exemplos completos e típicos de uso
efd-contribuicoes -f              # lista e numera os arquivos encontrados
efd-contribuicoes -r 1            # analisa o arquivo nº 1
efd-contribuicoes -r 1 12         # analisa os arquivos de 1 a 12
efd-contribuicoes -r 1 12 -p      # gera Excel e CSV
efd-contribuicoes -r 1 12 -pn     # gera somente CSV
efd-contribuicoes -r 1 12 -o      # detalhes somente das operações de crédito
```

São localizados, inclusive em subdiretórios, os arquivos no padrão `PISCOFINS_<dígitos…>_<dígitos…>.txt`: cada um dos dois trechos após `_` deve começar com ao menos dois dígitos. A busca não diferencia maiúsculas de minúsculas.

## Opções

| Opção                           | Descrição                                                                                                               |
| ------------------------------- | ----------------------------------------------------------------------------------------------------------------------- |
| `-f`, `--find`                  | Lista os arquivos SPED EFD encontrados                                                                                  |
| `-r`, `--range N [N]`           | Seleciona o arquivo X ou o intervalo de X a Y                                                                           |
| `-p`, `--csv`                   | Gera CSV (requer `-r`)                                                                                                  |
| `-n`, `--no-excel`              | Não gera Excel (requer `-r`)                                                                                            |
| `-e`, `--excluir-saidas`        | Remove as operações de saída dos detalhes e das chaves                                                                  |
| `-o`, `--operacoes-de-creditos` | Entre entradas e saídas, retém nos detalhes e nas chaves somente as que geram crédito (com natureza da base de cálculo) |
| `-t`, `--excluir-cst-49`        | No rateio da receita bruta, considera CST 1 a 9 em vez de 1 a 49                                                        |
| `-m`, `--memory-mode MODO`      | Modo de memória do Excel: `low-memory` (padrão), `constant-memory` ou `in-memory`                                       |
| `-j`, `--jobs N`                | Limita os arquivos analisados em paralelo (não limita as threads)                                                       |
| `-s`, `--stream`                | Ativa o modo streaming                                                                                                  |
| `--xlsx-mensal`                 | Gera um Excel completo por arquivo (requer `-s`)                                                                        |
| `-k`, `--keys`                  | Extrai somente as chaves de acesso (requer `-r`)                                                                        |
| `-y`, `--keys-lines [N]`        | Divide as chaves por tipo, com até N linhas por arquivo (padrão: 999; requer `-k`)                                      |
| `-c`, `--clear-terminal`        | Limpa a tela antes da análise                                                                                           |
| `-d`, `--debug`                 | Exibe mensagens de depuração                                                                                            |
| `-g`, `--generate SHELL`        | Gera o script de autocompletar                                                                                          |
| `-X`, `--exemplos`              | Exibe exemplos completos e típicos de uso (dados fictícios)                                                             |
| `-h`, `--help`                  | Exibe a ajuda resumida (`-h`) ou detalhada (`--help`)                                                                   |
| `-V`, `--version`               | Exibe a versão                                                                                                          |

## Arquivos gerados

| Caminho                                            | Conteúdo                                         |
| -------------------------------------------------- | ------------------------------------------------ |
| `novo/Info do Contribuinte EFD Contribuicoes.xlsx` | Planilha Excel                                   |
| `novo/Info do Contribuinte EFD Contribuicoes.csv`  | CSV (com `-p`)                                   |
| `efd-contribuicoes-output.txt`                     | Resumo da execução, no diretório atual           |
| `novo/spill/`                                      | Intermediários e Excel por EFD do modo streaming |
| `novo/chaves.txt`                                  | Chaves de acesso (`-k`)                          |
| `novo/chaves-<tipo>-parte<NN>.txt`                 | Chaves divididas por tipo (`-k -y`)              |

## Modo streaming

Indicado para muitos arquivos ou arquivos grandes. Gera os mesmos arquivos do modo padrão, com uso limitado de RAM: cada EFD é analisado uma única vez e vira um checkpoint (`.agg`) e as linhas de detalhe (`.docs`) em `novo/spill/`. Depois da consolidação, as linhas são lidas em lotes para gravar o CSV e o Excel; os `.docs` são removidos ao final.

```console
efd-contribuicoes -s -r 1 100                      # mesmo Excel do modo padrão
efd-contribuicoes -s -r 1 100 -p                   # + mesmo CSV do modo padrão
efd-contribuicoes -s -r 1 100 --xlsx-mensal        # + um Excel completo por arquivo
efd-contribuicoes -s -r 1 100 --xlsx-mensal -n     # somente os Excel por arquivo
```

- Cada arquivo só é admitido quando a RAM estimada para ele cabe no orçamento de 90% da RAM disponível, descontada a que os já analisados ainda ocupam.
- Com vários arquivos, o maior é analisado sozinho e o consumo medido (com 20% de margem, ponderado pela composição de blocos) calibra os demais. Fora do Linux, ou abaixo de 64 MiB, vale o fator fixo de 24 vezes o tamanho (30 com `--xlsx-mensal`), mais 128 MiB.
- Sem `-s`, as linhas removidas por `-e`/`-o` são liberadas ao fim da análise de cada arquivo. Com `-d`, a calibração e cada admissão são registradas.
- Um arquivo maior que o orçamento é analisado sozinho, com aviso; o consumo de um único arquivo não é limitado.
- Para o menor consumo na escrita do Excel, use `-m constant-memory`. No streaming, `in-memory` equivale a `low-memory`.
- Temporários do Excel: com `-s` ficam em `novo/`; sem `-s`, no diretório do sistema (`TMPDIR` ou `/tmp`). `--tmp-dir DIR` vale nos dois modos.
- Na gravação das saídas, o `-s` não volta a analisar os arquivos: lê os `.docs` na ordem global e grava CSV e Excel em paralelo. Os `.docs` ocupam espaço em disco até o fim da gravação.
- A coluna `Linhas` é contínua a partir de 2, contada após os filtros; cada Excel de `--xlsx-mensal` reinicia em 2.

> **Atenção:** cada execução em streaming começa removendo os arquivos `.agg`, `.docs`, `.xlsx` e `.tmp` de `novo/spill/`. Não há retomada de uma execução anterior. Copie o que quiser preservar antes de executar novamente.

## Chaves de acesso

```console
efd-contribuicoes -k -r 1 12              # arquivo único: novo/chaves.txt
efd-contribuicoes -ko -r 1 12             # somente operações de crédito
efd-contribuicoes -ky -r 1 12             # por tipo, 999 linhas por arquivo
efd-contribuicoes -k -y 5000 -r 1 12      # por tipo, 5000 linhas por arquivo
```

As chaves têm 44 caracteres (compatíveis com CNPJ numérico e alfanumérico, NT 2026.004), não se repetem e são gravadas em ordem crescente. Os tipos são NFe (55), CTe (57), MDFe (58), NFCe (65), CTeOS (67) e OUTROS.

Neste modo não são gerados Excel nem CSV, e `-k` não pode ser combinado com `-f` ou `-d`. Arquivos de chaves de execuções anteriores são removidos antes da gravação.

## Memória e paralelismo

O teto de arquivos simultâneos é `min(n_arquivos, --jobs)` (padrão: número de CPUs); as threads usam sempre todas as CPUs. A admissão em tempo de execução respeita um único limite: **90% da RAM** (`FRACAO_MAX_RAM_DISPONIVEL`).

Enquanto a RAM disponível estiver abaixo de 10% do total (reserva implícita), novos arquivos aguardam a conclusão dos que já estão em voo. Com zero arquivos em processamento, a admissão é imediata (progresso garantido). Não há fator multiplicativo por tamanho de arquivo.

```console
/usr/bin/time -v efd-contribuicoes -sr 1 8
efd-contribuicoes -dr 1 12 -j 4
```

## CNPJ alfanumérico

- São aceitos 14 caracteres: 12 alfanuméricos seguidos de 2 dígitos verificadores numéricos.
- Os separadores `.`, `/`, `-`, espaço e tabulação são removidos, e letras minúsculas são convertidas em maiúsculas.
- Os dois dígitos verificadores (módulo 11) são conferidos em CNPJs numéricos e alfanuméricos.

A validação é aplicada ao CNPJ do Registro 0000. Exemplo: `12.ABC.345/01DE-35`.
Os testes estão em `src/tests/cnpj_tests.rs`:

```console
cargo test cnpj_tests
```

## Autocompletar

Gere os scripts a partir do código-fonte e instale-os para Zsh, Bash e Fish:

```console
./scripts/update_completions.sh --install
exec zsh
```

O script do Zsh é instalado em `/usr/local/share/zsh/site-functions` (com `sudo`, se necessário), e o cache do `compinit` é removido. Sem `--install`, os scripts são apenas gerados em [`completions/`](completions/), inclusive para Elvish e PowerShell.

Para instalar somente o do Zsh usando o executável já instalado:

```console
efd-contribuicoes -g zsh | sudo tee /usr/local/share/zsh/site-functions/_efd-contribuicoes >/dev/null
```

Se o Tab não completar no Zsh, recrie o cache:

```console
rm -f ~/.zcompdump*(N) ~/.cache/zcompdump*(N)
exec zsh
```

## Tabelas oficiais e scripts

Os scripts de manutenção e geração ficam centralizados em [`scripts/`](scripts/):

| Script                            | Finalidade                                                                                                                                                                           |
| --------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| `./scripts/atualizar_cfop.py`     | Gera `src/fiscal/cfop.rs` a partir da planilha oficial da NF-e (IT 2023.002, coluna `TÍTULO`, `scripts/Tabela_CFOP.xlsx`), em tabela estática ordenada para busca binária `O(log N)` |
| `./scripts/atualizar_ncm.py`      | Baixa a NCM oficial do Portal Único Siscomex/RFB (ou lê `--json`) e gera `src/fiscal/ncm.rs` com `struct Ncm`, formatação `NNNN.NN.NN` e busca binária `O(log N)` sem alocação       |
| `./scripts/update_completions.sh` | Gera e instala scripts de autocompletar para Zsh, Bash, Fish, Elvish e PowerShell                                                                                                    |
| `./scripts/benchmark.py`          | Executa benchmarks comparativos de desempenho e memória                                                                                                                              |
| `./scripts/auditar.py`            | Utilitário auxiliar de auditoria dos relatórios gerados                                                                                                                              |
| `./scripts/git-cleanup.sh`        | Limpeza e manutenção local do repositório Git                                                                                                                                        |

Exemplo de atualização das tabelas fiscais oficiais:

```console
./scripts/atualizar_cfop.py
./scripts/atualizar_ncm.py
cargo test -q
```

## Estrutura do projeto

```text
efd-contribuicoes/
├── Cargo.toml                   # Manifesto do pacote e dependências
├── AGENTS.md                    # Diretrizes de sigilo, fidelidade e testes
├── README.md                    # Documentação de uso e arquitetura
├── scripts/                     # Scripts de manutenção e geração de tabelas oficiais
│   ├── Tabela_CFOP.xlsx         # Fonte da verdade oficial de CFOP (NF-e IT 2023.002)
│   ├── atualizar_cfop.py        # Gera `src/fiscal/cfop.rs` a partir do XLSX oficial
│   ├── atualizar_ncm.py         # Gera `src/fiscal/ncm.rs` via API Siscomex/RFB
│   ├── auditar.py               # Auditoria auxiliar de saídas
│   ├── benchmark.py             # Benchmark unificado e validação de CSV
│   ├── git-cleanup.sh           # Limpeza auxiliar do repositório Git
│   └── update_completions.sh    # Geração/instalação de autocompletar para shells
├── examples/
│   ├── run.rs                   # Exemplo executável de uso da biblioteca
│   └── efd_data_random          # Massa fictícia para testes integrados
└── src/
    ├── main.rs                  # Ponto de entrada CLI e configuração de log
    ├── lib.rs                   # Fachada pública da biblioteca
    ├── args.rs                  # Definição dos argumentos CLI (`clap`) e `-X`
    ├── config.rs                # `AppConfig`: busca de arquivos, range e flags
    ├── error.rs                 # `EFDError` e `EFDResult` com rastreamento de origem
    ├── sped_file.rs             # `SpedFile`, `SpedRecord` e enums dos Blocos 0..9
    ├── parser.rs                # Despacho e parsing das linhas SPED por registro
    ├── extractor.rs             # Correlação PIS/COFINS e construção de `DocsFiscais`
    ├── analyze_one.rs           # Leitura paralela em blocos de 1 MiB e análise de 1 EFD
    ├── pipeline/                # Execução: escolhe o modo e analisa cada arquivo
    │   ├── padrao.rs            # Modo padrão (todos os documentos em RAM)
    │   └── streaming/           # Modo `--stream`: `checkpoint`, `mapa` e `reducao`
    ├── relatorio/               # Regras comuns aos dois modos
    │   ├── consolidacao.rs      # Consolidação por arquivo e global, texto do relatório
    │   ├── documentos.rs        # Filtros, ordem global e coluna `Linhas`
    │   └── saida_csv.rs         # Escrita do CSV
    ├── keys.rs                  # Modo `-k`/`--keys` e particionamento por `ModeloDoc`
    ├── recursos/                # RAM e paralelismo
    │   ├── ram.rs               # RAM do sistema (cgroup) e do processo, teto de 90%
    │   ├── estimativa.rs        # Pico de RAM por arquivo e calibração
    │   ├── planejamento.rs      # Arquivos simultâneos e pool Rayon
    │   ├── portao.rs            # Admissão por RAM e `--jobs`
    │   └── agendador.rs         # Execução paralela e consumo em ordem
    ├── tabelas.rs               # Regras SPED: CST, Natureza BC, CFOP->NatBC, Créd. Presumido
    ├── traits.rs                # Traits de parsing, `DecimalExt` e agregações
    ├── utils.rs                 # Helpers genéricos de formatação, Rayon e testes
    ├── macros.rs                # Macros auxiliares para registros e traits
    ├── regex.rs                 # `RegexSet` para classificação de colunas no Excel
    ├── fiscal/                  # Núcleo de tipos-valor e tabelas fiscais (`Copy` + `serde`)
    │   ├── mod.rs               # Reexportações públicas do domínio fiscal
    │   ├── cfop.rs              # Tabela oficial CFOP (IT 2023.002), busca binária e `is_importacao`
    │   ├── ncm.rs               # `Ncm` (8 chars) + tabela oficial Siscomex/RFB zero-alloc
    │   ├── dv.rs                # Núcleo único Módulo 11 (encapsulado em `fiscal`)
    │   ├── cnpj.rs              # `Cnpj` numérico/alfanumérico, `ToCNPJ` e formatação
    │   ├── cpf.rs               # `Cpf` numérico/alfanumérico e formatação
    │   ├── chave.rs             # `Chave` de 44 caracteres (NT 2026.004) e propriedades
    │   └── modelo_doc.rs        # `ModeloDoc`: catálogo oficial Tabela 4.1.1 / DF-e
    ├── excel/                   # Exportação XLSX compatível com Excel
    │   ├── mod.rs               # Reexportações da camada Excel
    │   ├── all_data.rs          # Orquestração paralela (`InMemory`) e sequencial
    │   ├── auto_fit.rs          # Medição paralela zero-alloc de larguras de coluna
    │   ├── format.rs            # `FormatRegistry`, `FormatKey`, `RowStyle`, `SheetType`
    │   ├── memory_mode.rs       # `ExcelMemoryMode` (`constant-memory`, `low-memory`, `in-memory`)
    │   ├── overflow_guard.rs    # Bloqueio visual de transbordamento em passagem única
    │   └── writer.rs            # Montagem das planilhas e preservação de `<cols>`
    ├── structures/              # Estruturas analíticas e de consolidação
    │   ├── mod.rs               # Reexportações de `structures`
    │   ├── sped_context.rs      # Tabelas do Bloco 0 compartilhadas via `Arc<str>`
    │   ├── docs_fiscais.rs      # `DocsFiscais`, exportação CSV e escrita direta XLSX
    │   ├── consolidacao_cst.rs  # Consolidação das operações por CST
    │   ├── analise_dos_creditos.rs # Análise dos créditos por Natureza da BC e rateio
    │   └── receita_bruta_segregada.rs # Apuração da receita bruta para rateio
    ├── blocos/                  # Definições e parsers dos registros dos Blocos 0..9
    └── tests/                   # Suítes automatizadas e de regressão (`#[path]`)
```

## Desenvolvimento

```console
cargo fmt
cargo clippy --all-targets
cargo test
cargo bench
cargo doc --open
cargo run --example run examples/efd_data_random   # exemplo com dados fictícios
```

O código proíbe `unsafe` (`unsafe_code = "forbid"`).

O pacote e o executável chamam-se `efd-contribuicoes`. No código Rust, a biblioteca é importada com `_` no lugar de `-`, conforme a convenção do Cargo.

## Privacidade

Arquivos SPED contêm dados fiscais e cadastrais. Não os publique em _issues_ ou no repositório, e revise os relatórios gerados antes de compartilhá-los.

## Licença

[BSD-3-Clause](LICENSE).
