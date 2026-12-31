#!/usr/bin/env python3
"""Compara planilhas XLSX e arquivos em geral pelo conteúdo.

- Para arquivos `.xlsx`: compara as partes XML do pacote ZIP desconsiderando
  os metadados (`docProps/`), via manifesto/BLAKE2b ou byte a byte.
- Para outros formatos (`.csv`, `.txt`, binários, etc.): pré-filtra por
  tamanho e compara com `b3sum` (quando disponível) ou biblioteca padrão
  (`blake2b`, `sha256`, `sha512`).

Modos de uso:
    comparar-xlsx.py arquivo_a arquivo_b
    comparar-xlsx.py dir_path
    comparar-xlsx.py -x xlsx dir_path
    comparar-xlsx.py -r referencia dir_path
    comparar-xlsx.py -d dir_path
    comparar-xlsx.py -i arquivo
    comparar-xlsx.py --exemplos

Códigos de saída:
    0 = todas as comparações são iguais (ou consulta de --info/--exemplos)
    1 = há diferenças entre os arquivos
    2 = erro de uso, arquivo ausente ou inválido
"""
from __future__ import annotations

import argparse
import csv
import hashlib
import locale
import os
import posixpath
import re
import shutil
import subprocess
import sys
import textwrap
import xml.etree.ElementTree as ET
import xml.parsers.expat as expat
import zipfile
from abc import ABC, abstractmethod
from collections.abc import Sequence
from dataclasses import dataclass
from datetime import datetime
from enum import IntEnum
from pathlib import Path
from typing import ClassVar, Literal


class CodigoSaida(IntEnum):
    """Códigos de retorno padrão do utilitário."""

    IGUAIS = 0
    DIFERENTES = 1
    ERRO = 2


# ---------------------------------------------------------------------------
# Modelos de domínio
# ---------------------------------------------------------------------------


@dataclass(frozen=True)
class InfoAba:
    """Metadados estruturais extraídos de uma aba/tabela."""

    nome: str
    numero_linhas: int
    numero_colunas: int
    nomes_colunas: tuple[str, ...]

    @property
    def linhas_dados(self) -> int:
        return max(self.numero_linhas - 1, 0)


@dataclass(frozen=True)
class InfoArquivo:
    """Informações estruturais de um arquivo (.xlsx, .csv ou geral)."""

    arquivo: Path
    tamanho_bytes: int
    tipo: str
    abas: tuple[InfoAba, ...] = ()
    detalhes: tuple[tuple[str, str], ...] = ()


@dataclass(frozen=True)
class ResultadoComparacao:
    """Resultado estruturado da comparação entre dois arquivos ou grupos."""

    arquivo_a: Path
    arquivo_b: Path
    sao_iguais: bool
    exclusivas_a: tuple[str, ...] = ()
    exclusivas_b: tuple[str, ...] = ()
    diferentes: tuple[str, ...] = ()
    notas_debug: tuple[str, ...] = ()
    rotulo_a: str | None = None
    rotulo_b: str | None = None

    @property
    def total_diferencas(self) -> int:
        return (
            len(self.exclusivas_a)
            + len(self.exclusivas_b)
            + len(self.diferentes)
            + len(self.notas_debug)
        )


@dataclass(frozen=True)
class EntradaDiretorio:
    """Representa um arquivo analisado dentro de um diretório."""

    indice_base: int
    arquivo: Path
    grupo_id: int
    total_no_grupo: int


@dataclass(frozen=True)
class GrupoConteudo:
    """Grupo de arquivos com conteúdo idêntico."""

    grupo_id: int
    categoria: str
    arquivos: tuple[Path, ...]

    @property
    def representante(self) -> Path:
        return self.arquivos[0]


@dataclass(frozen=True)
class AnaliseDiretorio:
    """Resultado consolidado da análise O(N) de um diretório."""

    diretorio: Path
    entradas: tuple[EntradaDiretorio, ...]
    grupos: tuple[GrupoConteudo, ...]
    diferencas_grupos: tuple[ResultadoComparacao, ...] = ()

    @property
    def houve_diferenca(self) -> bool:
        return len(self.grupos) > 1


# ---------------------------------------------------------------------------
# Ordenação e formatação de metadados de sistema de arquivos
# ---------------------------------------------------------------------------


class OrdenadorCaminhos:
    """Ordena caminhos por extensão, nome-base natural (stem) e locale."""

    _PADRAO_DIGITOS: ClassVar[re.Pattern[str]] = re.compile(r"(\d+)")
    _locale_configurado: ClassVar[bool] = False
    _usar_locale: ClassVar[bool] = False

    @classmethod
    def _garantir_locale(cls) -> None:
        if cls._locale_configurado:
            return
        cls._locale_configurado = True
        try:
            loc = locale.setlocale(locale.LC_COLLATE, "")
            cls._usar_locale = loc not in ("", "C", "POSIX")
        except locale.Error:
            cls._usar_locale = False

    @classmethod
    def _chave_texto(cls, texto: str) -> tuple[str, str]:
        cls._garantir_locale()
        if cls._usar_locale:
            try:
                return (locale.strxfrm(texto), texto)
            except ValueError:
                pass
        return (texto.casefold(), texto)

    @classmethod
    def _chave_natural(
        cls,
        texto: str,
    ) -> tuple[tuple[int, int | tuple[str, str], str], ...]:
        tokens: list[tuple[int, int | tuple[str, str], str]] = []
        for parte in cls._PADRAO_DIGITOS.split(texto):
            if not parte:
                continue
            if parte.isdigit():
                tokens.append((0, int(parte), parte))
            else:
                tokens.append((1, cls._chave_texto(parte), parte))
        return tuple(tokens)

    @classmethod
    def chave_arquivo(cls, caminho: Path | str) -> tuple[object, ...]:
        """Ordena por diretório, extensão, nome-base (stem) natural."""
        p = Path(caminho)
        return (
            cls._chave_texto(str(p.parent)),
            cls._chave_texto(p.suffix.lower()),
            cls._chave_natural(p.stem),
            str(p),
        )

    @staticmethod
    def tamanho_bytes(caminho: Path) -> int:
        try:
            return caminho.stat().st_size
        except OSError:
            return -1

    @staticmethod
    def mtime_ns(caminho: Path) -> int:
        try:
            return caminho.stat().st_mtime_ns
        except OSError:
            return -1

    @classmethod
    def formatar_tamanho(cls, caminho: Path) -> str:
        tamanho = cls.tamanho_bytes(caminho)
        if tamanho < 0:
            return "?"
        valor = float(tamanho)
        for unidade in ("B", "KiB", "MiB", "GiB", "TiB"):
            if valor < 1024.0 or unidade == "TiB":
                return f"{int(valor)} {unidade}" if unidade == "B" else f"{valor:.1f} {unidade}"
            valor /= 1024.0
        return f"{tamanho} B"

    @classmethod
    def formatar_data(cls, caminho: Path) -> str:
        mtime = cls.mtime_ns(caminho)
        if mtime < 0:
            return "?"
        dt = datetime.fromtimestamp(mtime / 1_000_000_000)
        return dt.strftime("%d/%m/%Y %H:%M")


# ---------------------------------------------------------------------------
# Estratégias de hash (b3sum ou biblioteca padrão hashlib)
# ---------------------------------------------------------------------------


class ProvedorHash(ABC):
    """Interface para cálculo de digest criptográfico de arquivos."""

    nome: ClassVar[str]

    @abstractmethod
    def calcular_lote(self, caminhos: Sequence[Path]) -> dict[Path, str]:
        """Retorna mapa {caminho: digest_hex} para todos os arquivos."""

    def calcular(self, caminho: Path) -> str:
        return self.calcular_lote([caminho])[caminho]


class B3SumHash(ProvedorHash):
    """Usa o binário externo `b3sum` (BLAKE3 multi-thread)."""

    nome: ClassVar[str] = "b3sum"
    TAMANHO_LOTE_ARGS: ClassVar[int] = 200

    def __init__(self, executavel: str = "b3sum") -> None:
        self.executavel = executavel

    def calcular_lote(self, caminhos: Sequence[Path]) -> dict[Path, str]:
        resultado: dict[Path, str] = {}
        for inicio in range(0, len(caminhos), self.TAMANHO_LOTE_ARGS):
            lote = list(caminhos[inicio : inicio + self.TAMANHO_LOTE_ARGS])
            proc = subprocess.run(
                [self.executavel, "--no-names", "--", *(str(p) for p in lote)],
                capture_output=True,
                text=True,
                check=False,
            )
            if proc.returncode != 0:
                erro = proc.stderr.strip() or f"b3sum retornou código {proc.returncode}"
                raise OSError(erro)

            linhas = [ln.strip() for ln in proc.stdout.splitlines() if ln.strip()]
            if len(linhas) != len(lote):
                raise OSError(
                    f"saída inesperada do b3sum: esperados {len(lote)} hashes, obtidos {len(linhas)}"
                )
            for caminho, digest in zip(lote, linhas):
                resultado[caminho] = digest
        return resultado


class HashlibHash(ProvedorHash):
    """Usa algoritmos nativos da biblioteca padrão `hashlib`."""

    TAMANHO_BLOCO: ClassVar[int] = 2 * 1024 * 1024  # 2 MiB

    def __init__(self, algoritmo: str = "blake2b") -> None:
        self.algoritmo = algoritmo
        self.nome = algoritmo

    def calcular_lote(self, caminhos: Sequence[Path]) -> dict[Path, str]:
        resultado: dict[Path, str] = {}
        for caminho in caminhos:
            hasher = hashlib.new(self.algoritmo)
            with caminho.open("rb") as arq:
                while bloco := arq.read(self.TAMANHO_BLOCO):
                    hasher.update(bloco)
            resultado[caminho] = hasher.hexdigest()
        return resultado


class FabricaHash:
    """Seleciona o provedor de hash conforme preferência e disponibilidade."""

    @staticmethod
    def criar(algoritmo: str = "auto") -> ProvedorHash:
        if algoritmo == "auto":
            executavel = shutil.which("b3sum")
            if executavel:
                return B3SumHash(executavel)
            return HashlibHash("blake2b")

        if algoritmo == "b3sum":
            executavel = shutil.which("b3sum")
            if not executavel:
                raise FileNotFoundError(
                    "executável 'b3sum' não encontrado no PATH; use --algoritmo blake2b ou sha256"
                )
            return B3SumHash(executavel)

        if algoritmo in ("blake2b", "sha256", "sha512"):
            return HashlibHash(algoritmo)

        raise ValueError(f"algoritmo de hash não suportado: {algoritmo}")


# ---------------------------------------------------------------------------
# Camada de inspeção (--info)
# ---------------------------------------------------------------------------


class _ParadaLeitura(Exception):
    """Sinaliza interrupção antecipada da leitura expat ao obter o necessário."""


@dataclass(frozen=True)
class _AbaBruta:
    """Estrutura intermediária de uma aba antes da resolução de sharedStrings."""

    nome: str
    numero_linhas: int
    max_col_cabecalho: int
    dim_max_col: int
    cabecalho_bruto: dict[int, tuple[str, str]]


class InspecionadorXlsx:
    """Extrai linhas, colunas e cabeçalhos de XLSX em alta velocidade."""

    BLOCO_CABECALHO: ClassVar[int] = 64 * 1024       # 64 KiB
    BLOCO_CONTAGEM: ClassVar[int] = 2 * 1024 * 1024  # 2 MiB

    @staticmethod
    def _local_name(tag: str) -> str:
        return tag.rsplit("}", 1)[-1].rsplit(":", 1)[-1]

    @classmethod
    def _atributo_por_nome_local(
        cls,
        elemento: ET.Element,
        nome_local: str,
    ) -> str | None:
        for chave, valor in elemento.attrib.items():
            if cls._local_name(chave) == nome_local:
                return valor
        return None

    @staticmethod
    def _extrair_indice_coluna(referencia: str) -> int | None:
        letras: list[str] = []
        for ch in referencia:
            if ch.isalpha():
                letras.append(ch.upper())
            else:
                break
        if not letras:
            return None

        indice = 0
        for ch in letras:
            indice = indice * 26 + (ord(ch) - ord("A") + 1)
        return indice

    @classmethod
    def _max_col_dimensao(cls, ref: str) -> int:
        if not ref:
            return 0
        extremo = ref.split(":")[-1]
        return cls._extrair_indice_coluna(extremo) or 0

    @staticmethod
    def _indice_para_letra_coluna(indice: int) -> str:
        letras: list[str] = []
        while indice > 0:
            indice, resto = divmod(indice - 1, 26)
            letras.append(chr(ord("A") + resto))
        return "".join(reversed(letras))

    @staticmethod
    def _normalizar_caminho_rel(target: str) -> str:
        if target.startswith("/"):
            return target.lstrip("/")
        return posixpath.normpath(posixpath.join("xl", target))

    @classmethod
    def _mapear_abas(cls, arquivo_zip: zipfile.ZipFile) -> list[tuple[str, str]]:
        nomes_zip = set(arquivo_zip.namelist())
        if "xl/workbook.xml" not in nomes_zip:
            raise zipfile.BadZipFile(
                "arquivo XLSX inválido: 'xl/workbook.xml' ausente"
            )

        relacoes: dict[str, str] = {}
        if "xl/_rels/workbook.xml.rels" in nomes_zip:
            with arquivo_zip.open("xl/_rels/workbook.xml.rels") as fluxo_rels:
                raiz_rels = ET.parse(fluxo_rels).getroot()
                for rel in raiz_rels:
                    if cls._local_name(rel.tag) != "Relationship":
                        continue
                    rel_id = rel.attrib.get("Id")
                    target = rel.attrib.get("Target")
                    if rel_id and target:
                        relacoes[rel_id] = cls._normalizar_caminho_rel(target)

        abas: list[tuple[str, str]] = []
        with arquivo_zip.open("xl/workbook.xml") as fluxo_wb:
            raiz_wb = ET.parse(fluxo_wb).getroot()
            for idx, elem in enumerate(raiz_wb.iter(), start=1):
                if cls._local_name(elem.tag) != "sheet":
                    continue
                nome_aba = elem.attrib.get("name", f"Aba{idx}")
                rel_id = cls._atributo_por_nome_local(elem, "id")
                caminho = relacoes.get(rel_id or "")
                if not caminho:
                    caminho = f"xl/worksheets/sheet{len(abas) + 1}.xml"
                if caminho in nomes_zip:
                    abas.append((nome_aba, caminho))
        return abas

    @classmethod
    def _ler_shared_strings_seletivo(
        cls,
        arquivo_zip: zipfile.ZipFile,
        indices_necessarios: set[int],
    ) -> dict[int, str]:
        """Lê apenas os índices de sharedStrings usados nos cabeçalhos."""
        if not indices_necessarios or "xl/sharedStrings.xml" not in arquivo_zip.namelist():
            return {}

        max_indice = max(indices_necessarios)
        resultado: dict[int, str] = {}
        si_idx = -1
        capturar = False
        profundidade_rph = 0
        em_t = False
        buf: list[str] = []

        def start_element(name: str, attrs: dict[str, str]) -> None:
            nonlocal si_idx, capturar, profundidade_rph, em_t, buf
            local = cls._local_name(name)
            if local == "si":
                si_idx += 1
                capturar = si_idx in indices_necessarios
                if capturar:
                    buf = []
            elif capturar:
                if local == "rPh":
                    profundidade_rph += 1
                elif local == "t" and profundidade_rph == 0:
                    em_t = True

        def char_data(data: str) -> None:
            if em_t:
                buf.append(data)

        def end_element(name: str) -> None:
            nonlocal capturar, profundidade_rph, em_t
            if not capturar:
                return
            local = cls._local_name(name)
            if local == "t" and em_t:
                em_t = False
            elif local == "rPh" and profundidade_rph > 0:
                profundidade_rph -= 1
            elif local == "si":
                resultado[si_idx] = "".join(buf)
                capturar = False
                if len(resultado) == len(indices_necessarios) or si_idx >= max_indice:
                    raise _ParadaLeitura()

        parser = expat.ParserCreate()
        parser.StartElementHandler = start_element
        parser.CharacterDataHandler = char_data
        parser.EndElementHandler = end_element

        with arquivo_zip.open("xl/sharedStrings.xml") as fluxo:
            try:
                while bloco := fluxo.read(cls.BLOCO_CABECALHO):
                    parser.Parse(bloco, False)
                parser.Parse(b"", True)
            except _ParadaLeitura:
                pass

        return resultado

    @classmethod
    def _inspecionar_aba_bruta(
        cls,
        arquivo_zip: zipfile.ZipFile,
        nome_aba: str,
        caminho_xml: str,
    ) -> _AbaBruta:
        """Usa expat para o cabeçalho e contagem em C (bytes.count) para o resto."""
        total_linhas = 0
        max_col_cabecalho = 0
        dim_max_col = 0
        cabecalho_bruto: dict[int, tuple[str, str]] = {}
        cabecalho_capturado = False
        nome_tag_row = "row"

        em_row = False
        em_c = False
        em_v = False
        em_is = False
        em_t = False
        profundidade_rph = 0
        col_sequencial = 0
        col_atual = 0
        tipo_atual = "n"
        buf_texto: list[str] = []
        valores_linha: dict[int, tuple[str, str]] = {}

        def start_element(name: str, attrs: dict[str, str]) -> None:
            nonlocal dim_max_col, nome_tag_row
            nonlocal em_row, em_c, em_v, em_is, em_t, profundidade_rph
            nonlocal col_sequencial, col_atual, tipo_atual, buf_texto, valores_linha

            local = cls._local_name(name)
            if local == "dimension":
                dim_max_col = max(dim_max_col, cls._max_col_dimensao(attrs.get("ref", "")))
                return

            if local == "row":
                nome_tag_row = name
                em_row = True
                if not cabecalho_capturado:
                    valores_linha = {}
                    col_sequencial = 0
                return

            if cabecalho_capturado or not em_row:
                return

            if local == "c":
                em_c = True
                col_idx = cls._extrair_indice_coluna(attrs.get("r", ""))
                if col_idx is None:
                    col_idx = col_sequencial + 1
                col_sequencial = col_idx
                col_atual = col_idx
                tipo_atual = attrs.get("t", "n")
            elif em_c and local == "v":
                em_v = True
                buf_texto = []
            elif em_c and local == "is":
                em_is = True
                buf_texto = []
            elif em_is and local == "rPh":
                profundidade_rph += 1
            elif em_is and profundidade_rph == 0 and local == "t":
                em_t = True

        def char_data(data: str) -> None:
            if em_v or em_t:
                buf_texto.append(data)

        def end_element(name: str) -> None:
            nonlocal total_linhas, max_col_cabecalho, cabecalho_bruto, cabecalho_capturado
            nonlocal em_row, em_c, em_v, em_is, em_t, profundidade_rph

            local = cls._local_name(name)
            if cabecalho_capturado:
                if em_row and local == "row":
                    em_row = False
                    total_linhas += 1
                return

            if em_t and local == "t":
                em_t = False
            elif em_is and local == "rPh" and profundidade_rph > 0:
                profundidade_rph -= 1
            elif em_v and local == "v":
                em_v = False
                texto = "".join(buf_texto)
                if texto != "":
                    valores_linha[col_atual] = (tipo_atual, texto)
            elif em_is and local == "is":
                em_is = False
                texto = "".join(buf_texto)
                if texto != "":
                    valores_linha[col_atual] = ("inlineStr", texto)
            elif em_c and local == "c":
                em_c = False
            elif em_row and local == "row":
                em_row = False
                if valores_linha:
                    total_linhas += 1
                    max_col_cabecalho = max(max_col_cabecalho, max(valores_linha))
                    cabecalho_bruto = valores_linha
                    cabecalho_capturado = True

        parser = expat.ParserCreate()
        parser.StartElementHandler = start_element
        parser.CharacterDataHandler = char_data
        parser.EndElementHandler = end_element

        with arquivo_zip.open(caminho_xml) as fluxo:
            ultimo_bloco = b""
            while bloco := fluxo.read(cls.BLOCO_CABECALHO):
                parser.Parse(bloco, False)
                ultimo_bloco = bloco
                if cabecalho_capturado:
                    break
            else:
                parser.Parse(b"", True)

            if cabecalho_capturado:
                tag_fim = f"</{nome_tag_row}>".encode("utf-8")
                sobreposicao = max(len(tag_fim) - 1, 0)
                sobra = ultimo_bloco[-sobreposicao:] if sobreposicao else b""
                while bloco := fluxo.read(cls.BLOCO_CONTAGEM):
                    janela = sobra + bloco
                    total_linhas += janela.count(tag_fim)
                    sobra = janela[-sobreposicao:] if sobreposicao else b""

        return _AbaBruta(
            nome=nome_aba,
            numero_linhas=total_linhas,
            max_col_cabecalho=max_col_cabecalho,
            dim_max_col=dim_max_col,
            cabecalho_bruto=cabecalho_bruto,
        )

    @staticmethod
    def _resolver_valor_bruto(
        tipo: str,
        valor: str,
        shared_strings: dict[int, str],
    ) -> str:
        if tipo == "s":
            try:
                return shared_strings.get(int(valor), valor)
            except ValueError:
                return valor
        if tipo == "b":
            return "TRUE" if valor == "1" else "FALSE"
        return valor

    @classmethod
    def inspecionar(cls, caminho: Path) -> InfoArquivo:
        """Lê um arquivo XLSX e retorna suas informações estruturais."""
        with zipfile.ZipFile(caminho) as arquivo_zip:
            mapa_abas = cls._mapear_abas(arquivo_zip)
            abas_brutas = [
                cls._inspecionar_aba_bruta(arquivo_zip, nome_aba, caminho_xml)
                for nome_aba, caminho_xml in mapa_abas
            ]

            indices_necessarios: set[int] = set()
            for aba in abas_brutas:
                for tipo, valor in aba.cabecalho_bruto.values():
                    if tipo == "s":
                        try:
                            indices_necessarios.add(int(valor))
                        except ValueError:
                            pass

            shared_strings = cls._ler_shared_strings_seletivo(
                arquivo_zip,
                indices_necessarios,
            )

        abas_finais: list[InfoAba] = []
        for aba in abas_brutas:
            max_coluna = (
                max(aba.max_col_cabecalho, aba.dim_max_col)
                if aba.numero_linhas > 0
                else 0
            )
            nomes_colunas = tuple(
                (
                    cls._resolver_valor_bruto(
                        *aba.cabecalho_bruto[col],
                        shared_strings=shared_strings,
                    ).strip()
                    if col in aba.cabecalho_bruto
                    else ""
                )
                or f"(sem nome - col {cls._indice_para_letra_coluna(col)})"
                for col in range(1, max_coluna + 1)
            )
            abas_finais.append(
                InfoAba(
                    nome=aba.nome,
                    numero_linhas=aba.numero_linhas,
                    numero_colunas=max_coluna,
                    nomes_colunas=nomes_colunas,
                )
            )

        return InfoArquivo(
            arquivo=caminho,
            tamanho_bytes=max(OrdenadorCaminhos.tamanho_bytes(caminho), 0),
            tipo="xlsx",
            abas=tuple(abas_finais),
        )


class InspecionadorGeral:
    """Inspeciona arquivos CSV/TSV (linhas, colunas, cabeçalhos) e arquivos gerais."""

    BLOCO_CONTAGEM: ClassVar[int] = 2 * 1024 * 1024
    EXTENSOES_CSV: ClassVar[frozenset[str]] = frozenset({".csv", ".tsv"})

    @classmethod
    def _contar_linhas(cls, caminho: Path) -> int:
        total = 0
        ultimo_byte = b""
        with caminho.open("rb") as arq:
            while bloco := arq.read(cls.BLOCO_CONTAGEM):
                total += bloco.count(b"\n")
                ultimo_byte = bloco[-1:]
        if ultimo_byte and ultimo_byte != b"\n":
            total += 1
        return total

    @staticmethod
    def _decodificar_amostra(dados: bytes) -> str:
        for cod in ("utf-8-sig", "utf-8", "latin-1"):
            try:
                return dados.decode(cod)
            except UnicodeDecodeError:
                continue
        return dados.decode("utf-8", errors="replace")

    @classmethod
    def _detectar_delimitador(cls, amostra: str, extensao: str) -> str:
        if extensao == ".tsv":
            return "\t"
        try:
            dialeto = csv.Sniffer().sniff(amostra, delimiters=",;\t|")
            return dialeto.delimiter
        except csv.Error:
            primeira = amostra.splitlines()[0] if amostra else ""
            return ";" if primeira.count(";") > primeira.count(",") else ","

    @classmethod
    def inspecionar_csv(cls, caminho: Path) -> InfoArquivo:
        with caminho.open("rb") as arq:
            amostra_bytes = arq.read(64 * 1024)

        texto = cls._decodificar_amostra(amostra_bytes)
        delimitador = cls._detectar_delimitador(texto, caminho.suffix.lower())
        leitor = csv.reader(texto.splitlines(), delimiter=delimitador)
        cabecalho = next((linha for linha in leitor if any(c.strip() for c in linha)), [])
        nomes_colunas = tuple(
            col.strip() or f"(sem nome - col {idx})"
            for idx, col in enumerate(cabecalho, start=1)
        )
        total_linhas = cls._contar_linhas(caminho)

        aba = InfoAba(
            nome=f"CSV (delimitador: {delimitador!r})",
            numero_linhas=total_linhas,
            numero_colunas=len(nomes_colunas),
            nomes_colunas=nomes_colunas,
        )
        return InfoArquivo(
            arquivo=caminho,
            tamanho_bytes=max(OrdenadorCaminhos.tamanho_bytes(caminho), 0),
            tipo="csv",
            abas=(aba,),
        )

    @classmethod
    def inspecionar_generico(
        cls,
        caminho: Path,
        provedor_hash: ProvedorHash,
    ) -> InfoArquivo:
        digest = provedor_hash.calcular(caminho)
        detalhes: list[tuple[str, str]] = [
            ("Formato", caminho.suffix.lower() or "(sem extensão)"),
            ("Tamanho", OrdenadorCaminhos.formatar_tamanho(caminho)),
            ("Modificado", OrdenadorCaminhos.formatar_data(caminho)),
            (f"Hash ({provedor_hash.nome})", digest),
        ]
        with caminho.open("rb") as arq:
            amostra = arq.read(4096)
        if b"\x00" not in amostra:
            detalhes.append(("Linhas", str(cls._contar_linhas(caminho))))

        return InfoArquivo(
            arquivo=caminho,
            tamanho_bytes=max(OrdenadorCaminhos.tamanho_bytes(caminho), 0),
            tipo="geral",
            detalhes=tuple(detalhes),
        )

    @classmethod
    def inspecionar(
        cls,
        caminho: Path,
        provedor_hash: ProvedorHash,
    ) -> InfoArquivo:
        ext = caminho.suffix.lower()
        if ext == ".xlsx":
            return InspecionadorXlsx.inspecionar(caminho)
        if ext in cls.EXTENSOES_CSV:
            return cls.inspecionar_csv(caminho)
        return cls.inspecionar_generico(caminho, provedor_hash)


# ---------------------------------------------------------------------------
# Camada de comparação (.xlsx e arquivos em geral)
# ---------------------------------------------------------------------------


class ComparadorXlsx:
    """Compara arquivos XLSX ignorando partes de metadados (`docProps/`)."""

    METADADOS_PADRAO: ClassVar[tuple[str, ...]] = ("docProps/",)
    TAMANHO_BLOCO_PADRAO: ClassVar[int] = 1024 * 1024  # 1 MiB

    def __init__(
        self,
        prefixos_ignorados: tuple[str, ...] = METADADOS_PADRAO,
        tamanho_bloco: int = TAMANHO_BLOCO_PADRAO,
    ) -> None:
        if tamanho_bloco <= 0:
            raise ValueError("tamanho_bloco deve ser maior que zero")
        self.prefixos_ignorados = prefixos_ignorados
        self.tamanho_bloco = tamanho_bloco

    def _eh_ignorado(self, nome_parte: str) -> bool:
        return any(nome_parte.startswith(prefixo) for prefixo in self.prefixos_ignorados)

    def _partes_relevantes(self, arquivo_zip: zipfile.ZipFile) -> set[str]:
        return {
            nome
            for nome in arquivo_zip.namelist()
            if not self._eh_ignorado(nome)
        }

    def manifesto_partes(self, caminho: Path) -> tuple[tuple[str, int], ...]:
        """Lê apenas o diretório central do ZIP (sem descomprimir)."""
        with zipfile.ZipFile(caminho) as arquivo_zip:
            return tuple(
                sorted(
                    (info.filename, info.file_size)
                    for info in arquivo_zip.infolist()
                    if not self._eh_ignorado(info.filename)
                )
            )

    def hash_conteudo(self, caminho: Path) -> bytes:
        """Calcula BLAKE2b-256 em streaming de todas as partes não-metadados."""
        hasher = hashlib.blake2b(digest_size=32)
        with zipfile.ZipFile(caminho) as arquivo_zip:
            nomes = sorted(self._partes_relevantes(arquivo_zip))
            for nome in nomes:
                info = arquivo_zip.getinfo(nome)
                hasher.update(nome.encode("utf-8"))
                hasher.update(b"\0")
                hasher.update(str(info.file_size).encode("ascii"))
                hasher.update(b"\0")
                with arquivo_zip.open(nome) as parte:
                    while bloco := parte.read(self.tamanho_bloco):
                        hasher.update(bloco)
        return hasher.digest()

    def _partes_identicas(
        self,
        zip_a: zipfile.ZipFile,
        zip_b: zipfile.ZipFile,
        nome_parte: str,
    ) -> bool:
        if zip_a.getinfo(nome_parte).file_size != zip_b.getinfo(nome_parte).file_size:
            return False

        with zip_a.open(nome_parte) as parte_a, zip_b.open(nome_parte) as parte_b:
            while bloco_a := parte_a.read(self.tamanho_bloco):
                bloco_b = parte_b.read(len(bloco_a))
                if bloco_a != bloco_b:
                    return False
            if parte_b.read(1):
                return False
        return True

    def comparar(
        self,
        caminho_a: Path,
        caminho_b: Path,
        coletar_detalhes: bool = False,
        rotulo_a: str | None = None,
        rotulo_b: str | None = None,
    ) -> ResultadoComparacao:
        with zipfile.ZipFile(caminho_a) as zip_a, zipfile.ZipFile(caminho_b) as zip_b:
            partes_a = self._partes_relevantes(zip_a)
            partes_b = self._partes_relevantes(zip_b)

            if not coletar_detalhes:
                if partes_a != partes_b:
                    return ResultadoComparacao(caminho_a, caminho_b, sao_iguais=False)
                for nome in sorted(partes_a):
                    if not self._partes_identicas(zip_a, zip_b, nome):
                        return ResultadoComparacao(caminho_a, caminho_b, sao_iguais=False)
                return ResultadoComparacao(caminho_a, caminho_b, sao_iguais=True)

            exclusivas_a = tuple(sorted(partes_a - partes_b))
            exclusivas_b = tuple(sorted(partes_b - partes_a))
            diferentes = tuple(
                nome
                for nome in sorted(partes_a & partes_b)
                if not self._partes_identicas(zip_a, zip_b, nome)
            )

        sao_iguais = not (exclusivas_a or exclusivas_b or diferentes)
        return ResultadoComparacao(
            arquivo_a=caminho_a,
            arquivo_b=caminho_b,
            sao_iguais=sao_iguais,
            exclusivas_a=exclusivas_a,
            exclusivas_b=exclusivas_b,
            diferentes=diferentes,
            rotulo_a=rotulo_a,
            rotulo_b=rotulo_b,
        )


class ComparadorBinario:
    """Compara arquivos em geral por tamanho, hash (b3sum/hashlib) e bytes."""

    TAMANHO_BLOCO: ClassVar[int] = 2 * 1024 * 1024  # 2 MiB

    def __init__(self, provedor_hash: ProvedorHash) -> None:
        self.provedor_hash = provedor_hash

    @classmethod
    def _primeiro_byte_diferente(
        cls,
        caminho_a: Path,
        caminho_b: Path,
    ) -> tuple[int, int | None]:
        offset = 0
        quebras = 0
        eh_texto = True

        with caminho_a.open("rb") as fa, caminho_b.open("rb") as fb:
            while True:
                ba = fa.read(cls.TAMANHO_BLOCO)
                bb = fb.read(cls.TAMANHO_BLOCO)
                if not ba and not bb:
                    break
                if b"\x00" in ba or b"\x00" in bb:
                    eh_texto = False

                limite = min(len(ba), len(bb))
                if ba[:limite] != bb[:limite]:
                    for i in range(limite):
                        if ba[i] != bb[i]:
                            if eh_texto:
                                quebras += ba[:i].count(b"\n")
                                return offset + i, quebras + 1
                            return offset + i, None
                if len(ba) != len(bb):
                    if eh_texto:
                        quebras += ba[:limite].count(b"\n")
                        return offset + limite, quebras + 1
                    return offset + limite, None

                if eh_texto:
                    quebras += ba.count(b"\n")
                offset += limite

        return offset, (quebras + 1 if eh_texto else None)

    @classmethod
    def sao_identicos_bytes(cls, caminho_a: Path, caminho_b: Path) -> bool:
        tam_a = caminho_a.stat().st_size
        tam_b = caminho_b.stat().st_size
        if tam_a != tam_b:
            return False

        with caminho_a.open("rb") as fa, caminho_b.open("rb") as fb:
            while bloco_a := fa.read(cls.TAMANHO_BLOCO):
                if bloco_a != fb.read(len(bloco_a)):
                    return False
        return True

    def comparar(
        self,
        caminho_a: Path,
        caminho_b: Path,
        coletar_detalhes: bool = False,
        rotulo_a: str | None = None,
        rotulo_b: str | None = None,
    ) -> ResultadoComparacao:
        tam_a = caminho_a.stat().st_size
        tam_b = caminho_b.stat().st_size

        if not coletar_detalhes:
            iguais = self.sao_identicos_bytes(caminho_a, caminho_b)
            return ResultadoComparacao(caminho_a, caminho_b, sao_iguais=iguais)

        hashes = self.provedor_hash.calcular_lote([caminho_a, caminho_b])
        hash_a = hashes[caminho_a]
        hash_b = hashes[caminho_b]
        sao_iguais = (tam_a == tam_b) and (hash_a == hash_b)

        notas: list[str] = []
        if not sao_iguais:
            notas.append(f"Algoritmo: {self.provedor_hash.nome}")
            notas.append(f"Hash A: {hash_a}")
            notas.append(f"Hash B: {hash_b}")
            if tam_a != tam_b:
                notas.append(
                    f"Tamanho distinto: {tam_a:,} bytes vs {tam_b:,} bytes".replace(",", ".")
                )
            offset, linha = self._primeiro_byte_diferente(caminho_a, caminho_b)
            info_linha = f" (linha ~{linha})" if linha is not None else ""
            notas.append(f"1ª divergência no byte {offset:,}{info_linha}".replace(",", "."))

        return ResultadoComparacao(
            arquivo_a=caminho_a,
            arquivo_b=caminho_b,
            sao_iguais=sao_iguais,
            notas_debug=tuple(notas),
            rotulo_a=rotulo_a,
            rotulo_b=rotulo_b,
        )


class ComparadorArquivos:
    """Fachada unificada: XLSX usa ComparadorXlsx; outros formatos usam ComparadorBinario."""

    def __init__(
        self,
        provedor_hash: ProvedorHash | None = None,
        comparador_xlsx: ComparadorXlsx | None = None,
    ) -> None:
        self.provedor_hash = provedor_hash or FabricaHash.criar("auto")
        self.comparador_xlsx = comparador_xlsx or ComparadorXlsx()
        self.comparador_binario = ComparadorBinario(self.provedor_hash)

    @staticmethod
    def _eh_xlsx(caminho: Path) -> bool:
        return caminho.suffix.lower() == ".xlsx"

    def comparar(
        self,
        caminho_a: Path,
        caminho_b: Path,
        coletar_detalhes: bool = False,
        rotulo_a: str | None = None,
        rotulo_b: str | None = None,
    ) -> ResultadoComparacao:
        ambos_xlsx = self._eh_xlsx(caminho_a) and self._eh_xlsx(caminho_b)
        if ambos_xlsx:
            return self.comparador_xlsx.comparar(
                caminho_a,
                caminho_b,
                coletar_detalhes=coletar_detalhes,
                rotulo_a=rotulo_a,
                rotulo_b=rotulo_b,
            )

        if self._eh_xlsx(caminho_a) != self._eh_xlsx(caminho_b):
            notas = (
                f"Formatos distintos: {caminho_a.suffix or '(sem ext)'} vs "
                f"{caminho_b.suffix or '(sem ext)'}",
            )
            return ResultadoComparacao(
                arquivo_a=caminho_a,
                arquivo_b=caminho_b,
                sao_iguais=False,
                notas_debug=notas if coletar_detalhes else (),
                rotulo_a=rotulo_a,
                rotulo_b=rotulo_b,
            )

        return self.comparador_binario.comparar(
            caminho_a,
            caminho_b,
            coletar_detalhes=coletar_detalhes,
            rotulo_a=rotulo_a,
            rotulo_b=rotulo_b,
        )

    def comparar_lote(
        self,
        pares: Sequence[tuple[Path, Path]],
        coletar_detalhes: bool = False,
    ) -> list[ResultadoComparacao]:
        return [
            self.comparar(a, b, coletar_detalhes=coletar_detalhes)
            for a, b in pares
        ]

    def _agrupar_xlsx(self, arquivos_xlsx: Sequence[Path]) -> dict[Path, object]:
        baldes: dict[tuple[tuple[str, int], ...], list[Path]] = {}
        for arq in arquivos_xlsx:
            manifesto = self.comparador_xlsx.manifesto_partes(arq)
            baldes.setdefault(manifesto, []).append(arq)

        assinaturas: dict[Path, object] = {}
        for manifesto, candidatos in baldes.items():
            if len(candidatos) == 1:
                assinaturas[candidatos[0]] = ("XLSX_M", manifesto)
            elif len(candidatos) == 2:
                a, b = candidatos
                if self.comparador_xlsx.comparar(a, b, coletar_detalhes=False).sao_iguais:
                    chave = ("XLSX_P", manifesto, a)
                    assinaturas[a] = chave
                    assinaturas[b] = chave
                else:
                    assinaturas[a] = ("XLSX_U", a)
                    assinaturas[b] = ("XLSX_U", b)
            else:
                for arq in candidatos:
                    assinaturas[arq] = (
                        "XLSX_H",
                        manifesto,
                        self.comparador_xlsx.hash_conteudo(arq),
                    )
        return assinaturas

    def _agrupar_gerais(self, arquivos_gerais: Sequence[Path]) -> dict[Path, object]:
        baldes_tam: dict[int, list[Path]] = {}
        for arq in arquivos_gerais:
            tam = arq.stat().st_size
            baldes_tam.setdefault(tam, []).append(arq)

        assinaturas: dict[Path, object] = {}
        para_hash: list[Path] = []
        for tam, candidatos in baldes_tam.items():
            if len(candidatos) == 1:
                assinaturas[candidatos[0]] = ("BIN_T", tam, candidatos[0])
            elif len(candidatos) == 2:
                a, b = candidatos
                if self.comparador_binario.sao_identicos_bytes(a, b):
                    chave = ("BIN_P", tam, a)
                    assinaturas[a] = chave
                    assinaturas[b] = chave
                else:
                    assinaturas[a] = ("BIN_U", a)
                    assinaturas[b] = ("BIN_U", b)
            else:
                para_hash.extend(candidatos)

        if para_hash:
            hashes = self.provedor_hash.calcular_lote(para_hash)
            for arq in para_hash:
                assinaturas[arq] = ("BIN_H", arq.stat().st_size, hashes[arq])

        return assinaturas

    def analisar_diretorio(
        self,
        diretorio: Path,
        arquivos: Sequence[Path],
        coletar_detalhes: bool = False,
    ) -> AnaliseDiretorio:
        """Agrupa arquivos XLSX e gerais em O(N) evitando comparações redundantes."""
        arquivos_xlsx = [a for a in arquivos if self._eh_xlsx(a)]
        arquivos_gerais = [a for a in arquivos if not self._eh_xlsx(a)]

        assinaturas: dict[Path, object] = {}
        if arquivos_xlsx:
            assinaturas.update(self._agrupar_xlsx(arquivos_xlsx))
        if arquivos_gerais:
            assinaturas.update(self._agrupar_gerais(arquivos_gerais))

        grupos_mapa: dict[object, list[Path]] = {}
        ordem_chaves: list[object] = []
        for arq in arquivos:
            chave = assinaturas[arq]
            if chave not in grupos_mapa:
                grupos_mapa[chave] = []
                ordem_chaves.append(chave)
            grupos_mapa[chave].append(arq)

        grupos: list[GrupoConteudo] = []
        grupo_por_arquivo: dict[Path, GrupoConteudo] = {}
        for idx_grupo, chave in enumerate(ordem_chaves, start=1):
            rep = grupos_mapa[chave][0]
            categoria = rep.suffix.lower() or "(sem ext)"
            grupo = GrupoConteudo(
                grupo_id=idx_grupo,
                categoria=categoria,
                arquivos=tuple(grupos_mapa[chave]),
            )
            grupos.append(grupo)
            for arq in grupo.arquivos:
                grupo_por_arquivo[arq] = grupo

        entradas = tuple(
            EntradaDiretorio(
                indice_base=idx,
                arquivo=arq,
                grupo_id=grupo_por_arquivo[arq].grupo_id,
                total_no_grupo=len(grupo_por_arquivo[arq].arquivos),
            )
            for idx, arq in enumerate(arquivos, start=1)
        )

        diferencas_grupos: list[ResultadoComparacao] = []
        if coletar_detalhes and len(grupos) > 1:
            grupos_por_categoria: dict[str, list[GrupoConteudo]] = {}
            for g in grupos:
                grupos_por_categoria.setdefault(g.categoria, []).append(g)

            for lista_grupos in grupos_por_categoria.values():
                if len(lista_grupos) < 2:
                    continue
                for pos_a in range(len(lista_grupos)):
                    for pos_b in range(pos_a + 1, len(lista_grupos)):
                        ga = lista_grupos[pos_a]
                        gb = lista_grupos[pos_b]
                        diferencas_grupos.append(
                            self.comparar(
                                ga.representante,
                                gb.representante,
                                coletar_detalhes=True,
                                rotulo_a=f"Grupo {ga.grupo_id} ({len(ga.arquivos)} arq.)",
                                rotulo_b=f"Grupo {gb.grupo_id} ({len(gb.arquivos)} arq.)",
                            )
                        )

        return AnaliseDiretorio(
            diretorio=diretorio,
            entradas=entradas,
            grupos=tuple(grupos),
            diferencas_grupos=tuple(diferencas_grupos),
        )


# ---------------------------------------------------------------------------
# Camada de apresentação (tabelas e painéis com bordas arredondadas)
# ---------------------------------------------------------------------------


class EstiloTerminal:
    """Gerencia cores ANSI de forma segura para terminais e redirecionamentos."""

    RESET: ClassVar[str] = "\033[0m"
    NEGRITO: ClassVar[str] = "\033[1m"
    ATENUADO: ClassVar[str] = "\033[2m"
    VERMELHO: ClassVar[str] = "\033[31m"
    VERDE: ClassVar[str] = "\033[32m"
    AMARELO: ClassVar[str] = "\033[33m"
    CIANO: ClassVar[str] = "\033[36m"

    def __init__(self, habilitado: bool | None = None) -> None:
        if habilitado is None:
            habilitado = sys.stdout.isatty() and "NO_COLOR" not in os.environ
        self.habilitado = habilitado

    def aplicar(self, texto: str, *codigos: str) -> str:
        if not self.habilitado or not codigos or not texto:
            return texto
        return f"{''.join(codigos)}{texto}{self.RESET}"

    @staticmethod
    def largura_terminal(padrao: int = 112, minimo: int = 68) -> int:
        return max(minimo, shutil.get_terminal_size((padrao, 24)).columns)

    def largura_painel_padrao(self) -> int:
        return min(self.largura_terminal(), 120)


@dataclass(frozen=True)
class CelulaTexto:
    """Representa uma célula de tabela com texto plano e estilo opcional."""

    texto: str
    estilos: tuple[str, ...] = ()


@dataclass(frozen=True)
class ColunaTabela:
    """Define a configuração de uma coluna na tabela arredondada."""

    titulo: str
    alinhamento: Literal["left", "right"] = "left"
    flexivel: bool = False
    largura_minima: int = 1


class TabelaArredondada:
    """Renderizador genérico de tabelas e painéis com bordas arredondadas."""

    CANTO_SE: ClassVar[str] = "╭"
    CANTO_SD: ClassVar[str] = "╮"
    CANTO_IE: ClassVar[str] = "╰"
    CANTO_ID: ClassVar[str] = "╯"
    HORIZ: ClassVar[str] = "─"
    VERT: ClassVar[str] = "│"
    CRUZ_SUP: ClassVar[str] = "┬"
    CRUZ_INF: ClassVar[str] = "┴"
    CRUZ_ESQ: ClassVar[str] = "├"
    CRUZ_DIR: ClassVar[str] = "┤"
    CRUZ_CEN: ClassVar[str] = "┼"

    def __init__(
        self,
        colunas: Sequence[ColunaTabela],
        estilo: EstiloTerminal,
        titulo: str | None = None,
        largura_maxima: int | None = None,
        largura_minima_total: int | None = None,
    ) -> None:
        if not colunas:
            raise ValueError("a tabela precisa de pelo menos uma coluna")
        self.colunas = list(colunas)
        self.estilo = estilo
        self.titulo = titulo
        self.largura_maxima = largura_maxima or estilo.largura_terminal()
        self.largura_minima_total = min(
            largura_minima_total or 0,
            self.largura_maxima,
        )
        self.linhas: list[list[CelulaTexto]] = []
        self._separadores: set[int] = set()

    def adicionar_linha(self, *celulas: str | CelulaTexto) -> None:
        if len(celulas) != len(self.colunas):
            raise ValueError("quantidade de células diferente do número de colunas")
        self.linhas.append(
            [
                c if isinstance(c, CelulaTexto) else CelulaTexto(c)
                for c in celulas
            ]
        )

    def adicionar_separador(self) -> None:
        """Insere separador horizontal antes da próxima linha adicionada."""
        if self.linhas:
            self._separadores.add(len(self.linhas))

    @staticmethod
    def _quebrar_linha(texto: str, largura: int) -> list[str]:
        if largura <= 1:
            return [texto[:1]] if texto else [""]
        if texto == "":
            return [""]

        prefixo = len(texto) - len(texto.lstrip(" "))
        restante = texto.lstrip(" ")
        sub_indent = " " * prefixo
        if restante.startswith("• "):
            sub_indent += "  "
        elif (ponto := restante.find(". ")) != -1 and restante[:ponto].isdigit():
            sub_indent += " " * (ponto + 2)

        if len(sub_indent) >= largura - 4:
            sub_indent = " " * min(prefixo, max(largura // 4, 0))

        partes = textwrap.wrap(
            texto,
            width=largura,
            subsequent_indent=sub_indent,
            break_long_words=True,
            break_on_hyphens=False,
            drop_whitespace=False,
        )
        return [p.rstrip() for p in partes] if partes else [""]

    def _calcular_larguras(self) -> list[int]:
        num_cols = len(self.colunas)
        overhead = 3 * num_cols + 1
        disponivel = max(self.largura_maxima - overhead, num_cols * 4)

        naturais: list[int] = []
        for idx, col in enumerate(self.colunas):
            maior = max(len(col.titulo), col.largura_minima)
            for linha in self.linhas:
                for sublinha in linha[idx].texto.splitlines() or [""]:
                    maior = max(maior, len(sublinha))
            naturais.append(maior)

        larguras = list(naturais)
        if sum(larguras) > disponivel:
            fixas = sum(
                w for col, w in zip(self.colunas, larguras) if not col.flexivel
            )
            indices_flex = [i for i, col in enumerate(self.colunas) if col.flexivel]
            if not indices_flex:
                indices_flex = list(range(num_cols))
                fixas = 0

            espaco_flex = max(disponivel - fixas, len(indices_flex) * 8)
            soma_nat_flex = sum(naturais[i] for i in indices_flex) or 1
            atribuido = 0
            for pos, i in enumerate(indices_flex):
                if pos == len(indices_flex) - 1:
                    larguras[i] = max(8, espaco_flex - atribuido)
                else:
                    fatia = max(8, (espaco_flex * naturais[i]) // soma_nat_flex)
                    larguras[i] = fatia
                    atribuido += fatia

        largura_total_atual = sum(larguras) + overhead
        alvo_externo = max(
            self.largura_minima_total,
            min((len(self.titulo) + 4) if self.titulo else 0, self.largura_maxima),
        )
        if largura_total_atual < alvo_externo:
            alvo_idx = next(
                (i for i in reversed(range(num_cols)) if self.colunas[i].flexivel),
                num_cols - 1,
            )
            larguras[alvo_idx] += alvo_externo - largura_total_atual

        return larguras

    def _alinhar(self, texto: str, largura: int, alinhamento: str) -> str:
        if alinhamento == "right":
            return texto.rjust(largura)
        return texto.ljust(largura)

    def _borda(self, larguras: Sequence[int], esq: str, meio: str, dir_: str) -> str:
        segmentos = [self.HORIZ * (w + 2) for w in larguras]
        return self.estilo.aplicar(f"{esq}{meio.join(segmentos)}{dir_}", EstiloTerminal.ATENUADO)

    def _barra_vertical(self) -> str:
        return self.estilo.aplicar(self.VERT, EstiloTerminal.ATENUADO)

    def renderizar(self, exibir_cabecalho: bool = True) -> str:
        larguras = self._calcular_larguras()
        largura_interna = sum(w + 2 for w in larguras) + (len(larguras) - 1)
        barra = self._barra_vertical()
        saida: list[str] = []

        if self.titulo:
            saida.append(self._borda([largura_interna - 2], self.CANTO_SE, self.HORIZ, self.CANTO_SD))
            for sub in self._quebrar_linha(self.titulo, largura_interna - 2):
                conteudo = self.estilo.aplicar(
                    sub.ljust(largura_interna - 2),
                    EstiloTerminal.NEGRITO,
                    EstiloTerminal.CIANO,
                )
                saida.append(f"{barra} {conteudo} {barra}")
            saida.append(self._borda(larguras, self.CRUZ_ESQ, self.CRUZ_SUP, self.CRUZ_DIR))
        else:
            saida.append(self._borda(larguras, self.CANTO_SE, self.CRUZ_SUP, self.CANTO_SD))

        if exibir_cabecalho:
            cabecalhos = []
            for col, w in zip(self.colunas, larguras):
                texto_col = self._alinhar(col.titulo, w, col.alinhamento)
                cabecalhos.append(
                    f" {self.estilo.aplicar(texto_col, EstiloTerminal.NEGRITO)} "
                )
            saida.append(f"{barra}{barra.join(cabecalhos)}{barra}")
            saida.append(self._borda(larguras, self.CRUZ_ESQ, self.CRUZ_CEN, self.CRUZ_DIR))

        for pos_linha, linha in enumerate(self.linhas):
            if pos_linha in self._separadores:
                saida.append(self._borda(larguras, self.CRUZ_ESQ, self.CRUZ_CEN, self.CRUZ_DIR))

            colunas_quebradas: list[list[str]] = []
            for celula, w in zip(linha, larguras):
                sublinhas: list[str] = []
                for bruta in celula.texto.splitlines() or [""]:
                    sublinhas.extend(self._quebrar_linha(bruta, w))
                colunas_quebradas.append(sublinhas)

            altura = max(len(c) for c in colunas_quebradas)
            for linha_idx in range(altura):
                partes_linha: list[str] = []
                for col, celula, sublinhas, w in zip(
                    self.colunas, linha, colunas_quebradas, larguras
                ):
                    bruto = sublinhas[linha_idx] if linha_idx < len(sublinhas) else ""
                    alinhado = self._alinhar(bruto, w, col.alinhamento)
                    estilizado = self.estilo.aplicar(alinhado, *celula.estilos)
                    partes_linha.append(f" {estilizado} ")
                saida.append(f"{barra}{barra.join(partes_linha)}{barra}")

        saida.append(self._borda(larguras, self.CANTO_IE, self.CRUZ_INF, self.CANTO_ID))
        return "\n".join(saida)

    @classmethod
    def painel(
        cls,
        titulo: str,
        linhas_corpo: Sequence[str | CelulaTexto],
        estilo: EstiloTerminal,
        largura_minima_total: int | None = None,
    ) -> str:
        """Cria um painel de coluna única reutilizando a mesma borda arredondada."""
        tabela = cls(
            colunas=[ColunaTabela("", flexivel=True)],
            estilo=estilo,
            titulo=titulo,
            largura_minima_total=largura_minima_total,
        )
        for linha in linhas_corpo:
            tabela.adicionar_linha(linha)
        return tabela.renderizar(exibir_cabecalho=False)


class FormatadorSaida:
    """Formata análises, comparações e inspeções com visual unificado."""

    def __init__(self, estilo: EstiloTerminal | None = None) -> None:
        self.estilo = estilo or EstiloTerminal()

    def _celula_status(self, sao_iguais: bool) -> CelulaTexto:
        if sao_iguais:
            return CelulaTexto("✓ iguais", (EstiloTerminal.VERDE, EstiloTerminal.NEGRITO))
        return CelulaTexto("✗ DIFERENTES", (EstiloTerminal.VERMELHO, EstiloTerminal.NEGRITO))

    @staticmethod
    def _ordenar_resultados(
        resultados: Sequence[ResultadoComparacao],
        criterio: str,
    ) -> list[ResultadoComparacao]:
        if len(resultados) <= 1 and criterio == "nome":
            return list(resultados)

        if criterio == "status":
            return sorted(
                resultados,
                key=lambda r: (
                    r.sao_iguais,
                    OrdenadorCaminhos.chave_arquivo(r.arquivo_a),
                    OrdenadorCaminhos.chave_arquivo(r.arquivo_b),
                ),
            )
        if criterio == "tamanho":
            return sorted(
                resultados,
                key=lambda r: (
                    OrdenadorCaminhos.tamanho_bytes(r.arquivo_a),
                    OrdenadorCaminhos.tamanho_bytes(r.arquivo_b),
                    OrdenadorCaminhos.chave_arquivo(r.arquivo_a),
                    OrdenadorCaminhos.chave_arquivo(r.arquivo_b),
                ),
            )
        if criterio == "data":
            return sorted(
                resultados,
                key=lambda r: (
                    -OrdenadorCaminhos.mtime_ns(r.arquivo_a),
                    -OrdenadorCaminhos.mtime_ns(r.arquivo_b),
                    OrdenadorCaminhos.chave_arquivo(r.arquivo_a),
                    OrdenadorCaminhos.chave_arquivo(r.arquivo_b),
                ),
            )
        return sorted(
            resultados,
            key=lambda r: (
                OrdenadorCaminhos.chave_arquivo(r.arquivo_a),
                OrdenadorCaminhos.chave_arquivo(r.arquivo_b),
            ),
        )

    @staticmethod
    def _ordenar_entradas_diretorio(
        entradas: Sequence[EntradaDiretorio],
        criterio: str,
    ) -> list[EntradaDiretorio]:
        if criterio == "status":
            return sorted(
                entradas,
                key=lambda e: (
                    e.total_no_grupo > 1,
                    e.grupo_id,
                    OrdenadorCaminhos.chave_arquivo(e.arquivo),
                ),
            )
        if criterio == "tamanho":
            return sorted(
                entradas,
                key=lambda e: (
                    OrdenadorCaminhos.tamanho_bytes(e.arquivo),
                    OrdenadorCaminhos.chave_arquivo(e.arquivo),
                ),
            )
        if criterio == "data":
            return sorted(
                entradas,
                key=lambda e: (
                    -OrdenadorCaminhos.mtime_ns(e.arquivo),
                    OrdenadorCaminhos.chave_arquivo(e.arquivo),
                ),
            )
        return list(entradas)

    @staticmethod
    def _filtrar_resultados(
        resultados: Sequence[ResultadoComparacao],
        filtro: Literal["todos", "diferentes", "iguais"],
    ) -> list[ResultadoComparacao]:
        if filtro == "diferentes":
            return [r for r in resultados if not r.sao_iguais]
        if filtro == "iguais":
            return [r for r in resultados if r.sao_iguais]
        return list(resultados)

    def _painel_vazio(self, titulo: str, mensagem: str, positivo: bool) -> str:
        cor = EstiloTerminal.VERDE if positivo else EstiloTerminal.AMARELO
        return TabelaArredondada.painel(
            titulo=titulo,
            linhas_corpo=[CelulaTexto(f"  {mensagem}", (cor, EstiloTerminal.NEGRITO))],
            estilo=self.estilo,
            largura_minima_total=self.estilo.largura_painel_padrao(),
        )

    def _celula_grupo(self, entrada: EntradaDiretorio) -> CelulaTexto:
        if entrada.total_no_grupo > 1:
            cor = EstiloTerminal.VERDE if entrada.grupo_id % 2 == 1 else EstiloTerminal.CIANO
            return CelulaTexto(
                f"● G{entrada.grupo_id} ({entrada.total_no_grupo} iguais)",
                (cor, EstiloTerminal.NEGRITO),
            )
        return CelulaTexto(
            f"◆ G{entrada.grupo_id} (único)",
            (EstiloTerminal.AMARELO, EstiloTerminal.NEGRITO),
        )

    def formatar_analise_diretorio(
        self,
        analise: AnaliseDiretorio,
        debug: bool = False,
        ordenar: str = "nome",
        filtro: Literal["todos", "diferentes", "iguais"] = "todos",
    ) -> str:
        largura_alvo = self.estilo.largura_painel_padrao()
        ordenadas = self._ordenar_entradas_diretorio(analise.entradas, ordenar)

        if filtro == "iguais":
            exibidas = [e for e in ordenadas if e.total_no_grupo > 1]
        elif filtro == "diferentes":
            grupos_vistos: set[int] = set()
            exibidas = []
            if len(analise.grupos) > 1:
                for e in ordenadas:
                    if e.grupo_id not in grupos_vistos:
                        grupos_vistos.add(e.grupo_id)
                        exibidas.append(e)
        else:
            exibidas = ordenadas

        total_arq = len(analise.entradas)
        total_grp = len(analise.grupos)
        dir_label = str(analise.diretorio).rstrip("/") + "/"
        titulo_base = (
            f"Análise de Arquivos — Diretório: {dir_label} "
            f"({total_arq} arquivo(s) · {total_grp} grupo(s) distinto(s))"
        )

        blocos: list[str] = []

        if not exibidas:
            if filtro == "diferentes":
                blocos.append(
                    self._painel_vazio(
                        titulo_base,
                        f"✓ Todos os {total_arq} arquivos possuem conteúdo idêntico.",
                        positivo=True,
                    )
                )
            else:
                blocos.append(
                    self._painel_vazio(
                        titulo_base,
                        f"✗ Nenhum arquivo possui par idêntico ({total_arq} arquivos únicos).",
                        positivo=False,
                    )
                )
        else:
            sufixos = {
                "todos": "",
                "diferentes": " · representantes distintos",
                "iguais": " · apenas com cópia idêntica",
            }
            tabela = TabelaArredondada(
                colunas=[
                    ColunaTabela("#", alinhamento="right", largura_minima=2),
                    ColunaTabela("Arquivo", flexivel=True),
                    ColunaTabela("Tamanho", alinhamento="right", largura_minima=9),
                    ColunaTabela("Modificado", largura_minima=16),
                    ColunaTabela("Grupo", largura_minima=15),
                ],
                estilo=self.estilo,
                titulo=f"{titulo_base}{sufixos[filtro]}",
                largura_minima_total=largura_alvo,
            )

            ext_anterior: str | None = None
            agrupar_extensao = ordenar == "nome"
            for e in exibidas:
                ext_atual = e.arquivo.suffix.lower()
                if agrupar_extensao and ext_anterior is not None and ext_atual != ext_anterior:
                    tabela.adicionar_separador()
                ext_anterior = ext_atual

                tabela.adicionar_linha(
                    str(e.indice_base),
                    e.arquivo.name,
                    OrdenadorCaminhos.formatar_tamanho(e.arquivo),
                    OrdenadorCaminhos.formatar_data(e.arquivo),
                    self._celula_grupo(e),
                )

            blocos.append(tabela.renderizar())

        if debug and analise.diferencas_grupos:
            for idx, res in enumerate(analise.diferencas_grupos, start=1):
                blocos.append(self._formatar_detalhe_debug(idx, res, largura_alvo))

        return "\n\n".join(blocos)

    def formatar_comparacoes(
        self,
        resultados: Sequence[ResultadoComparacao],
        debug: bool = False,
        ordenar: str = "nome",
        filtro: Literal["todos", "diferentes", "iguais"] = "todos",
        titulo_custom: str | None = None,
        usar_nome_curto: bool = False,
    ) -> str:
        largura_alvo = self.estilo.largura_painel_padrao()
        resultados_ordenados = self._ordenar_resultados(resultados, ordenar)
        exibidos = self._filtrar_resultados(resultados_ordenados, filtro)
        blocos: list[str] = []

        if not exibidos:
            if filtro == "diferentes":
                blocos.append(
                    self._painel_vazio(
                        titulo_custom or "Comparação de Arquivos",
                        f"✓ Nenhuma diferença encontrada ({len(resultados)} par(es) verificado(s)).",
                        positivo=True,
                    )
                )
            else:
                blocos.append(
                    self._painel_vazio(
                        titulo_custom or "Comparação de Arquivos",
                        f"✗ Nenhum par idêntico encontrado ({len(resultados)} par(es) verificado(s)).",
                        positivo=False,
                    )
                )
        else:
            rotulos_filtro = {
                "todos": "",
                "diferentes": " · apenas diferentes",
                "iguais": " · apenas iguais",
            }
            colunas = [
                ColunaTabela("#", alinhamento="right", largura_minima=2),
                ColunaTabela("Status", largura_minima=12),
                ColunaTabela("Arquivo A", flexivel=True),
                ColunaTabela("Arquivo B", flexivel=True),
                ColunaTabela("Tam. A", alinhamento="right", largura_minima=8),
                ColunaTabela("Tam. B", alinhamento="right", largura_minima=8),
            ]
            if debug:
                colunas.extend(
                    [
                        ColunaTabela("Só A", alinhamento="right", largura_minima=4),
                        ColunaTabela("Só B", alinhamento="right", largura_minima=4),
                        ColunaTabela("Dif.", alinhamento="right", largura_minima=4),
                    ]
                )

            base_titulo = titulo_custom or "Comparação de Arquivos"
            tabela = TabelaArredondada(
                colunas=colunas,
                estilo=self.estilo,
                titulo=f"{base_titulo} ({len(exibidos)}/{len(resultados)} par(es)){rotulos_filtro[filtro]}",
                largura_minima_total=largura_alvo,
            )

            agrupar_visualmente = (
                ordenar == "nome" and len({r.arquivo_a for r in exibidos}) > 1
            )
            arquivo_a_anterior: Path | None = None

            for idx, res in enumerate(exibidos, start=1):
                if (
                    agrupar_visualmente
                    and arquivo_a_anterior is not None
                    and res.arquivo_a != arquivo_a_anterior
                ):
                    tabela.adicionar_separador()
                arquivo_a_anterior = res.arquivo_a

                nome_a = res.arquivo_a.name if usar_nome_curto else str(res.arquivo_a)
                nome_b = res.arquivo_b.name if usar_nome_curto else str(res.arquivo_b)
                linha: list[str | CelulaTexto] = [
                    str(idx),
                    self._celula_status(res.sao_iguais),
                    nome_a,
                    nome_b,
                    OrdenadorCaminhos.formatar_tamanho(res.arquivo_a),
                    OrdenadorCaminhos.formatar_tamanho(res.arquivo_b),
                ]
                if debug:
                    linha.extend(
                        [
                            str(len(res.exclusivas_a)),
                            str(len(res.exclusivas_b)),
                            str(len(res.diferentes)),
                        ]
                    )
                tabela.adicionar_linha(*linha)

            blocos.append(tabela.renderizar())

        if debug:
            for idx, res in enumerate(exibidos, start=1):
                if not res.sao_iguais:
                    blocos.append(self._formatar_detalhe_debug(idx, res, largura_alvo))

        return "\n\n".join(blocos)

    def _formatar_detalhe_debug(
        self,
        indice: int,
        res: ResultadoComparacao,
        largura_alvo: int,
    ) -> str:
        tam_a = OrdenadorCaminhos.formatar_tamanho(res.arquivo_a)
        tam_b = OrdenadorCaminhos.formatar_tamanho(res.arquivo_b)
        nome_a = res.rotulo_a or "Arquivo A"
        nome_b = res.rotulo_b or "Arquivo B"

        corpo: list[str | CelulaTexto] = [
            CelulaTexto(f"  {nome_a}: {res.arquivo_a} ({tam_a})", (EstiloTerminal.ATENUADO,)),
            CelulaTexto(f"  {nome_b}: {res.arquivo_b} ({tam_b})", (EstiloTerminal.ATENUADO,)),
        ]

        if res.notas_debug:
            corpo.append("")
            corpo.append(
                CelulaTexto(
                    "  Diagnóstico:",
                    (EstiloTerminal.NEGRITO, EstiloTerminal.AMARELO),
                )
            )
            for nota in res.notas_debug:
                corpo.append(f"    • {nota}")

        grupos = (
            (f"Exclusivos em {nome_a}", res.exclusivas_a, EstiloTerminal.AMARELO),
            (f"Exclusivos em {nome_b}", res.exclusivas_b, EstiloTerminal.AMARELO),
            ("Conteúdo diferente", res.diferentes, EstiloTerminal.VERMELHO),
        )
        for titulo_grupo, itens, cor in grupos:
            if not itens:
                continue
            corpo.append("")
            corpo.append(
                CelulaTexto(
                    f"  {titulo_grupo} ({len(itens)}):",
                    (EstiloTerminal.NEGRITO, cor),
                )
            )
            for item in itens:
                corpo.append(f"    • {item}")

        titulo_painel = (
            f"Detalhes {res.rotulo_a} × {res.rotulo_b} — DIFERENTES"
            if res.rotulo_a and res.rotulo_b
            else f"Detalhes Par #{indice} — DIFERENTES"
        )
        return TabelaArredondada.painel(
            titulo=titulo_painel,
            linhas_corpo=corpo,
            estilo=self.estilo,
            largura_minima_total=largura_alvo,
        )

    def formatar_infos(self, infos: Sequence[InfoArquivo]) -> str:
        largura_alvo = self.estilo.largura_painel_padrao()
        blocos: list[str] = []
        for info in infos:
            tam = OrdenadorCaminhos.formatar_tamanho(info.arquivo)

            if info.detalhes and not info.abas:
                linhas_det = [f"  {chave}: {valor}" for chave, valor in info.detalhes]
                blocos.append(
                    TabelaArredondada.painel(
                        titulo=f"INFO: {info.arquivo} ({tam})",
                        linhas_corpo=linhas_det,
                        estilo=self.estilo,
                        largura_minima_total=largura_alvo,
                    )
                )
                continue

            tabela_abas = TabelaArredondada(
                colunas=[
                    ColunaTabela("#", alinhamento="right", largura_minima=2),
                    ColunaTabela("Aba / Tabela", flexivel=True),
                    ColunaTabela("Linhas", alinhamento="right", largura_minima=6),
                    ColunaTabela("Dados", alinhamento="right", largura_minima=5),
                    ColunaTabela("Colunas", alinhamento="right", largura_minima=7),
                ],
                estilo=self.estilo,
                titulo=f"INFO: {info.arquivo} ({tam})",
                largura_minima_total=largura_alvo,
            )
            if info.abas:
                for idx, aba in enumerate(info.abas, start=1):
                    tabela_abas.adicionar_linha(
                        str(idx),
                        aba.nome,
                        str(aba.numero_linhas),
                        str(aba.linhas_dados),
                        str(aba.numero_colunas),
                    )
            else:
                tabela_abas.adicionar_linha("-", "(nenhuma aba)", "0", "0", "0")

            blocos.append(tabela_abas.renderizar())

            if info.abas:
                corpo_colunas: list[str | CelulaTexto] = []
                for idx, aba in enumerate(info.abas, start=1):
                    if idx > 1:
                        corpo_colunas.append("")
                    corpo_colunas.append(
                        CelulaTexto(
                            f'  Aba {idx}: "{aba.nome}" ({aba.numero_colunas} coluna(s))',
                            (EstiloTerminal.NEGRITO, EstiloTerminal.AMARELO),
                        )
                    )
                    if aba.nomes_colunas:
                        for col_idx, nome_col in enumerate(aba.nomes_colunas, start=1):
                            corpo_colunas.append(f"    {col_idx}. {nome_col}")
                    else:
                        corpo_colunas.append(
                            CelulaTexto("    (nenhuma coluna encontrada)", (EstiloTerminal.ATENUADO,))
                        )

                blocos.append(
                    TabelaArredondada.painel(
                        titulo=f"Colunas — {info.arquivo.name}",
                        linhas_corpo=corpo_colunas,
                        estilo=self.estilo,
                        largura_minima_total=largura_alvo,
                    )
                )

        return "\n\n".join(blocos)


# ---------------------------------------------------------------------------
# Resolução de caminhos e CLI
# ---------------------------------------------------------------------------


class ResolvedorCaminhos:
    """Resolve caminhos recebidos na CLI em arquivos e pares de comparação."""

    @staticmethod
    def normalizar_extensoes(extensoes: Sequence[str] | None) -> frozenset[str] | None:
        if not extensoes:
            return None
        resultado: set[str] = set()
        for item in extensoes:
            for pedaco in item.split(","):
                limpo = pedaco.strip().lower()
                if not limpo:
                    continue
                if not limpo.startswith("."):
                    limpo = f".{limpo}"
                resultado.add(limpo)
        return frozenset(resultado) if resultado else None

    @classmethod
    def _validar_existencia(cls, caminho: Path) -> None:
        if not caminho.exists():
            raise FileNotFoundError(f"caminho não encontrado: {caminho}")

    @classmethod
    def listar_arquivos(
        cls,
        diretorio: Path,
        extensoes: frozenset[str] | None = None,
    ) -> list[Path]:
        """Lista arquivos regulares de um diretório (ignorando subdiretórios)."""
        return sorted(
            (
                item
                for item in diretorio.iterdir()
                if item.is_file()
                and (extensoes is None or item.suffix.lower() in extensoes)
            ),
            key=OrdenadorCaminhos.chave_arquivo,
        )

    @classmethod
    def coletar_arquivos(
        cls,
        caminhos: Sequence[Path],
        extensoes: frozenset[str] | None = None,
    ) -> list[Path]:
        """Coleta arquivos únicos envolvidos para inspeção (--info) ou referência."""
        arquivos: list[Path] = []
        vistos: set[Path] = set()

        for caminho in caminhos:
            cls._validar_existencia(caminho)
            itens = (
                cls.listar_arquivos(caminho, extensoes)
                if caminho.is_dir()
                else [caminho]
            )
            if caminho.is_dir() and not itens:
                raise FileNotFoundError(f"nenhum arquivo compatível encontrado em '{caminho}'")
            for item in itens:
                if item not in vistos:
                    vistos.add(item)
                    arquivos.append(item)
        return arquivos

    @classmethod
    def resolver_com_referencia(
        cls,
        referencia: Path,
        alvos: Sequence[Path],
        extensoes: frozenset[str] | None = None,
    ) -> list[tuple[Path, Path]]:
        """Compara um arquivo de referência contra os demais arquivos informados."""
        cls._validar_existencia(referencia)
        if referencia.is_dir():
            raise ValueError(
                f"--referencia (-r) exige um arquivo, não um diretório: {referencia}"
            )

        ref_resolvida = referencia.resolve()
        candidatos = cls.coletar_arquivos(alvos, extensoes)
        destinos = [item for item in candidatos if item.resolve() != ref_resolvida]
        if not destinos:
            raise ValueError(
                f"nenhum outro arquivo encontrado para comparar com '{referencia}'"
            )
        return [(referencia, destino) for destino in destinos]

    @classmethod
    def resolver_diretorio_unico(
        cls,
        diretorio: Path,
        extensoes: frozenset[str] | None = None,
    ) -> list[Path]:
        """Valida e lista arquivos de um único diretório para análise O(N)."""
        cls._validar_existencia(diretorio)
        if not diretorio.is_dir():
            raise NotADirectoryError(
                f"com um único argumento, informe um diretório: {diretorio}"
            )
        arquivos = cls.listar_arquivos(diretorio, extensoes)
        if len(arquivos) < 2:
            raise ValueError(
                f"são necessários pelo menos 2 arquivos em '{diretorio}' "
                f"para comparação entre si (encontrados: {len(arquivos)})"
            )
        return arquivos

    @classmethod
    def resolver_dois_caminhos(
        cls,
        caminho_a: Path,
        caminho_b: Path,
        extensoes: frozenset[str] | None = None,
    ) -> tuple[list[tuple[Path, Path]], bool]:
        """Resolve 2 arquivos ou 2 pastas; retorna (pares, sao_duas_pastas)."""
        if caminho_a.is_dir() and caminho_b.is_dir():
            nomes = sorted(
                {
                    p.name
                    for pasta in (caminho_a, caminho_b)
                    for p in cls.listar_arquivos(pasta, extensoes)
                },
                key=OrdenadorCaminhos.chave_arquivo,
            )
            if not nomes:
                raise FileNotFoundError(
                    f"nenhum arquivo encontrado em '{caminho_a}' nem em '{caminho_b}'"
                )
            return [(caminho_a / nome, caminho_b / nome) for nome in nomes], True

        if caminho_a.is_dir() or caminho_b.is_dir():
            raise ValueError(
                "não é possível comparar uma pasta com um arquivo; "
                "informe dois arquivos ou um único diretório"
            )

        cls._validar_existencia(caminho_a)
        cls._validar_existencia(caminho_b)
        return [(caminho_a, caminho_b)], False


class ExemplosAction(argparse.Action):
    """Ação do argparse para exibir exemplos de uso e encerrar."""

    def __init__(
        self,
        option_strings: Sequence[str],
        dest: str = argparse.SUPPRESS,
        default: str = argparse.SUPPRESS,
        help: str | None = None,
    ) -> None:
        super().__init__(
            option_strings=option_strings,
            dest=dest,
            default=default,
            nargs=0,
            help=help,
        )

    def __call__(
        self,
        parser: argparse.ArgumentParser,
        namespace: argparse.Namespace,
        values: object,
        option_string: str | None = None,
    ) -> None:
        print(AplicacaoCLI.EXEMPLOS)
        parser.exit(int(CodigoSaida.IGUAIS))


class AplicacaoCLI:
    """Orquestra a interface de linha de comando."""

    EXEMPLOS: ClassVar[str] = """Exemplos de uso:

  1) Comparar dois arquivos específicos (.xlsx, .csv, ou qualquer outro):
     comparar-xlsx.py relatorio_v1.xlsx relatorio_v2.xlsx
     comparar-xlsx.py dados_a.csv dados_b.csv

  2) Analisar e agrupar todos os arquivos de um diretório (O(N)):
     comparar-xlsx.py ./novo

  3) Filtrar por extensão específica (--extensao / -x):
     comparar-xlsx.py -x xlsx ./novo
     comparar-xlsx.py -x csv,xlsx ./novo

  4) Escolher algoritmo de hash para arquivos gerais (--algoritmo / -a):
     comparar-xlsx.py -a b3sum ./novo
     comparar-xlsx.py -a sha256 ./novo

  5) Comparar 1 arquivo de referência contra um diretório (--referencia / -r):
     comparar-xlsx.py -r ./novo/base.csv ./novo

  6) Ordenar por status, tamanho ou data (--ordenar / -o):
     comparar-xlsx.py -o status ./novo
     comparar-xlsx.py -o tamanho ./novo

  7) Filtrar apenas divergentes (-D) ou apenas idênticos (-I):
     comparar-xlsx.py -D ./novo
     comparar-xlsx.py -I ./novo

  8) Exibir detalhes das divergências (--debug / -d):
     comparar-xlsx.py -d ./novo

  9) Exibir estrutura (linhas, colunas, nomes das colunas ou hash) (--info / -i):
     comparar-xlsx.py -i planilha.xlsx
     comparar-xlsx.py -i dados.csv
     comparar-xlsx.py -i ./novo

 10) Comparar arquivos de mesmo nome entre duas pastas:
     comparar-xlsx.py ./pasta_a ./pasta_b

 11) Exibir estes exemplos:
     comparar-xlsx.py -e

Códigos de saída:
  0  Todos os arquivos comparados possuem conteúdo idêntico (ou consulta -i / -e)
  1  Foram encontradas diferenças entre ao menos um par de arquivos
  2  Erro de entrada, arquivo ausente/inválido ou quantidade insuficiente de arquivos
"""

    def __init__(self, formatador: FormatadorSaida | None = None) -> None:
        self.formatador = formatador or FormatadorSaida()

    def _criar_parser(self) -> argparse.ArgumentParser:
        parser = argparse.ArgumentParser(
            prog="comparar-xlsx.py",
            description="Compara planilhas XLSX (ignorando docProps/) e arquivos em geral (b3sum/hashlib).",
            usage="%(prog)s [-h] [-e] [-d] [-i] [-D | -I] [-x EXT] [-a ALG] [-o {nome,status,tamanho,data}] [-r REF] (dir_path | path_file_a path_file_b)",
        )
        parser.add_argument(
            "caminhos",
            nargs="*",
            type=Path,
            metavar="caminho",
            help="um diretório (dir_path) ou dois arquivos (path_file_a path_file_b)",
        )
        parser.add_argument(
            "-x",
            "--extensao",
            action="append",
            metavar="EXT",
            help="filtra extensões em diretórios (ex.: -x xlsx ou -x csv,xlsx)",
        )
        parser.add_argument(
            "-a",
            "--algoritmo",
            choices=("auto", "b3sum", "blake2b", "sha256", "sha512"),
            default="auto",
            help="hash para arquivos gerais (padrão: auto -> b3sum se disponível, senão blake2b)",
        )
        parser.add_argument(
            "-r",
            "--referencia",
            type=Path,
            metavar="ARQUIVO",
            help="compara um arquivo de referência contra os demais informados",
        )
        parser.add_argument(
            "-o",
            "--ordenar",
            choices=("nome", "status", "tamanho", "data"),
            default="nome",
            help="ordenação da tabela de exibição (padrão: nome)",
        )

        grupo_filtro = parser.add_mutually_exclusive_group()
        grupo_filtro.add_argument(
            "-D",
            "--apenas-diferentes",
            action="store_true",
            help="exibe apenas divergentes / representantes distintos",
        )
        grupo_filtro.add_argument(
            "-I",
            "--apenas-iguais",
            action="store_true",
            help="exibe apenas pares/arquivos com conteúdo idêntico",
        )

        parser.add_argument(
            "-d",
            "--debug",
            action="store_true",
            help="exibe detalhes XML (XLSX) ou hash/byte/linha divergente (gerais)",
        )
        parser.add_argument(
            "-i",
            "--info",
            action="store_true",
            help="exibe linhas, colunas e cabeçalhos (XLSX/CSV) ou metadados e hash",
        )
        parser.add_argument(
            "-e",
            "--exemplos",
            action=ExemplosAction,
            help="exibe exemplos práticos de uso e encerra",
        )
        return parser

    def _pode_comparar(
        self,
        caminhos: Sequence[Path],
        referencia: Path | None,
        extensoes: frozenset[str] | None,
    ) -> bool:
        if referencia is not None:
            return len(caminhos) >= 1
        if len(caminhos) == 2:
            return True
        if len(caminhos) == 1 and caminhos[0].is_dir():
            return len(ResolvedorCaminhos.listar_arquivos(caminhos[0], extensoes)) >= 2
        return False

    def executar(self, argv: Sequence[str] | None = None) -> int:
        parser = self._criar_parser()
        args = parser.parse_args(argv)

        if args.referencia is None and len(args.caminhos) not in (1, 2):
            parser.error(
                "informe <dir_path> ou <path_file_a> <path_file_b>. "
                "Use --exemplos (-e) para ver exemplos."
            )
        if args.referencia is not None and not args.caminhos:
            parser.error(
                "com --referencia (-r), informe pelo menos um diretório ou arquivo alvo."
            )

        filtro: Literal["todos", "diferentes", "iguais"] = (
            "diferentes"
            if args.apenas_diferentes
            else "iguais"
            if args.apenas_iguais
            else "todos"
        )
        extensoes = ResolvedorCaminhos.normalizar_extensoes(args.extensao)

        try:
            provedor_hash = FabricaHash.criar(args.algoritmo)
            comparador = ComparadorArquivos(provedor_hash=provedor_hash)
            secoes: list[str] = []

            if args.info:
                origem_info = (
                    [args.referencia, *args.caminhos]
                    if args.referencia is not None
                    else args.caminhos
                )
                arquivos_info = ResolvedorCaminhos.coletar_arquivos(origem_info, extensoes)
                infos = [
                    InspecionadorGeral.inspecionar(arq, provedor_hash)
                    for arq in arquivos_info
                ]
                secoes.append(self.formatador.formatar_infos(infos))

                if not self._pode_comparar(args.caminhos, args.referencia, extensoes):
                    print("\n\n".join(secoes))
                    return int(CodigoSaida.IGUAIS)

            if args.referencia is not None:
                pares = ResolvedorCaminhos.resolver_com_referencia(
                    args.referencia,
                    args.caminhos,
                    extensoes,
                )
                resultados = comparador.comparar_lote(
                    pares,
                    coletar_detalhes=args.debug,
                )
                secoes.append(
                    self.formatador.formatar_comparacoes(
                        resultados,
                        debug=args.debug,
                        ordenar=args.ordenar,
                        filtro=filtro,
                        titulo_custom=f"Comparação vs Referência: {args.referencia.name}",
                    )
                )
                houve_diferenca = any(not r.sao_iguais for r in resultados)
            elif len(args.caminhos) == 1:
                arquivos_dir = ResolvedorCaminhos.resolver_diretorio_unico(
                    args.caminhos[0],
                    extensoes,
                )
                analise = comparador.analisar_diretorio(
                    diretorio=args.caminhos[0],
                    arquivos=arquivos_dir,
                    coletar_detalhes=args.debug,
                )
                secoes.append(
                    self.formatador.formatar_analise_diretorio(
                        analise,
                        debug=args.debug,
                        ordenar=args.ordenar,
                        filtro=filtro,
                    )
                )
                houve_diferenca = analise.houve_diferenca
            else:
                pares, duas_pastas = ResolvedorCaminhos.resolver_dois_caminhos(
                    args.caminhos[0],
                    args.caminhos[1],
                    extensoes,
                )
                resultados = comparador.comparar_lote(
                    pares,
                    coletar_detalhes=args.debug,
                )
                titulo_duas_pastas = (
                    f"Comparação: {args.caminhos[0]} × {args.caminhos[1]}"
                    if duas_pastas
                    else None
                )
                secoes.append(
                    self.formatador.formatar_comparacoes(
                        resultados,
                        debug=args.debug,
                        ordenar=args.ordenar,
                        filtro=filtro,
                        titulo_custom=titulo_duas_pastas,
                        usar_nome_curto=duas_pastas,
                    )
                )
                houve_diferenca = any(not r.sao_iguais for r in resultados)
        except (OSError, zipfile.BadZipFile, ET.ParseError, expat.ExpatError, ValueError) as erro:
            print(f"erro: {erro}", file=sys.stderr)
            return int(CodigoSaida.ERRO)

        print("\n\n".join(secoes))
        return int(CodigoSaida.DIFERENTES if houve_diferenca else CodigoSaida.IGUAIS)


def main() -> int:
    app = AplicacaoCLI()
    return app.executar()


if __name__ == "__main__":
    sys.exit(main())