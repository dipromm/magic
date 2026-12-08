"""Vocabulario de eventos: spec/events.yaml contra spec/events.schema.json."""

import ast
import copy
import inspect
import json
import textwrap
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
# Los métodos mutadores se derivan del código (AST): asignan a un atributo o llaman a
# `mover`, `robar`, `shuffle`, `disparar`, `entrar`, `lanzar`, `instanciar` o `resolver_*`.
# Todo candidato debe estar en `covers` (cambio de estado del juego) o en EXENTOS con su
# razón. Un método mutador nuevo falla hasta que se decide a cuál de los dos va.
METODOS_ADAPTADOR = [
    "montar", "_devolver_mano", "_poner_fondo", "_pagar", "_activar_mana", "_gastar",
    "_soltar_anexos", "_cerrar_limpieza", "_siguiente_turno", "_avanzar_paso", "_pasar",
    "_jugar_carta", "_activar", "_resolver_un_objeto", "_paso_danio", "_danio_jugador",
    "_resolver_combate", "_acciones_de_estado", "_robar", "_vaciar_maná", "_vaciar_pila",
    "_dispatch", "terminada",
    "_entrar_robo", "_entrar_principal", "_entrar_inicio_combate",
    "_entrar_declarar_atacantes", "_entrar_danio", "_entrar_fin_combate",
    "_entrar_paso_final", "_entrar_limpieza",
]
METODOS_PARTIDA = [
    "disparar", "entrar", "lanzar", "_prowess", "_aplicar_enter_as_copy",
    "limpiar_fin_de_turno", "robar", "mover", "instanciar", "resolver_tope",
    "resolver_hechizo", "resolver_pila", "_resolver_carta",
]
_MULLIGAN = "decisión de mulligan: solo estado de menú; las zonas salen como ZoneChange"
_MENU = "estado de menú, prioridad o elección pendiente: no cambia el juego"
_ENUM = "enumeración o cálculo de acciones legales"
_DELEGA = "delega en métodos que sí tienen evento"
EXENTOS = {
    "Adaptador": {
        "__init__": "construcción", "_limpiar_mulligan": _MULLIGAN,
        "_empezar_mulligan": _MULLIGAN, "_aplicar_robo_extra": _DELEGA,
        "_acciones_mulligan": _ENUM, "_quedarse": _MULLIGAN, "_seguir_ronda": _MULLIGAN,
        "_abrir_fondo": _MULLIGAN, "_fijar_actor": _MENU, "_dar_prioridad": _MENU,
        "_autopasar_completo": _DELEGA, "_seguir_objeto_actual": _DELEGA,
        "_despues_de_eleccion": _DELEGA, "_enumerar": _ENUM, "_acciones_bloqueo": _ENUM,
        "_acciones_decision": _ENUM, "ejecutar_accion": _DELEGA,
        "_iniciar_o_jugar": _DELEGA, "_preflight": _MENU, "_abrir_objetivos_disparo": _MENU,
        "_abrir_eleccion": _MENU, "_responder_eleccion": _MENU, "_elegir_objetivo": _MENU,
        "_cerrar_objetivos_n": _MENU, "_mantener_objetivos": _MENU,
        "_anotar_reetiqueta": _MENU, "_anotar_scry": _MENU, "_cerrar_turno": _DELEGA,
    },
    "Partida": {
        "__init__": "construcción", "nuevo_id": "contador de ids",
        "elegir": _MENU, "carta_jugable_por_permiso": "consulta con caché de permisos",
        "_ejecutar_objeto_pila": _DELEGA, "_resolver_efectos": _DELEGA,
    },
}


def _mutadores(clase):
    llamadas = {"mover", "robar", "shuffle", "disparar", "entrar", "lanzar", "instanciar",
                "resolver_tope", "resolver_hechizo", "resolver_pila"}
    salida = set()
    for nombre, fn in vars(clase).items():
        if not inspect.isfunction(fn):
            continue
        for n in ast.walk(ast.parse(textwrap.dedent(inspect.getsource(fn)))):
            if isinstance(n, (ast.Assign, ast.AugAssign, ast.AnnAssign)):
                objetivos = n.targets if isinstance(n, ast.Assign) else [n.target]
                if any(
                    isinstance(y, ast.Attribute) and not isinstance(y.ctx, ast.Load)
                    for t in objetivos for y in ast.walk(t)
                ):
                    salida.add(nombre)
            elif (isinstance(n, ast.Call) and isinstance(n.func, ast.Attribute)
                  and n.func.attr in llamadas):
                salida.add(nombre)
    return salida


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
@pytest.mark.parametrize("clase,cubiertos", [
    (Adaptador, METODOS_ADAPTADOR), (Partida, METODOS_PARTIDA),
])
def test_todo_metodo_mutador_esta_decidido(clase, cubiertos):
    exentos = EXENTOS[clase.__name__]
    sin_decidir = _mutadores(clase) - set(cubiertos) - set(exentos)
    assert not sin_decidir, f"decidir evento o exención: {sorted(sin_decidir)}"
    assert not set(cubiertos) & set(exentos)
    for m in exentos:
        assert hasattr(clase, m), m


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


@pytest.mark.fast
def test_zonechange_crea_objeto_nuevo():
    ev = _eventos()["events"]["ZoneChange"]
    assert ev["fields"]["new_object"] == {"type": "ref", "required": True}
    assert "400.7" in ev["rules"]


@pytest.mark.fast
@pytest.mark.parametrize("evento", ["DamageDealt", "CounterAdded", "CounterRemoved"])
def test_target_jugador_o_permanente(evento):
    assert _eventos()["events"][evento]["fields"]["target"]["type"] == "player_or_permanent"
