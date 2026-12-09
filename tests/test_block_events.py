"""Relación entre bloques de efecto del esquema v2 y eventos de spec/events.yaml.

La relación vive aquí (y en los comentarios de Rust), no en la especificación.
La lista de bloques sale de schema/card.schema.json, no se copia a mano.
"""

import json
from pathlib import Path

import pytest
import yaml

RAIZ = Path(__file__).resolve().parent.parent

# bloque -> evento principal que produce en la partida
BLOCK_EVENTS = {
    "AddCounter": "CounterAdded",
    "AddKeyword": "ContinuousEffectStarted",
    "AddMana": "ManaAdded",
    "Attach": "Attached",
    "CantBeBlocked": "ContinuousEffectStarted",
    "CreateCopyToken": "TokenCreated",
    "CreateToken": "TokenCreated",
    "DealDamage": "DamageDealt",
    "Destroy": "ZoneChange",
    "Discard": "ZoneChange",
    "DrawCards": "CardDrawn",
    "GainLife": "LifeChanged",
    "GrantPlay": "ContinuousEffectStarted",
    "ModifyPT": "ContinuousEffectStarted",
    "MoveZone": "ZoneChange",
    "PreventUntap": "ContinuousEffectStarted",
    "ReduceCost": "ContinuousEffectStarted",
    "RevealUntil": "Revealed",
    "Scry": "LibraryReordered",
    "SetPT": "ContinuousEffectStarted",
    "Tap": "Tapped",
}
# bloque -> motivo por el que no tiene evento propio
EXEMPT = {
    "If": "control de flujo: solo ejecuta otros bloques",
    "CopySpell": "la copia entra a la pila; aún no hay evento de pila propio",
    "LookAtTop": "información privada del jugador; no cambia el estado de la partida",
}


def _bloques():
    schema = json.loads(
        (RAIZ / "schema" / "card.schema.json").read_text(encoding="utf-8")
    )
    out = set()

    def walk(o):
        if isinstance(o, dict):
            d = o.get("properties", {}).get("do")
            if isinstance(d, dict) and "const" in d:
                out.add(d["const"])
            for v in o.values():
                walk(v)
        elif isinstance(o, list):
            for v in o:
                walk(v)

    walk(schema)
    return out


@pytest.mark.fast
def test_every_block_maps_to_event():
    bloques = _bloques()
    assert bloques, "no se encontró ningún bloque en el esquema"
    assert not set(BLOCK_EVENTS) & set(EXEMPT)
    asignados = set(BLOCK_EVENTS) | set(EXEMPT)
    assert bloques - asignados == set(), "bloques sin evento ni motivo"
    assert asignados - bloques == set(), "entradas que no son bloques del esquema"


@pytest.mark.fast
def test_mapped_events_exist():
    eventos = yaml.safe_load(
        (RAIZ / "spec" / "events.yaml").read_text(encoding="utf-8")
    )["events"]
    for bloque, evento in BLOCK_EVENTS.items():
        assert evento in eventos, f"{bloque} -> {evento} no existe en events.yaml"
    assert BLOCK_EVENTS["DrawCards"] == "CardDrawn"
