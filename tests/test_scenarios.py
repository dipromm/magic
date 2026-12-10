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
def test_f3_6_en_verde(cli):
    informe, _ = _ejecutar(cli, RAIZ / "scenarios")
    estado = {Path(d["fichero"]).name: d["estado"] for d in informe["detalle"]}
    for clave in F3_6:
        asignados = [n for n in estado if n.startswith(clave)]
        assert len(asignados) == 1, f"{clave}: {asignados}"
        assert estado[asignados[0]] == "verde", f"{asignados[0]}: {estado[asignados[0]]}"


@pytest.mark.fast
def test_f3_8_en_verde(cli):
    informe, _ = _ejecutar(cli, RAIZ / "scenarios" / "cards")
    estado = {Path(d["fichero"]).name: d["estado"] for d in informe["detalle"]}
    for clave in F3_8:
        asignados = [n for n in estado if n.startswith(clave)]
        assert len(asignados) == 1, f"{clave}: {asignados}"
        assert estado[asignados[0]] == "verde", f"{asignados[0]}: {estado[asignados[0]]}"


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


def _con_evento(tmp_path, evento):
    datos = _base()
    datos["expect_events"]["events"] = [evento]
    return _errores(tmp_path, datos)


@pytest.mark.fast
@pytest.mark.parametrize("target,valido", [
    ("bob", True), ("bob.battlefield[0]", True), ("carol", False),
    ("bob.hand", False), ("carol.battlefield[0]", False),
])
def test_target_jugador_o_permanente(tmp_path, target, valido):
    errores = _con_evento(tmp_path, {"type": "DamageDealt", "target": target})
    if valido:
        assert errores == []
    else:
        assert _hay(errores, "$.expect_events.events[0].target")


@pytest.mark.fast
@pytest.mark.parametrize("tipo,campo,valor", [
    ("DamageDealt", "amount", "3"),
    ("DamageDealt", "amount", True),
    ("DamageDealt", "combat", 1),
    ("PlayerLost", "reason", 3),
    ("ZoneChange", "to", "graveyard"),
    ("StepBegins", "step", 2),
    ("Resolved", "object", "alice"),
    ("SpellCast", "targets", "bob.battlefield[0]"),
    ("ManaAdded", "mana", 1),
])
def test_tipo_de_campo_de_evento(tmp_path, tipo, campo, valor):
    errores = _con_evento(tmp_path, {"type": tipo, campo: valor})
    assert _hay(errores, f"$.expect_events.events[0].{campo}")


@pytest.mark.fast
@pytest.mark.parametrize("evento,ruta", [
    ({"type": "LifeChanged", "player": "carol"}, "player"),
    ({"type": "AttackerDeclared", "attacked": "carol"}, "attacked"),
    ({"type": "Revealed", "to_players": ["alice", "carol"]}, "to_players[1]"),
    ({"type": "Tapped", "object": "carol.battlefield[0]"}, "object"),
])
def test_jugador_desconocido_en_evento(tmp_path, evento, ruta):
    errores = _con_evento(tmp_path, evento)
    assert _hay(errores, f"$.expect_events.events[0].{ruta}", "no está en players")


@pytest.mark.fast
@pytest.mark.parametrize("extra,ruta", [
    ({"attackers": [{"ref": "alice.battlefield[0]", "attacked": "carol"}]}, "attackers[0].attacked"),
    ({"attackers": [{"ref": "carol.battlefield[0]", "attacked": "bob"}]}, "attackers[0].ref"),
    ({"targets": ["carol"]}, "targets[0]"),
])
def test_jugador_desconocido_dentro_de_accion(tmp_path, extra, ruta):
    datos = _base()
    datos["actions"][0].update(extra)
    assert _hay(_errores(tmp_path, datos), f"$.actions[0].{ruta}", "no está en players")


# --- Ejecutor de escenarios (engine-cli scenarios) ---

VERDE = {
    "rule": "504.1", "players": ["alice", "bob"],
    "setup": {"alice": {"library": ["Forest", "Forest"]}}, "actions": [],
    "expect_state": {"alice": {"library": 2}},
}


@pytest.fixture(scope="session")
def cli():
    subprocess.run(["cargo", "build", "-q", "-p", "engine-cli"], cwd=RAIZ, check=True)


def _ejecutar(cli, ruta):
    res = subprocess.run(
        ["cargo", "run", "-q", "-p", "engine-cli", "--", "scenarios", "--json", str(ruta)],
        cwd=RAIZ, capture_output=True, text=True, check=False,
    )
    return json.loads(res.stdout), res.returncode


def _escribir(ruta, nombre, datos):
    (ruta / nombre).write_text(yaml.safe_dump(datos), encoding="utf-8")


@pytest.mark.fast
def test_ejecutor_informe(cli, tmp_path):
    rojo = {**VERDE, "expect_state": {"alice": {"library": 3}}}
    _escribir(tmp_path, "a.yaml", VERDE)
    _escribir(tmp_path, "b.yaml", rojo)
    _escribir(tmp_path, "c.yaml", {**rojo, "pending": "F3-5"})
    informe, codigo = _ejecutar(cli, tmp_path)
    assert (informe["verdes"], informe["rojos"], informe["pendientes"]) == (1, 1, 1)
    assert codigo == 1


@pytest.mark.fast
def test_ejecutor_primer_evento(cli, tmp_path):
    datos = {
        **VERDE,
        "expect_events": {"mode": "exact", "events": [{"type": "ZoneChange"}]},
    }
    del datos["expect_state"]
    _escribir(tmp_path, "a.yaml", datos)
    informe, _ = _ejecutar(cli, tmp_path)
    motivo = informe["detalle"][0]["motivo"]
    assert informe["rojos"] == 1
    assert "evento 0" in motivo and "ZoneChange" in motivo and "(ninguno)" in motivo


F3_5 = [
    "r1_103_8a", "r2_514_2", "stack_117_4", "stack_117_3b", "stack_117_3c", "stack_405_5",
    "mulligan_103_5_one", "mulligan_103_5_two", "multi_117_3d", "504_1", "704_5a",
    "cleanup_514_1", "cleanup_514_3",
]

F3_6 = [
    "mana_106_4", "mana_601_2h", "mana_605_3a", "r3_601_2h_payment_taps_both_lands",
]

F3_8 = [
    "rabid_gnaw_701", "rabid_gnaw_115", "fecund_603_land_on_top", "fecund_603_nonland",
    "fecund_603_4", "pathmaker_603",
]

# Escenario de reglas que cerró F3-8 (vive en scenarios/rules).
F3_8_REGLAS = ["r3_601_2h_payment_keeps_colored_source"]

# Escenarios que cerró F3-9 (viven en scenarios/layers).
F3_9 = [
    "enters_tapped_614_1c", "enters_with_counters_614_1c",
    "prevent_615_1_damage", "static_plus_eot_613_4c",
]

# Escenarios que cerró F3-10 (por nombre de fichero, sin extensión salvo prefijo).
F3_10 = [
    "510_1_danio_de_combate", "r4_509_1h_stays_blocked", "r4_510_1c_no_combat_damage",
    "r5_702_19b_trample_counts_marked_damage", "multi_802_1_attack_two_opponents",
    "enchant_702_5a_only_creatures", "enchant_704_5m_aura_without_creature",
    "equip_702_6a_attach", "equip_702_6a_sorcery_timing",
    "flying_702_9b_flyer_blocks_flyer", "flying_702_9b_ground_cannot_block",
    "haste_302_6_without_haste_cannot_attack", "haste_702_10b_attacks_the_turn_it_enters",
    "offspring_702_175a_not_paid", "offspring_702_175a_paid",
    "prowess_702_108a_noncreature_spell", "reach_702_17b_blocks_flyer",
    "trample_702_19b_excess_to_player", "trample_702_19b_lethal_first",
    "vigilance_702_20b_attacking_does_not_tap",
    "first_strike_702_7b_kills_before_damage",
]


@pytest.mark.fast
def test_catalogo_sin_rojos(cli):
    informe, _ = _ejecutar(cli, RAIZ / "scenarios")
    total = len(list((RAIZ / "scenarios").rglob("*.yaml")))
    assert informe["rojos"] == 0
    assert informe["pendientes"] == total - len(F3_5) - len(F3_6) - len(F3_8) - len(F3_8_REGLAS) - len(F3_9) - len(F3_10)


@pytest.mark.fast
def test_f3_5_en_verde(cli):
    informe, _ = _ejecutar(cli, RAIZ / "scenarios")
    estado = {Path(d["fichero"]).name: d["estado"] for d in informe["detalle"]}
    for clave in F3_5:
        asignados = [n for n in estado if n.startswith(clave)]
        assert len(asignados) == 1, f"{clave}: {asignados}"
        assert estado[asignados[0]] == "verde", f"{asignados[0]}: {estado[asignados[0]]}"


@pytest.mark.fast
@pytest.mark.parametrize("valor,valido", [("F3-5", True), ("pronto", False)])
def test_pending_formato(tmp_path, valor, valido):
    datos = {**_base(), "pending": valor}
    errores = _errores(tmp_path, datos)
    if valido:
        assert errores == []
    else:
        assert _hay(errores, "$.pending")


@pytest.mark.fast
def test_f3_8_regla_en_verde(cli):
    informe, _ = _ejecutar(cli, RAIZ / "scenarios" / "rules")
    estado = {Path(d["fichero"]).stem: d["estado"] for d in informe["detalle"]}
    for clave in F3_8_REGLAS:
        assert estado.get(clave) == "verde", f"{clave}: {estado.get(clave)}"


@pytest.mark.fast
def test_f3_9_capas_en_verde(cli):
    informe, _ = _ejecutar(cli, RAIZ / "scenarios" / "layers")
    estado = {Path(d["fichero"]).stem: d["estado"] for d in informe["detalle"]}
    for clave in F3_9:
        assert estado.get(clave) == "verde", f"{clave}: {estado.get(clave)}"


@pytest.mark.fast
def test_f3_10_en_verde(cli):
    informe, _ = _ejecutar(cli, RAIZ / "scenarios")
    estado = {Path(d["fichero"]).stem: d["estado"] for d in informe["detalle"]}
    for clave in F3_10:
        assert estado.get(clave) == "verde", f"{clave}: {estado.get(clave)}"
