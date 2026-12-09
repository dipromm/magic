"""Valida los escenarios YAML contra spec/scenario.schema.json y spec/events.yaml.

Uso: python scripts/validate_scenarios.py [directorio]
Cada error sale como `<fichero>: <ruta>: <mensaje>`; código de salida 1 si hay alguno.
Solo comprueba la forma: ningún motor ejecuta todavía los escenarios.
"""
import argparse
import json
import re
import sys
from pathlib import Path

import yaml
from jsonschema import Draft202012Validator

RAIZ = Path(__file__).resolve().parent.parent
ESQUEMA = RAIZ / "spec" / "scenario.schema.json"
EVENTOS = RAIZ / "spec" / "events.yaml"

# <jugador>.<zona>[n]; un nombre de jugador no lleva punto, así que no se confunden.
REF = re.compile(r"([a-z][a-z0-9_]*)\.[a-z]+\[[0-9]+\]")
ZONAS = {"Library", "Hand", "Battlefield", "Graveyard", "Stack", "Exile", "Command"}
# Campos de una acción cuyo valor sin punto es el nombre de un jugador.
CON_JUGADOR = {"player", "attacked", "target", "targets"}


def _errores_de_tipo(ruta, tipo, valor, jugadores):
    """Errores de un valor de campo de evento según su tipo en spec/events.yaml."""
    if tipo.startswith("list["):
        if not isinstance(valor, list):
            yield ruta, f"{valor!r} no es de tipo {tipo}"
            return
        for i, v in enumerate(valor):
            yield from _errores_de_tipo(ruta + [i], tipo[5:-1], v, jugadores)
        return
    ref = REF.fullmatch(valor) if isinstance(valor, str) else None
    es_nombre = isinstance(valor, str) and "." not in valor
    if tipo == "int":
        valido = type(valor) is int
    elif tipo == "bool":
        valido = isinstance(valor, bool)
    elif tipo in ("string", "mana"):
        valido = isinstance(valor, str)
    elif tipo == "zone":
        valido = isinstance(valor, str) and valor in ZONAS
    elif tipo == "step":
        valido = isinstance(valor, str) and re.fullmatch(r"[A-Z][A-Za-z]*", valor) is not None
    elif tipo == "ref":
        valido = ref is not None
    elif tipo == "player":
        valido = es_nombre
    else:  # player_or_permanent, player_or_planeswalker
        valido = es_nombre or ref is not None
    if not valido:
        yield ruta, f"{valor!r} no es de tipo {tipo}"
        return
    nombre = ref.group(1) if ref else valor
    if (ref or tipo.startswith("player")) and nombre not in jugadores:
        yield ruta, f"'{nombre}' no está en players"


def _jugadores_citados(ruta, valor, clave):
    """(ruta, nombre) de cada jugador citado dentro de una acción."""
    if isinstance(valor, dict):
        for k, v in valor.items():
            yield from _jugadores_citados(ruta + [k], v, k)
    elif isinstance(valor, list):
        for i, v in enumerate(valor):
            yield from _jugadores_citados(ruta + [i], v, clave)
    elif isinstance(valor, str):
        ref = REF.fullmatch(valor)
        if ref:
            yield ruta, ref.group(1)
        elif clave in CON_JUGADOR:
            yield ruta, valor


def _ruta(partes):
    return "$" + "".join(f"[{p}]" if isinstance(p, int) else f".{p}" for p in partes)


def _referencias(datos):
    """Cruces que un JSON Schema no puede expresar. Exige que la forma ya sea válida."""
    jugadores = set(datos["players"])
    eventos = yaml.safe_load(EVENTOS.read_text(encoding="utf-8"))["events"]

    def jugador(ruta, nombre):
        if nombre not in jugadores:
            yield ruta, f"'{nombre}' no está en players"

    for clave in ("setup", "expect_state"):
        for nombre in datos.get(clave, {}):
            yield from jugador([clave, nombre], nombre)
    if "start" in datos:
        yield from jugador(["start", "active_player"], datos["start"]["active_player"])
    for i, accion in enumerate(datos["actions"]):
        for ruta, nombre in _jugadores_citados(["actions", i], accion, None):
            yield from jugador(ruta, nombre)
    for i, evento in enumerate(datos.get("expect_events", {}).get("events", [])):
        ruta = ["expect_events", "events", i]
        tipo = evento["type"]
        if tipo not in eventos:
            yield ruta + ["type"], f"'{tipo}' no está en spec/events.yaml"
            continue
        for campo, valor in evento.items():
            if campo == "type":
                continue
            definicion = eventos[tipo]["fields"].get(campo)
            if definicion is None:
                yield ruta + [campo], f"{tipo} no tiene el campo '{campo}'"
                continue
            # Un campo opcional puede esperarse a null (p. ej. ZoneChange.from).
            if valor is not None or definicion["required"]:
                yield from _errores_de_tipo(ruta + [campo], definicion["type"], valor, jugadores)


def validar_fichero(path):
    """Lista de errores de un escenario; vacía si es válido."""
    try:
        datos = yaml.safe_load(path.read_text(encoding="utf-8"))
    except (OSError, UnicodeDecodeError, yaml.YAMLError) as e:
        return [f"{path}: $: no se puede leer el YAML: {' '.join(str(e).split())}"]
    esquema = json.loads(ESQUEMA.read_text(encoding="utf-8"))
    errores = [
        (list(e.absolute_path), e.message)
        for e in Draft202012Validator(esquema).iter_errors(datos)
    ]
    if not errores:
        errores = list(_referencias(datos))
    return sorted(f"{path}: {_ruta(r)}: {m}" for r, m in errores)


def validar_todo(directorio):
    """Errores de todos los escenarios de un directorio (y sus subdirectorios)."""
    ficheros = sorted(p for p in directorio.rglob("*") if p.suffix in (".yaml", ".yml"))
    if not ficheros:
        return [f"{directorio}: $: no hay escenarios (*.yaml)"]
    return [error for f in ficheros for error in validar_fichero(f)]


def main():
    parser = argparse.ArgumentParser(description="Valida los escenarios de reglas.")
    parser.add_argument("directorio", nargs="?", type=Path, default=RAIZ / "scenarios")
    errores = validar_todo(parser.parse_args().directorio)
    for error in errores:
        print(error, file=sys.stderr)
    if errores:
        return 1
    print("Escenarios válidos.")
    return 0


if __name__ == "__main__":
    sys.exit(main())
