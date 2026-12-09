//! Piezas añadidas al esquema para migrar las 39 cartas (F3-2).

use engine::schema::{canonicalize, parse_card, validate, Level};

fn carta(face_extra: serde_json::Value) -> String {
    let mut face =
        serde_json::json!({"name": "T", "types": ["Creature"], "power": 1, "toughness": 1});
    for (k, v) in face_extra.as_object().unwrap() {
        face[k] = v.clone();
    }
    serde_json::json!({"name": "T", "faces": [face]}).to_string()
}

fn ok(face_extra: serde_json::Value) {
    let texto = carta(face_extra);
    let c = parse_card(&texto).unwrap_or_else(|e| panic!("{e}"));
    let errs: Vec<_> = validate(&c)
        .into_iter()
        .filter(|i| i.level == Level::Error)
        .collect();
    assert!(errs.is_empty(), "{errs:?}");
    assert_eq!(canonicalize(&c), c);
    assert_eq!(
        serde_json::to_value(&c).unwrap(),
        serde_json::from_str::<serde_json::Value>(&texto).unwrap()
    );
}

#[test]
fn referencia_attached_y_first_strike() {
    ok(
        serde_json::json!({"abilities": [{"kind": "static", "effects": [
            {"do": "ModifyPT", "target": "attached", "power": 2, "toughness": 0},
            {"do": "AddKeyword", "target": "attached", "keyword": "FirstStrike"}
        ]}]}),
    );
}

#[test]
fn filtro_con_otro_ficha_contador_y_alternativas() {
    ok(serde_json::json!({"abilities": [{"kind": "triggered",
        "triggers": [{"event": "Attacks", "source": "self"}],
        "effects": [{"do": "AddCounter", "counter": "+1/+1", "count": 1, "affected": {
            "types": ["Creature"], "controller": "You", "other": true, "player": true,
            "without_keywords": ["Flying"], "counter": "+1/+1", "entered_this_turn": true,
            "any_of": [{"subtypes": ["Rabbit"]}, {"token": true}]}}]}]}));
}

#[test]
fn condiciones_any_all_y_cantidades_nuevas() {
    let cond = serde_json::json!({"type": "Any", "conditions": [
        {"type": "Compare", "left": {"from": "Attribute", "attribute": "Power", "of": "event.object"}, "op": "Ge", "right": 4},
        {"type": "All", "conditions": [
            {"type": "Compare", "left": {"from": "CastThisTurn", "filter": {"types": ["Instant"]}}, "op": "Eq", "right": 1},
            {"type": "Compare", "left": {"from": "Counters", "counter": "+1/+1", "of": "event.object"}, "op": "Gt", "right": {"from": "ManaSpent", "of": "event.object"}}
        ]}
    ]});
    ok(serde_json::json!({"abilities": [{"kind": "triggered",
        "triggers": [{"event": "Cast", "condition": cond}],
        "effects": [{"do": "GainLife", "player": "you", "amount": 1}]}]}));
}

#[test]
fn pt_calculado() {
    ok(
        serde_json::json!({"abilities": [{"kind": "static", "effects": [
            {"do": "SetPT", "target": "self",
             "power": {"from": "Count", "filter": {"types": ["Creature"], "controller": "You"}},
             "toughness": {"from": "Count", "filter": {"types": ["Creature"], "controller": "You"}}}
        ]}]}),
    );
}

#[test]
fn reemplazo_copia_y_mover_al_fondo() {
    ok(serde_json::json!({"abilities": [
        {"kind": "static", "replace": {"event": "Enters", "modify": "EnterAsCopy",
            "filter": {"types": ["Creature"]},
            "max_mana_value": {"from": "ManaSpent", "of": "self"},
            "add_subtypes": ["Bird"], "add_keywords": ["Flying"]}},
        {"kind": "triggered", "triggers": [{"event": "Enters", "source": "self"}], "effects": [
            {"do": "RevealUntil", "player": "you", "until": {"types": ["Land"]}},
            {"do": "MoveZone", "target": "it", "to": "Battlefield", "tapped": true},
            {"do": "MoveZone", "target": "it.rest", "to": "Library", "position": "BottomRandom"}
        ]}
    ]}));
}

#[test]
fn x_sum_done_y_reduccion_propia() {
    ok(serde_json::json!({"abilities": [
        {"kind": "static", "effects": [{"do": "ReduceCost", "target": "self", "amount": 1}]},
        {"kind": "spell", "effects": [
            {"do": "DrawCards", "player": "you", "count": {"from": "X"}, "optional": true},
            {"do": "GainLife", "player": "you", "amount": 1, "condition": {"type": "Done"}},
            {"do": "GainLife", "player": "you", "amount": 1, "condition": {"type": "Compare",
                "left": {"from": "Sum", "attribute": "Power", "filter": {"types": ["Creature"], "controller": "You"}},
                "op": "Ge", "right": 10}}
        ]},
        {"kind": "static", "replace": {"event": "Enters", "modify": "EnterAsCopy", "optional": true}}
    ]}));
}

#[test]
fn filtro_con_minimos_de_fuerza_y_resistencia() {
    ok(serde_json::json!({"abilities": [{"kind": "spell",
        "targets": [{"filter": {"types": ["Creature"], "any_of": [
            {"power_min": 4}, {"toughness_min": 4}]}}],
        "effects": [{"do": "Destroy", "target": "target.0"}]}]}));
}

#[test]
fn filtro_de_jugador_oponente() {
    ok(serde_json::json!({"abilities": [{"kind": "triggered",
        "triggers": [{"event": "DealsDamage", "source": "self", "condition":
            {"type": "Matches", "target": "event.object",
             "filter": {"controller": "Opponent", "player": true}}}],
        "effects": [{"do": "DrawCards", "player": "you", "count": 1}]}]}));
}
