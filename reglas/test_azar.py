"""Azar por partida: misma semilla, misma partida; sin estado compartido entre entornos."""
from __future__ import annotations

import random
import sys
from pathlib import Path

import pytest

from reglas.adaptador import Adaptador, DemasiadasAcciones, mazo_starter
from reglas.partida_aleatoria import jugar_starter

_MOTOR_PRUEBA = Path(__file__).resolve().parent.parent / "motor_prueba"
if str(_MOTOR_PRUEBA) not in sys.path:
    sys.path.insert(0, str(_MOTOR_PRUEBA))

from env_adaptador import MagicAdaptadorEnv  # noqa: E402

pytestmark = pytest.mark.fast

MAX_PASOS = 3000


def _nuevo(semilla_motor: int) -> Adaptador:
    adaptador = Adaptador(modo_menu="completo", rng=random.Random(semilla_motor))
    adaptador.montar(mazo_starter("hare_raising"), mazo_starter("otter_limits"))
    return adaptador


class _Partida:
    """Partida paso a paso: el motor usa su rng; la política, el suyo."""

    def __init__(self, semilla_motor: int, semilla_politica: int) -> None:
        self.adaptador = _nuevo(semilla_motor)
        self.politica = random.Random(semilla_politica)
        self.acciones: list[str] = []
        self.pasos = 0

    @property
    def acabada(self) -> bool:
        return self.adaptador.terminada() or self.pasos >= MAX_PASOS

    def paso(self) -> None:
        ad = self.adaptador
        self.pasos += 1
        try:
            legales = ad.acciones_legales()
        except DemasiadasAcciones:
            if ad.fase != "Declarar Bloqueadores":
                raise
            accion = {"tipo": "resolver_combate"}
            self.acciones.append("resolver_combate")
            ad.ejecutar_accion(ad.defensor(), accion)
            return
        if not legales:
            self.pasos = MAX_PASOS
            return
        accion = self.politica.choice(legales)
        self.acciones.append(f"{accion['tipo']}|{accion.get('descripcion', '')}")
        ad.ejecutar_accion(ad.jugadores[ad.quien_actua()], accion)

    def jugar(self) -> "_Partida":
        while not self.acabada:
            self.paso()
        return self

    def resumen(self) -> tuple:
        return (tuple(self.acciones), _resumen_estado(self.adaptador))


def _nombres(ad: Adaptador, jugador, zona: str) -> tuple[str, ...]:
    return tuple(
        f"{ad.partida.objetos[o].definicion.nombre}[{o}]" for o in jugador.zonas[zona]
    )


def _resumen_estado(ad: Adaptador) -> tuple:
    return (
        ad.fase,
        tuple(j.vida for j in ad.jugadores),
        tuple(
            (_nombres(ad, j, "Library"), _nombres(ad, j, "Hand")) for j in ad.jugadores
        ),
    )


def test_misma_semilla_misma_partida() -> None:
    a = _Partida(11, 100).jugar().resumen()
    b = _Partida(11, 100).jugar().resumen()
    assert a[0], "la partida no hizo ninguna acción"
    assert a == b


def test_semillas_distintas_partidas_distintas() -> None:
    a = _Partida(1, 100).jugar().resumen()
    b = _Partida(2, 100).jugar().resumen()
    assert a != b


def test_partidas_entrelazadas_no_comparten_estado() -> None:
    solo1 = _Partida(1, 7).jugar().resumen()
    solo2 = _Partida(2, 8).jugar().resumen()

    p1, p2 = _Partida(1, 7), _Partida(2, 8)
    while not (p1.acabada and p2.acabada):
        if not p1.acabada:
            p1.paso()
        if not p2.acabada:
            p2.paso()
    assert p1.resumen() == solo1
    assert p2.resumen() == solo2


def _estado_inicial(env: MagicAdaptadorEnv) -> tuple:
    ad = env.adaptador
    return tuple(
        (_nombres(ad, j, "Library"), _nombres(ad, j, "Hand")) for j in ad.jugadores
    )


def _env() -> MagicAdaptadorEnv:
    return MagicAdaptadorEnv(modo_menu="completo", deck_mode="starter", max_acciones=50)


def test_reset_con_misma_semilla_misma_partida_inicial() -> None:
    env = _env()
    env.reset(seed=5)
    primero = _estado_inicial(env)
    env.reset(seed=5)
    assert _estado_inicial(env) == primero
    env.reset(seed=6)
    assert _estado_inicial(env) != primero
    # Otro entorno distinto con la misma semilla da lo mismo.
    otro = _env()
    otro.reset(seed=5)
    assert _estado_inicial(otro) == primero


def test_reset_sin_semilla_no_resiembra() -> None:
    env = _env()
    env.reset(seed=3)
    primero = _estado_inicial(env)
    env.reset()
    segundo = _estado_inicial(env)

    # Referencia: un solo Random(3) que sigue su flujo en dos montajes seguidos.
    rng = random.Random(3)
    esperado = []
    for _ in range(2):
        ad = Adaptador(modo_menu="completo", rng=rng)
        ad.montar(mazo_starter("hare_raising"), mazo_starter("otter_limits"))
        esperado.append(tuple(
            (_nombres(ad, j, "Library"), _nombres(ad, j, "Hand")) for j in ad.jugadores
        ))
    assert [primero, segundo] == esperado
    assert segundo != primero


def test_jugar_starter_reproducible() -> None:
    """Cubre paso_aleatorio (self.rng.choice) y las barajadas de jugar_starter."""
    pasos = 300  # basta para pasar el mulligan y jugar varios turnos
    a = _resumen_estado(jugar_starter(semilla=4, max_pasos=pasos))
    b = _resumen_estado(jugar_starter(semilla=4, max_pasos=pasos))
    c = _resumen_estado(jugar_starter(semilla=5, max_pasos=pasos))
    assert a == b
    assert a != c
