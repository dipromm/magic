"""Formato de escenarios: esquema, validador y ejemplos."""
import json
import subprocess
import sys
from pathlib import Path

import pytest
import yaml
from jsonschema import Draft202012Validator

from scripts.validate_scenarios import validar_fichero, validar_todo

RAIZ = Path(__file__).resolve().parent.parent
SCRIPT = RAIZ / "scripts" / "validate_scenarios.py"


def _base():
    return {
        "rule": "504.1",
        "players": ["alice", "bob"],
        "setup": {"alice": {"life": 20}},
        "actions": [{"player": "alice", "action": "pass_priority"}],
        "expect_events": {"mode": "subsequence", "events": [{"type": "CardDrawn"}]},
    }


def _errores(tmp_path, datos):
    ruta = tmp_path / "malo.yaml"
    ruta.write_text(yaml.safe_dump(datos), encoding="utf-8")
    return validar_fichero(ruta)


def _hay(errores, ruta, texto=""):
    return any("malo.yaml" in e and f": {ruta}: " in e and texto in e for e in errores)


@pytest.mark.fast
def test_esquema_es_json_schema_valido():
    esquema = json.loads((RAIZ / "spec" / "scenario.schema.json").read_text(encoding="utf-8"))
    Draft202012Validator.check_schema(esquema)


@pytest.mark.fast
def test_hay_tres_ejemplos():
    assert len(list((RAIZ / "scenarios").glob("*.yaml"))) >= 3


@pytest.mark.fast
def test_ejemplos_validos():
    assert validar_todo(RAIZ / "scenarios") == []


@pytest.mark.fast
def test_base_valida(tmp_path):
    assert _errores(tmp_path, _base()) == []


@pytest.mark.fast
def test_falta_campo_dice_fichero_ruta_y_que(tmp_path):
    datos = _base()
    del datos["rule"]
    assert _hay(_errores(tmp_path, datos), "$", "'rule' is a required property")


@pytest.mark.fast
def test_sin_expectativas_dice_que_falta(tmp_path):
    datos = _base()
    del datos["expect_events"]
    assert _hay(_errores(tmp_path, datos), "$", "'expect_state' is a required property")


@pytest.mark.fast
def test_error_anidado_da_ruta(tmp_path):
    datos = _base()
    datos["setup"]["alice"]["life"] = "veinte"
    assert _hay(_errores(tmp_path, datos), "$.setup.alice.life")


@pytest.mark.fast
@pytest.mark.parametrize("jugadores", [["alice"], ["alice", "b", "c", "d", "e"]])
def test_rechaza_jugadores_fuera_de_rango(tmp_path, jugadores):
    datos = _base()
    datos["players"] = jugadores
    assert _hay(_errores(tmp_path, datos), "$.players")


@pytest.mark.fast
@pytest.mark.parametrize("valor,valido", [("3/3", True), ("0/1", True), ("3-3", False)])
def test_test_creature_formato(tmp_path, valor, valido):
    datos = _base()
    datos["setup"]["alice"]["battlefield"] = [{"test_creature": valor}]
    errores = _errores(tmp_path, datos)
    if valido:
        assert errores == []
    else:
        assert _hay(errores, "$.setup.alice.battlefield[0].test_creature")


@pytest.mark.fast
def test_expect_events_modo(tmp_path):
    datos = _base()
    datos["expect_events"]["mode"] = "aprox"
    assert _hay(_errores(tmp_path, datos), "$.expect_events.mode")


@pytest.mark.fast
def test_evento_fuera_del_vocabulario(tmp_path):
    datos = _base()
    datos["expect_events"]["events"] = [{"type": "Exploded"}]
    assert _hay(_errores(tmp_path, datos), "$.expect_events.events[0].type", "Exploded")


@pytest.mark.fast
def test_campo_de_evento_desconocido(tmp_path):
    datos = _base()
    datos["expect_events"]["events"] = [{"type": "CardDrawn", "playr": "alice"}]
    assert _hay(_errores(tmp_path, datos), "$.expect_events.events[0].playr")


@pytest.mark.fast
@pytest.mark.parametrize("clave", ["setup", "expect_state"])
def test_jugador_desconocido(tmp_path, clave):
    datos = _base()
    datos[clave] = {"carol": {"life": 1}}
    assert _hay(_errores(tmp_path, datos), f"$.{clave}.carol")


@pytest.mark.fast
def test_accion_de_jugador_desconocido(tmp_path):
    datos = _base()
    datos["actions"][0]["player"] = "carol"
    assert _hay(_errores(tmp_path, datos), "$.actions[0].player")


@pytest.mark.fast
def test_yaml_roto(tmp_path):
    ruta = tmp_path / "malo.yaml"
    ruta.write_text("rule: [sin cerrar\n", encoding="utf-8")
    assert _hay(validar_fichero(ruta), "$", "YAML")


@pytest.mark.fast
def test_directorio_sin_escenarios_es_error(tmp_path):
    assert validar_todo(tmp_path)


@pytest.mark.fast
def test_script_sale_con_codigo(tmp_path):
    def correr(*args):
        return subprocess.run(
            [sys.executable, str(SCRIPT), *args], cwd=RAIZ, capture_output=True, text=True, check=False
        )

    assert correr().returncode == 0
    datos = _base()
    del datos["rule"]
    (tmp_path / "malo.yaml").write_text(yaml.safe_dump(datos), encoding="utf-8")
    res = correr(str(tmp_path))
    assert res.returncode == 1
    assert "malo.yaml: $: 'rule' is a required property" in res.stderr
