"""Vocabulario de eventos: spec/events.yaml contra spec/events.schema.json."""

import copy
import json
from pathlib import Path

import pytest
import yaml
from jsonschema import Draft202012Validator, ValidationError, validate

from reglas.adaptador import Adaptador
from reglas.partida import Partida
from reglas.primitivas import PRIMITIVAS

SPEC = Path(__file__).resolve().parent.parent / "spec"

DE_LA_FICHA = {
    "ZoneChange", "DamageDealt", "LifeChanged", "Tapped", "Untapped", "CounterAdded",
    "CounterRemoved", "SpellCast", "AbilityActivated", "TriggerPut", "Resolved",
    "StepBegins", "PriorityPassed", "AttackerDeclared", "BlockerDeclared", "CardDrawn",
    "TokenCreated", "PlayerLost", "GameOver",
}
APROBADOS = {
    "ManaAdded", "ManaSpent", "Attached", "Unattached", "LibraryReordered", "Revealed",
    "ContinuousEffectStarted", "ContinuousEffectEnded", "DamageRemoved", "ManaEmptied",
}
# Criterio de inclusión: todo método de Adaptador que muta el estado de la partida
# (zonas, maná, vida, giro, marcas de combate, turno o paso) y que no es solo
# enumeración, consulta o cálculo de acciones. Un método nuevo con esa propiedad
# debe añadirse aquí y tener su evento en `covers`.
METODOS_ADAPTADOR = [
    "_devolver_mano", "_poner_fondo", "_pagar", "_activar_mana", "_gastar", "_soltar_anexos",
    "_cerrar_limpieza", "_siguiente_turno", "_avanzar_paso", "_pasar", "_jugar_carta",
    "_activar", "_resolver_un_objeto", "_paso_danio", "_acciones_de_estado", "_robar",
    "_vaciar_maná", "_dispatch",
]
# Métodos de Partida que mutan el estado (pila, zonas, mano, efectos continuos, marcas).
METODOS_PARTIDA = [
    "disparar", "entrar", "lanzar", "_prowess", "_aplicar_enter_as_copy",
    "limpiar_fin_de_turno", "robar",
]


def _esquema():
    return json.loads((SPEC / "events.schema.json").read_text(encoding="utf-8"))


def _eventos():
    return yaml.safe_load((SPEC / "events.yaml").read_text(encoding="utf-8"))


def _covers():
    return {c for e in _eventos()["events"].values() for c in e.get("covers", [])}


@pytest.mark.fast
def test_esquema_es_json_schema_valido():
    Draft202012Validator.check_schema(_esquema())


@pytest.mark.fast
def test_events_yaml_valida_contra_esquema():
    validate(_eventos(), _esquema())


@pytest.mark.fast
@pytest.mark.parametrize("fallo", ["sin_fields", "clave_desconocida", "emitted_by_malo"])
def test_esquema_rechaza_evento_mal_formado(fallo):
    datos = copy.deepcopy(_eventos())
    ev = datos["events"]["Tapped"]
    if fallo == "sin_fields":
        del ev["fields"]
    elif fallo == "clave_desconocida":
        ev["extra"] = 1
    else:
        ev["emitted_by"] = "nadie"
    with pytest.raises(ValidationError):
        validate(datos, _esquema())


@pytest.mark.fast
def test_lista_cerrada_de_eventos():
    assert set(_eventos()["events"]) == DE_LA_FICHA | APROBADOS


@pytest.mark.fast
def test_cada_primitiva_tiene_evento():
    assert set(PRIMITIVAS) <= _covers()


@pytest.mark.fast
def test_cada_cambio_del_adaptador_tiene_evento():
    assert {f"Adaptador.{m}" for m in METODOS_ADAPTADOR} <= _covers()


@pytest.mark.fast
def test_cada_cambio_de_partida_tiene_evento():
    assert {f"Partida.{m}" for m in METODOS_PARTIDA} <= _covers()


@pytest.mark.fast
def test_las_listas_de_metodos_existen():
    for m in METODOS_ADAPTADOR:
        assert hasattr(Adaptador, m), m
    for m in METODOS_PARTIDA:
        assert hasattr(Partida, m), m


@pytest.mark.fast
def test_covers_apunta_a_nombres_reales():
    for c in _covers():
        if c.startswith("Adaptador."):
            assert hasattr(Adaptador, c.split(".", 1)[1]), c
        elif c.startswith("Partida."):
            assert hasattr(Partida, c.split(".", 1)[1]), c
        else:
            assert c in PRIMITIVAS, c


@pytest.mark.fast
def test_abreviaturas():
    cortas = {
        s["name"]: n
        for n, e in _eventos()["events"].items()
        for s in e.get("shorthands", [])
    }
    assert {"Enters", "Dies", "Leaves"} <= set(cortas)
    assert {cortas[k] for k in ("Enters", "Dies", "Leaves")} == {"ZoneChange"}
    assert set(cortas.values()) == {"ZoneChange"}


@pytest.mark.fast
def test_pensado_para_n_jugadores():
    ev = _eventos()["events"]
    assert ev["AttackerDeclared"]["fields"]["attacked"]["type"] == "player_or_planeswalker"
    for e in ev.values():
        assert not {"opponent", "p0", "p1"} & set(e["fields"])
