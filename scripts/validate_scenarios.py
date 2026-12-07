"""Valida los escenarios YAML contra spec/scenario.schema.json y spec/events.yaml.

Uso: python scripts/validate_scenarios.py [directorio]
Cada error sale como `<fichero>: <ruta>: <mensaje>`; código de salida 1 si hay alguno.
Solo comprueba la forma: ningún motor ejecuta todavía los escenarios.
"""
import argparse
import json
import sys
from pathlib import Path

import yaml
from jsonschema import Draft202012Validator

RAIZ = Path(__file__).resolve().parent.parent
ESQUEMA = RAIZ / "spec" / "scenario.schema.json"
EVENTOS = RAIZ / "spec" / "events.yaml"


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
        yield from jugador(["actions", i, "player"], accion["player"])
    for i, evento in enumerate(datos.get("expect_events", {}).get("events", [])):
        ruta = ["expect_events", "events", i]
        tipo = evento["type"]
        if tipo not in eventos:
            yield ruta + ["type"], f"'{tipo}' no está en spec/events.yaml"
            continue
        for campo in evento:
            if campo != "type" and campo not in eventos[tipo]["fields"]:
                yield ruta + [campo], f"{tipo} no tiene el campo '{campo}'"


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
