"""scripts/bench_v1.py: ejecución corta, determinismo y guardado entre marcadores."""

import subprocess
import sys
from pathlib import Path

import pytest

pytestmark = pytest.mark.fast

RAIZ = Path(__file__).resolve().parent.parent
sys.path.insert(0, str(RAIZ / "scripts"))


def test_bench_v1_corto():
    r = subprocess.run(
        [sys.executable, str(RAIZ / "scripts" / "bench_v1.py"),
         "--decisiones", "50", "--semillas", "0", "--hilos", "1,2"],
        capture_output=True, encoding="utf-8", cwd=RAIZ, env={**__import__("os").environ, "PYTHONIOENCODING": "utf-8"},
    )
    assert r.returncode == 0, r.stderr
    for metrica in (
        "decisiones/s sin observación", "decisiones/s con observación",
        "partidas/s sin observación", "decisiones/s con 2 hilos",
    ):
        assert metrica in r.stdout


def test_bench_v1_determinista():
    import bench_v1

    a = bench_v1.ejecutar(semilla=0, n=100, observar=False)
    b = bench_v1.ejecutar(semilla=0, n=100, observar=True)
    assert len(a.acciones) == 100
    assert a.acciones == b.acciones


def test_guardar_solo_toca_el_bloque():
    import bench_v1

    texto = f"antes\n{bench_v1.INICIO}\nviejo\n{bench_v1.FIN}\ndespués\n"
    nuevo = bench_v1.sustituir_bloque(texto, "nuevo")
    assert nuevo == f"antes\n{bench_v1.INICIO}\nnuevo\n{bench_v1.FIN}\ndespués\n"


def test_semillas_por_hilo():
    import bench_v1

    assert bench_v1.semillas_hilos(7, 4) == [7, 8, 9, 10]


def test_escalado_usa_semilla_por_hilo(monkeypatch):
    import bench_v1

    llamadas = []

    def falso(semilla, n, observar):
        llamadas.append((semilla, observar))
        return bench_v1.Medida(segundos=1.0, partidas=1)

    monkeypatch.setattr(bench_v1, "ejecutar", falso)
    bench_v1.medir([7], 1, [4])
    # calentamiento + una medida sin y otra con observación, y después los hilos
    assert sorted(llamadas[3:]) == [(7, True), (8, True), (9, True), (10, True)]
