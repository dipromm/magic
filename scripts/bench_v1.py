"""Benchmark del motor de Python (v1) según el protocolo de spec/benchmark.md.

Uso desde la raíz: python scripts/bench_v1.py [--guardar]
"""
from __future__ import annotations

import argparse
import os
import platform
import random
import sys
import time
from concurrent.futures import ThreadPoolExecutor
from dataclasses import dataclass, field
from datetime import date
from pathlib import Path

RAIZ = Path(__file__).resolve().parent.parent
# motor_prueba usa imports planos.
sys.path[:0] = [str(RAIZ), str(RAIZ / "motor_prueba")]

from env_starter import MagicStarterEnv  # noqa: E402

DOC = RAIZ / "spec" / "benchmark.md"
INICIO = "<!-- bench_v1:inicio -->"
FIN = "<!-- bench_v1:fin -->"
CALENTAMIENTO = 100


@dataclass
class Medida:
    segundos: float = 0.0
    partidas: int = 0
    truncadas: int = 0
    acciones: list[int] = field(default_factory=list)


def ejecutar(semilla: int, n: int, observar: bool) -> Medida:
    """Juega n decisiones con política aleatoria legal; reinicia al acabar cada partida."""
    env = MagicStarterEnv()
    politica = random.Random(semilla)
    medida = Medida()
    inicio = time.perf_counter()
    env.reset(seed=semilla)
    while len(medida.acciones) < n:
        if observar:
            env.observe(env.agent_selection)
        # Sin acciones legales, step(0) trunca la partida.
        accion = politica.randrange(max(1, len(env.current_legal_actions)))
        env.step(accion)
        medida.acciones.append(accion)
        truncada = any(env.truncations.values())
        if truncada or any(env.terminations.values()):
            medida.partidas += 1
            medida.truncadas += truncada
            env.reset()
    medida.segundos = time.perf_counter() - inicio
    return medida


def semillas_hilos(base: int, n: int) -> list[int]:
    """Semilla de cada hilo del escalado: base + índice del hilo."""
    return [base + i for i in range(n)]


def medir(semillas: list[int], decisiones: int, hilos: list[int]) -> list[tuple[str, float]]:
    ejecutar(semillas[0], min(CALENTAMIENTO, decisiones), observar=True)
    filas = []
    for observar, nombre in ((False, "sin"), (True, "con")):
        medidas = [ejecutar(s, decisiones, observar) for s in semillas]
        segundos = sum(m.segundos for m in medidas)
        partidas = sum(m.partidas for m in medidas)
        filas.append((f"decisiones/s {nombre} observación", decisiones * len(semillas) / segundos))
        filas.append((f"partidas/s {nombre} observación", partidas / segundos))
        filas.append((f"partidas terminadas {nombre} observación", partidas))
        filas.append((f"partidas truncadas {nombre} observación", sum(m.truncadas for m in medidas)))
    base = None
    for n in hilos:
        # Escalado débil: cada hilo juega las mismas decisiones en su entorno, con semilla propia.
        with ThreadPoolExecutor(max_workers=n) as pool:
            inicio = time.perf_counter()
            list(pool.map(lambda s: ejecutar(s, decisiones, True), semillas_hilos(semillas[0], n)))
            ritmo = n * decisiones / (time.perf_counter() - inicio)
        base = base or ritmo
        filas.append((f"decisiones/s con {n} hilos", ritmo))
        filas.append((f"aceleración con {n} hilos", ritmo / base))
    return filas


def _cpu() -> str:
    info = Path("/proc/cpuinfo")
    if info.exists():
        for linea in info.read_text(encoding="utf-8").splitlines():
            if linea.startswith("model name"):
                return linea.split(":", 1)[1].strip()
    return platform.processor() or platform.machine()


def formatear(filas, semillas: list[int], decisiones: int) -> str:
    lineas = [
        f"Medido el {date.today().isoformat()} · {_cpu()} ({os.cpu_count()} hilos lógicos) · "
        f"{platform.system()} · Python {platform.python_version()}",
        f"Semillas {', '.join(map(str, semillas))} · {decisiones} decisiones por semilla",
        "",
        "| métrica | valor |",
        "|---|---|",
    ]
    lineas += [f"| {n} | {v} |" if isinstance(v, int) else f"| {n} | {v:.2f} |" for n, v in filas]
    return "\n".join(lineas)


def sustituir_bloque(texto: str, bloque: str) -> str:
    antes, resto = texto.split(INICIO, 1)
    _, despues = resto.split(FIN, 1)
    return f"{antes}{INICIO}\n{bloque}\n{FIN}{despues}"


def _enteros(texto: str) -> list[int]:
    return [int(x) for x in texto.split(",")]


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--semillas", type=_enteros, default=[0, 1, 2, 3, 4])
    parser.add_argument("--decisiones", type=int, default=1000, help="por semilla y por hilo")
    parser.add_argument("--hilos", type=_enteros, default=[1, 2, 4])
    parser.add_argument("--guardar", action="store_true", help="escribe las cifras en spec/benchmark.md")
    args = parser.parse_args()
    if hasattr(sys.stdout, "reconfigure"):
        sys.stdout.reconfigure(encoding="utf-8")
    bloque = formatear(medir(args.semillas, args.decisiones, args.hilos), args.semillas, args.decisiones)
    print(bloque)
    if args.guardar:
        DOC.write_text(sustituir_bloque(DOC.read_text(encoding="utf-8"), bloque), encoding="utf-8", newline="\n")


if __name__ == "__main__":
    main()
