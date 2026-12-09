"""Migración de las 39 cartas v1 a v2 (scripts/migrate_v1_v2.py)."""

import importlib.util
import json
from pathlib import Path

import magic_engine
import pytest

RAIZ = Path(__file__).resolve().parent.parent
V1 = RAIZ / "mazos" / "bloomburrow_jsonld"
CARDS = RAIZ / "cards"
EJEMPLOS = RAIZ / "crates" / "engine" / "tests" / "examples"

pytestmark = pytest.mark.fast


def _cargar():
    spec = importlib.util.spec_from_file_location(
        "migrate_v1_v2", RAIZ / "scripts" / "migrate_v1_v2.py"
    )
    mod = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(mod)
    return mod


mig = _cargar()
NOMBRES = sorted(p.stem for p in V1.glob("*.json") if p.name != "_indice.json")


def _v1(nombre):
    return json.loads((V1 / f"{nombre}.json").read_text(encoding="utf-8"))


def test_39_cartas_migradas():
    assert len(NOMBRES) == 39
    assert sorted(p.stem for p in CARDS.glob("*.json")) == NOMBRES


@pytest.mark.parametrize("nombre", NOMBRES)
def test_validan_y_canonicas(nombre):
    texto = (CARDS / f"{nombre}.json").read_text(encoding="utf-8")
    assert magic_engine.validate(texto) == []
    assert magic_engine.canonicalize(texto) == json.loads(texto)


@pytest.mark.parametrize("nombre", NOMBRES)
def test_script_reproduce_cards(nombre):
    en_disco = json.loads((CARDS / f"{nombre}.json").read_text(encoding="utf-8"))
    assert mig.migrate(_v1(nombre)) == en_disco


@pytest.mark.parametrize(
    "nombre",
    [p.stem for p in sorted(EJEMPLOS.glob("*.json"))],
)
def test_coincide_con_ejemplos(nombre):
    assert len(list(EJEMPLOS.glob("*.json"))) == 6
    ejemplo = json.loads((EJEMPLOS / f"{nombre}.json").read_text(encoding="utf-8"))
    assert json.loads((CARDS / f"{nombre}.json").read_text(encoding="utf-8")) == ejemplo


@pytest.mark.parametrize("nombre", NOMBRES)
def test_conserva_nombre_y_oracle(nombre):
    v1 = _v1(nombre)
    v2 = json.loads((CARDS / f"{nombre}.json").read_text(encoding="utf-8"))
    cara = v2["faces"][0]
    assert v2["name"] == v1["name"]
    assert cara["oracle_text"] == v1["oracle_text"]
    assert cara.get("mana_cost") == v1["mana_cost"]
    attrs = v1["base_attributes"]
    for campo in ("power", "toughness"):
        esperado = attrs[campo]
        # `*` (P/T definido por una estática) no es un número: queda sin valor.
        esperado = esperado if isinstance(esperado, int) else None
        assert cara.get(campo) == esperado


def _carta(efectos, trigger=None, tipo="SpellAbility", costes=None):
    return {
        "name": "T",
        "oracle_text": "t",
        "mana_cost": "{1}",
        "supertypes": ["NONE"],
        "card_types": ["Sorcery"],
        "subtypes": [],
        "keywords": ["NONE"],
        "base_attributes": {"power": None, "toughness": None},
        "abilities": [
            {
                "ability_type": tipo,
                "costs": costes or [],
                "trigger": trigger or {"event_type": "NONE", "conditions": []},
                "effects": efectos,
            }
        ],
    }


def _efecto(tipo, owner="CONTROLLER", params=None, **extra):
    e = {
        "effect_type": tipo,
        "is_optional": False,
        "mode_id": None,
        "target_info": {
            "requires_target": extra.pop("requires_target", False),
            "target_owner": owner,
            "target_zone": extra.pop("zona", None),
            "restrictions": {"logical_operator": "NONE", "types": ["Creature"], "modifiers": []},
        },
        "effect_conditions": [],
        "parameters": params or {},
    }
    e.update(extra)
    return e


def _efectos_v2(carta):
    return mig.migrate(carta)["faces"][0]["abilities"][0]["effects"]


def test_referencias():
    daño = {"amount": {"dynamic_calculation": "ATTRIBUTE_REFERENCE", "attribute": "Power",
                       "source_ref": "TARGET_2"}, "damage_source": "TARGET_2"}
    ef = _efecto("DealDamage", owner="NOT_CONTROLLER", params=daño, requires_target=True)
    ef["target_info"]["additional_targets"] = [
        {"target_owner": "CONTROLLER", "restrictions": {"types": ["Creature"]}}
    ]
    out = _efectos_v2(_carta([ef]))
    assert out[0]["source"] == "target.1"
    assert out[0]["amount"]["of"] == "target.1"
    assert out[0]["target"] == "target.0"

    # PREVIOUS_TARGET → objetivo del efecto previo
    e1 = _efecto("ModifyPower", requires_target=True, params={"amount": 1, "duration": "UNTIL_END_OF_TURN"})
    e2 = _efecto("DealDamage", owner="NOT_CONTROLLER", requires_target=True, params={
        "amount": {"dynamic_calculation": "ATTRIBUTE_REFERENCE", "attribute": "Power",
                   "source_ref": "PREVIOUS_TARGET"}, "damage_source": "PREVIOUS_TARGET"})
    out = _efectos_v2(_carta([e1, e2]))
    assert out[1]["source"] == "target.0"

    # SOURCE → self ; EVENT_OBJECT → event.object
    assert mig.ref("SOURCE") == "self"
    assert mig.ref("EVENT_OBJECT") == "event.object"
    assert mig.ref("TARGET_1") == "target.0"
    assert mig.ref("TARGET_2") == "target.1"

    # PREVIOUS_TARGET tras un efecto que crea el objeto → it
    mover = _efecto("MoveZone", zona="Library", params={"amount": 1, "destination_zone": "Exile"})
    dar = _efecto("GrantPlay", owner="PREVIOUS_TARGET", params={"duration": "UNTIL_END_OF_YOUR_NEXT_TURN"})
    out = _efectos_v2(_carta([mover, dar], tipo="TriggeredAbility",
                             trigger={"event_type": "EnterTheBattlefield", "conditions": []}))
    assert out[1]["target"] == "it"


def test_paymana_igual_al_coste_no_sale():
    carta = _carta([_efecto("GainLife", params={"amount": 1})],
                   costes=[{"cost_type": "PayMana", "amount": "{1}"}])
    ab = mig.migrate(carta)["faces"][0]["abilities"][0]
    assert "cost" not in ab


def test_tabla_tamanos_al_dia():
    tabla = mig.sizes_table()
    assert (CARDS / "SIZES.md").read_text(encoding="utf-8") == tabla
    filas = [l for l in tabla.splitlines() if l.startswith("| ") and not l.startswith("| Carta")
             and not l.startswith("| ---") and not l.startswith("| **")]
    assert len(filas) == 39
