#!/usr/bin/env python3
"""Comprueba los ficheros de data/MANIFEST.json (tamaño y SHA-256).

Uso:
    python scripts/check_data.py                  # comprueba el repo
    python scripts/check_data.py --raiz <ruta>    # comprueba una copia de seguridad

Cada entrada del manifiesto lleva "presente_en": ["repo"], ["copia"] o ambos.
Sin --raiz se comprueban las entradas del repo; con --raiz, las de la copia.
Salida por fichero: OK, MISSING, SIZE_MISMATCH o HASH_MISMATCH.
Código de salida 0 si todo es correcto, 1 si hay algún fallo.
"""
import argparse
import hashlib
import json
import sys
from pathlib import Path

RAIZ_REPO = Path(__file__).resolve().parent.parent
BLOQUE = 1024 * 1024


def sha256_fichero(ruta: Path) -> str:
    h = hashlib.sha256()
    with open(ruta, "rb") as f:
        while bloque := f.read(BLOQUE):
            h.update(bloque)
    return h.hexdigest()


def comprobar(entrada: dict, raiz: Path) -> str:
    ruta = raiz / entrada["ruta"]
    if not ruta.is_file():
        return "MISSING"
    if ruta.stat().st_size != entrada["tamano_bytes"]:
        return "SIZE_MISMATCH"
    if sha256_fichero(ruta) != entrada["sha256"]:
        return "HASH_MISMATCH"
    return "OK"


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--raiz", type=Path, default=None,
                    help="raíz de una copia de seguridad a comprobar (por defecto, el repo)")
    ap.add_argument("--manifiesto", type=Path, default=RAIZ_REPO / "data" / "MANIFEST.json",
                    help="ruta del manifiesto (por defecto data/MANIFEST.json del repo)")
    args = ap.parse_args()

    raiz = args.raiz.resolve() if args.raiz else RAIZ_REPO
    ambito = "copia" if args.raiz else "repo"
    manifiesto = json.loads(args.manifiesto.read_text(encoding="utf-8"))

    entradas = [e for e in manifiesto["ficheros"] if ambito in e.get("presente_en", ["repo", "copia"])]
    cuentas: dict[str, int] = {}
    for e in entradas:
        estado = comprobar(e, raiz)
        cuentas[estado] = cuentas.get(estado, 0) + 1
        print(f"{estado:14} {e['ruta']}")

    fallos = sum(n for k, n in cuentas.items() if k != "OK")
    resumen = ", ".join(f"{k}={n}" for k, n in sorted(cuentas.items()))
    print(f"\nRaíz: {raiz} ({ambito}) | {len(entradas)} ficheros | {resumen or 'sin entradas'}")
    print("RESULTADO: " + ("TODO CORRECTO" if fallos == 0 and entradas else "HAY FALLOS"))
    return 0 if fallos == 0 and entradas else 1


if __name__ == "__main__":
    sys.exit(main())
