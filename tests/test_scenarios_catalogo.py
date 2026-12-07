"""Catálogo de escenarios de reglas del starter: cobertura, forma y reglas citadas."""
import json
import importlib.util
from pathlib import Path

import pytest
import yaml

from scripts.validate_scenarios import validar_fichero, validar_todo

RAIZ = Path(__file__).resolve().parent.parent
REGLAS = RAIZ / "scenarios" / "rules"
CLAVE = RAIZ / "scenarios" / "keywords"
PALABRAS = ["reach", "flying", "vigilance", "haste", "prowess", "trample", "enchant", "equip", "offspring"]


def _cargar_skill():
    ruta = RAIZ / ".claude" / "skills" / "mtg-rules" / "scripts" / "rules.py"
    spec = importlib.util.spec_from_file_location("mtg_rules", ruta)
    modulo = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(modulo)
    return modulo


@pytest.mark.fast
def test_hay_al_menos_30():
    assert len(list(REGLAS.glob("*.yaml"))) + len(list(CLAVE.glob("*.yaml"))) >= 30


@pytest.mark.fast
@pytest.mark.parametrize("directorio", [REGLAS, CLAVE], ids=["rules", "keywords"])
def test_catalogo_valido(directorio):
    assert validar_todo(directorio) == []


@pytest.mark.fast
@pytest.mark.parametrize("prefijo", ["r1", "r2", "r3", "r4", "r5", "mana", "cleanup", "mulligan", "stack"])
def test_casos_obligatorios(prefijo):
    assert list(REGLAS.glob(f"{prefijo}_*.yaml"))


@pytest.mark.fast
@pytest.mark.parametrize("palabra", PALABRAS)
def test_una_por_palabra_clave(palabra):
    assert list(CLAVE.glob(f"{palabra}_*.yaml"))


@pytest.mark.fast
def test_tres_jugadores_prioridad_y_ataque():
    def cubre(ruta):
        datos = yaml.safe_load(ruta.read_text(encoding="utf-8"))
        acciones = {a["action"] for a in datos["actions"]}
        return len(datos["players"]) == 3 and {"pass_priority", "declare_attackers"} <= acciones

    assert any(cubre(r) for r in REGLAS.glob("*.yaml"))


@pytest.mark.slow
def test_reglas_citadas_existen():
    skill = _cargar_skill()
    texto = skill.load(None)
    ficheros = sorted((RAIZ / "scenarios").rglob("*.yaml"))
    assert ficheros
    inexistentes = [
        f.name for f in ficheros
        if skill.find(texto, yaml.safe_load(f.read_text(encoding="utf-8"))["rule"]) is None
    ]
    assert inexistentes == []


@pytest.mark.fast
@pytest.mark.parametrize("valor,valido", [(True, True), ("yes", False)])
def test_illegal_es_booleano(tmp_path, valor, valido):
    datos = {
        "rule": "117.1",
        "players": ["alice", "bob"],
        "setup": {},
        "actions": [{"player": "alice", "action": "pass_priority", "illegal": valor}],
        "expect_state": {"alice": {"life": 20}},
    }
    ruta = tmp_path / "caso.yaml"
    ruta.write_text(json.dumps(datos), encoding="utf-8")
    errores = validar_fichero(ruta)
    if valido:
        assert errores == []
    else:
        assert any("$.actions[0].illegal" in e for e in errores)
