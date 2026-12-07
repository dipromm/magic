"""spec/invariants.md y spec/benchmark.md: contenido mínimo y cifras guardadas."""

import re
from pathlib import Path

import pytest

pytestmark = pytest.mark.fast

SPEC = Path(__file__).resolve().parent.parent / "spec"


def _leer(nombre):
    return (SPEC / nombre).read_text(encoding="utf-8")


def test_invariantes_documentadas():
    texto = _leer("invariants.md")
    titulos = [t.lower() for t in re.findall(r"^## (.+)$", texto, re.M)]
    for clave in ("conservación", "daño letal", "pila vacía", "0 vidas", "misma semilla", "acción ofrecida"):
        assert any(clave in t for t in titulos), clave
    assert "N jugadores" in texto


def test_benchmark_protocolo():
    texto = _leer("benchmark.md")
    for clave in (
        "Hare Raising", "Otter Limits", "Semillas", "0, 1, 2, 3, 4", "1000 decisiones",
        "decisiones/s sin observación", "decisiones/s con observación", "partidas/s", "hilos",
    ):
        assert clave in texto, clave


def test_benchmark_cifras_guardadas():
    texto = _leer("benchmark.md")
    bloque = texto.split("<!-- bench_v1:inicio -->")[1].split("<!-- bench_v1:fin -->")[0]
    filas = dict(re.findall(r"^\| ([^|]+?) \| ([\d.]+) \|", bloque, re.M))
    for metrica in (
        "decisiones/s sin observación", "decisiones/s con observación", "partidas/s sin observación",
        "partidas/s con observación", "decisiones/s con 1 hilos", "decisiones/s con 2 hilos",
        "decisiones/s con 4 hilos",
    ):
        assert float(filas[metrica]) > 0, metrica
