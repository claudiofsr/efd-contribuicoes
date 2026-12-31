#!/usr/bin/env python3
"""Compara planilhas XLSX pelo conteúdo, desconsiderando os metadados.

Um XLSX é um ZIP de partes XML. Os metadados (datas de criação, autor,
aplicativo) ficam em `docProps/`; todas as outras partes são comparadas byte a
byte, em blocos, sem carregar o arquivo inteiro na memória.

Uso:
    comparar_xlsx.py A.xlsx B.xlsx
    comparar_xlsx.py pasta_A pasta_B     # compara os .xlsx de mesmo nome

Saída: 0 = iguais, 1 = diferentes, 2 = erro (arquivo ausente ou inválido).
"""
import argparse
import sys
import zipfile
from pathlib import Path

METADADOS = "docProps/"
BLOCO = 1024 * 1024


def partes(arquivo: zipfile.ZipFile) -> set[str]:
    return {nome for nome in arquivo.namelist() if not nome.startswith(METADADOS)}


def mesma_parte(a: zipfile.ZipFile, b: zipfile.ZipFile, nome: str) -> bool:
    if a.getinfo(nome).file_size != b.getinfo(nome).file_size:
        return False
    with a.open(nome) as parte_a, b.open(nome) as parte_b:
        while bloco := parte_a.read(BLOCO):
            if bloco != parte_b.read(len(bloco)):
                return False
    return True


def diferencas(caminho_a: Path, caminho_b: Path) -> list[str]:
    with zipfile.ZipFile(caminho_a) as a, zipfile.ZipFile(caminho_b) as b:
        partes_a, partes_b = partes(a), partes(b)
        return (
            [f"só em {caminho_a}: {nome}" for nome in sorted(partes_a - partes_b)]
            + [f"só em {caminho_b}: {nome}" for nome in sorted(partes_b - partes_a)]
            + [
                f"difere: {nome}"
                for nome in sorted(partes_a & partes_b)
                if not mesma_parte(a, b, nome)
            ]
        )


def pares(a: Path, b: Path) -> list[tuple[Path, Path]]:
    if not (a.is_dir() and b.is_dir()):
        return [(a, b)]
    nomes = sorted({p.name for pasta in (a, b) for p in pasta.glob("*.xlsx")})
    if not nomes:
        raise FileNotFoundError(f"nenhum .xlsx em {a} nem em {b}")
    return [(a / nome, b / nome) for nome in nomes]


def main() -> int:
    opcoes = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    opcoes.add_argument("a", type=Path, help="planilha ou pasta")
    opcoes.add_argument("b", type=Path, help="planilha ou pasta")
    args = opcoes.parse_args()

    resultado = 0
    try:
        for a, b in pares(args.a, args.b):
            encontradas = diferencas(a, b)
            print(f"{'DIFERENTES' if encontradas else 'iguais'}: {a} x {b}")
            for diferenca in encontradas:
                print(f"  {diferenca}")
            resultado |= bool(encontradas)
    except (OSError, zipfile.BadZipFile) as erro:
        print(f"erro: {erro}", file=sys.stderr)
        return 2
    return int(resultado)


if __name__ == "__main__":
    sys.exit(main())
