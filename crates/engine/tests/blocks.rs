//! Registro de bloques (F3-7): cobertura de las cartas, esquema, eventos y capas.

use engine::block_api::Layer;
use engine::blocks;
use engine::schema::Effect;
use schemars::schema_for;
use serde_json::Value;
use std::collections::BTreeSet;

fn raiz() -> String {
    format!("{}/../..", env!("CARGO_MANIFEST_DIR"))
}

/// Todos los valores de `do` del documento, también dentro de `then`/`otherwise`.
fn recoger(v: &Value, out: &mut BTreeSet<String>) {
    match v {
        Value::Object(m) => {
            if let Some(Value::String(n)) = m.get("do") {
                out.insert(n.clone());
            }
            m.values().for_each(|x| recoger(x, out));
        }
        Value::Array(a) => a.iter().for_each(|x| recoger(x, out)),
        _ => {}
    }
}

fn usados() -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    let mut n = 0;
    for e in std::fs::read_dir(format!("{}/cards", raiz())).unwrap() {
        let p = e.unwrap().path();
        if p.extension().is_some_and(|x| x == "json") {
            recoger(
                &serde_json::from_str(&std::fs::read_to_string(p).unwrap()).unwrap(),
                &mut out,
            );
            n += 1;
        }
    }
    assert_eq!(n, 39, "se esperaban 39 cartas");
    let y: Value = serde_yaml::from_str(
        &std::fs::read_to_string(format!("{}/registry/tokens.yaml", raiz())).unwrap(),
    )
    .unwrap();
    recoger(&y, &mut out);
    out
}

fn registrados() -> BTreeSet<&'static str> {
    blocks::all().iter().map(|b| b.name).collect()
}

#[test]
fn blocks_cubren_las_39_cartas() {
    let usados = usados();
    assert_eq!(usados.len(), 22, "{usados:?}");
    let reg = registrados();
    for n in &usados {
        assert!(reg.contains(n.as_str()), "falta el bloque {n}");
    }
}

#[test]
fn nombres_unicos_y_en_el_esquema() {
    assert_eq!(
        registrados().len(),
        blocks::all().len(),
        "nombres repetidos"
    );
    let esquema = serde_json::to_value(schema_for!(Effect)).unwrap();
    let mut variantes = BTreeSet::new();
    recoger_const(&esquema, &mut variantes);
    assert!(variantes.len() > 20, "{variantes:?}");
    for b in blocks::all() {
        assert!(
            variantes.contains(b.name),
            "{} no es variante de Effect",
            b.name
        );
    }
}

/// Valores `const`/`enum` de una sola cadena bajo la clave `do`.
fn recoger_const(v: &Value, out: &mut BTreeSet<String>) {
    match v {
        Value::Object(m) => {
            if let Some(d) = m.get("properties").and_then(|p| p.get("do")) {
                if let Some(Value::String(s)) = d.get("const") {
                    out.insert(s.clone());
                }
                if let Some(Value::Array(a)) = d.get("enum") {
                    a.iter().filter_map(|x| x.as_str()).for_each(|s| {
                        out.insert(s.to_string());
                    });
                }
            }
            m.values().for_each(|x| recoger_const(x, out));
        }
        Value::Array(a) => a.iter().for_each(|x| recoger_const(x, out)),
        _ => {}
    }
}

#[test]
fn emite_coincide_con_spec() {
    let spec: serde_yaml::Value = serde_yaml::from_str(
        &std::fs::read_to_string(format!("{}/spec/events.yaml", raiz())).unwrap(),
    )
    .unwrap();
    let eventos = spec["events"].as_mapping().unwrap();
    for b in blocks::all() {
        for e in b.emits {
            assert!(
                eventos.contains_key(*e),
                "{} emite {e}, que no está en la spec",
                b.name
            );
        }
    }
    for (nombre, def) in eventos {
        let nombre = nombre.as_str().unwrap();
        for c in def["covers"].as_sequence().unwrap() {
            if let Some(b) = blocks::all().iter().find(|b| Some(b.name) == c.as_str()) {
                assert!(b.emits.contains(&nombre), "{} no declara {nombre}", b.name);
            }
        }
    }
}

#[test]
fn capas_segun_regla_613() {
    for b in blocks::all() {
        let esperada = match b.name {
            "SetPT" => Some(Layer::L7b),
            "ModifyPT" => Some(Layer::L7c),
            "AddKeyword" => Some(Layer::L6),
            _ => None,
        };
        assert_eq!(b.layer, esperada, "{}", b.name);
        if b.layer.is_some() {
            assert!(b.continuous, "{} tiene capa y no es continuo", b.name);
        }
    }
    let continuos: BTreeSet<_> = blocks::all()
        .iter()
        .filter(|b| b.continuous)
        .map(|b| b.name)
        .collect();
    for n in [
        "SetPT",
        "ModifyPT",
        "AddKeyword",
        "CantBeBlocked",
        "PreventUntap",
        "ReduceCost",
        "GrantPlay",
    ] {
        assert!(continuos.contains(n), "{n} debería ser continuo");
    }
    assert_eq!(continuos.len(), 7);
}
