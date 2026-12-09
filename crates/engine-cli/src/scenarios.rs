//! Ejecutor de escenarios YAML (`spec/scenario.schema.json`) contra el motor.
//! Lo no soportado todavía es rojo explícito, salvo que lleve `pending: F3-x`.

use engine::events::Event;
use engine::state::{GameState, Zone};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};

pub enum Estado {
    Verde,
    Rojo(String),
    Pendiente(String),
}

pub struct Resultado {
    pub fichero: String,
    pub estado: Estado,
}

/// `scenarios [ruta] [--json]`. Código 1 si hay algún rojo.
pub fn cmd(args: &[String]) -> i32 {
    let json_out = args.iter().any(|a| a == "--json");
    let rutas: Vec<&String> = args.iter().filter(|a| *a != "--json").collect();
    if rutas.len() > 1 {
        eprintln!("uso: engine-cli scenarios [ruta] [--json]");
        return 2;
    }
    let raiz = rutas
        .first()
        .map(PathBuf::from)
        .unwrap_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")).join("../../scenarios"));
    let mut ficheros = Vec::new();
    if raiz.is_file() {
        ficheros.push(raiz.clone());
    } else {
        recoger(&raiz, &mut ficheros);
    }
    ficheros.sort();
    let resultados: Vec<Resultado> = ficheros
        .iter()
        .map(|f| Resultado {
            fichero: f.display().to_string(),
            estado: ejecutar_fichero(f),
        })
        .collect();
    let cuenta = |f: fn(&Estado) -> bool| resultados.iter().filter(|r| f(&r.estado)).count();
    let verdes = cuenta(|e| matches!(e, Estado::Verde));
    let rojos = cuenta(|e| matches!(e, Estado::Rojo(_)));
    let pendientes = cuenta(|e| matches!(e, Estado::Pendiente(_)));
    if json_out {
        let detalle: Vec<Value> = resultados
            .iter()
            .map(|r| match &r.estado {
                Estado::Verde => json!({"fichero": r.fichero, "estado": "verde"}),
                Estado::Rojo(m) => json!({"fichero": r.fichero, "estado": "rojo", "motivo": m}),
                Estado::Pendiente(f) => {
                    json!({"fichero": r.fichero, "estado": "pendiente", "fase": f})
                }
            })
            .collect();
        println!(
            "{}",
            json!({"verdes": verdes, "rojos": rojos, "pendientes": pendientes, "detalle": detalle})
        );
    } else {
        for r in &resultados {
            if let Estado::Rojo(m) = &r.estado {
                println!("ROJO {}: {m}", r.fichero);
            }
        }
        let mut fases: Vec<String> = resultados
            .iter()
            .filter_map(|r| match &r.estado {
                Estado::Pendiente(f) => Some(f.clone()),
                _ => None,
            })
            .collect();
        fases.sort();
        fases.dedup();
        for f in fases {
            let n = resultados
                .iter()
                .filter(|r| matches!(&r.estado, Estado::Pendiente(x) if *x == f))
                .count();
            println!("pendiente {f}: {n}");
        }
        println!("verdes: {verdes}, rojos: {rojos}, pendientes: {pendientes}");
    }
    i32::from(rojos > 0)
}

fn recoger(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entradas) = std::fs::read_dir(dir) else {
        return;
    };
    for e in entradas.flatten() {
        let p = e.path();
        if p.is_dir() {
            recoger(&p, out);
        } else if p.extension().is_some_and(|x| x == "yaml") {
            out.push(p);
        }
    }
}

fn ejecutar_fichero(f: &Path) -> Estado {
    let texto = match std::fs::read_to_string(f) {
        Ok(t) => t,
        Err(e) => return Estado::Rojo(format!("no se puede leer: {e}")),
    };
    let esc: Value = match serde_yaml::from_str(&texto) {
        Ok(v) => v,
        Err(e) => return Estado::Rojo(format!("YAML inválido: {e}")),
    };
    if let Some(fase) = esc.get("pending").and_then(Value::as_str) {
        return Estado::Pendiente(fase.to_string());
    }
    match ejecutar(&esc) {
        Ok(()) => Estado::Verde,
        Err(m) => Estado::Rojo(m),
    }
}

fn nombre_carta(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        Value::Object(o) => o
            .get("test_creature")
            .and_then(Value::as_str)
            .map_or("?".into(), |s| format!("test_creature {s}")),
        _ => "?".into(),
    }
}

fn ejecutar(esc: &Value) -> Result<(), String> {
    let jugadores: Vec<&str> = esc["players"]
        .as_array()
        .ok_or("falta players")?
        .iter()
        .filter_map(Value::as_str)
        .collect();
    let setup = esc.get("setup").and_then(Value::as_object);
    let expect_state = esc.get("expect_state").and_then(Value::as_object);

    if esc.get("start").is_some() {
        return Err("no soportado: start".into());
    }
    let usa_life = setup.is_some_and(|s| s.values().any(|p| p.get("life").is_some()))
        || expect_state.is_some_and(|s| s.values().any(|p| p.get("life").is_some()));
    if usa_life {
        return Err("no soportado: life".into());
    }
    if let Some(a) = esc["actions"].as_array().and_then(|a| a.first()) {
        return Err(format!(
            "no soportado: {}",
            a["action"].as_str().unwrap_or("?")
        ));
    }

    // Montaje: todo entra en la biblioteca (mano y campo al final) y luego se mueve.
    let mut bibliotecas = Vec::new();
    let mut a_mover: Vec<(usize, Zone, usize)> = Vec::new(); // (jugador, zona, nº)
    for (i, j) in jugadores.iter().enumerate() {
        let ps = setup.and_then(|s| s.get(*j));
        let lista = |k: &str| -> Vec<String> {
            ps.and_then(|p| p.get(k))
                .and_then(Value::as_array)
                .map(|a| a.iter().map(nombre_carta).collect())
                .unwrap_or_default()
        };
        let mut cartas = lista("library");
        for (clave, zona) in [("hand", Zone::Hand), ("battlefield", Zone::Battlefield)] {
            let c = lista(clave);
            a_mover.push((i, zona, c.len()));
            cartas.extend(c);
        }
        bibliotecas.push(cartas);
    }
    for j in setup.into_iter().flat_map(|s| s.keys()) {
        if !jugadores.contains(&j.as_str()) {
            return Err(format!("setup: jugador desconocido {j}"));
        }
    }
    let mut g = GameState::new(0, bibliotecas);
    for (p, zona, n) in a_mover {
        for _ in 0..n {
            let id = *g.library(p).last().ok_or("setup incoherente")?;
            g.move_object(id, zona).map_err(|e| format!("{e:?}"))?;
        }
    }
    let n_setup = g.log().len();

    if let Some(exp) = esc.get("expect_events") {
        comparar_eventos(exp, &g.log()[n_setup..], &jugadores)?;
    }
    if let Some(exp) = expect_state {
        for (j, zonas) in exp {
            let p = jugadores
                .iter()
                .position(|x| x == j)
                .ok_or(format!("expect_state: jugador desconocido {j}"))?;
            for (clave, zona) in [
                ("hand", Zone::Hand),
                ("battlefield", Zone::Battlefield),
                ("library", Zone::Library),
                ("graveyard", Zone::Graveyard),
                ("exile", Zone::Exile),
            ] {
                let Some(esperado) = zonas.get(clave).and_then(Value::as_u64) else {
                    continue;
                };
                let real = g
                    .zone(zona, Some(p))
                    .iter()
                    .filter(|id| g.object(**id).is_some_and(|o| o.owner == p))
                    .count() as u64;
                if real != esperado {
                    return Err(format!(
                        "estado {j}.{clave}: esperado {esperado}, obtenido {real}"
                    ));
                }
            }
        }
    }
    Ok(())
}

/// Evento real como `{type, ...campos}`.
fn plano(e: &Event) -> Value {
    let Value::Object(m) = serde_json::to_value(e).expect("evento serializable") else {
        unreachable!()
    };
    let (tipo, campos) = m.into_iter().next().expect("variante");
    let mut o = campos.as_object().cloned().unwrap_or_default();
    o.insert("type".into(), Value::String(tipo));
    Value::Object(o)
}

/// `Tipo {campos}` para los informes.
fn mostrar(r: &Value) -> String {
    let mut o = r.as_object().cloned().unwrap_or_default();
    let tipo = o
        .remove("type")
        .and_then(|t| t.as_str().map(String::from))
        .unwrap_or_default();
    format!("{tipo} {}", Value::Object(o))
}

/// El esperado solo compara sus campos; un jugador puede darse por nombre.
fn coincide(esperado: &Value, real: &Value, jugadores: &[&str]) -> bool {
    let (Some(e), Some(r)) = (esperado.as_object(), real.as_object()) else {
        return false;
    };
    e.iter().all(|(k, v)| match (v, r.get(k)) {
        (Value::String(s), Some(Value::Number(n))) => {
            jugadores.iter().position(|j| j == s).map(|i| i as u64) == n.as_u64()
        }
        (v, Some(x)) => v == x,
        (_, None) => false,
    })
}

fn comparar_eventos(exp: &Value, log: &[Event], jugadores: &[&str]) -> Result<(), String> {
    let esperados = exp["events"].as_array().cloned().unwrap_or_default();
    let reales: Vec<Value> = log.iter().map(plano).collect();
    let tipo = |v: &Value| v["type"].as_str().unwrap_or("?").to_string();
    if exp["mode"] == "subsequence" {
        let mut pos = 0;
        for (i, e) in esperados.iter().enumerate() {
            match reales[pos..].iter().position(|r| coincide(e, r, jugadores)) {
                Some(k) => pos += k + 1,
                None => {
                    return Err(format!(
                        "evento {i}: esperado {} no aparece en el registro",
                        tipo(e)
                    ))
                }
            }
        }
        return Ok(());
    }
    for i in 0..esperados.len().max(reales.len()) {
        match (esperados.get(i), reales.get(i)) {
            (Some(e), Some(r)) if coincide(e, r, jugadores) => {}
            (Some(e), r) => {
                return Err(format!(
                    "evento {i}: esperado {}, obtenido {}",
                    tipo(e),
                    r.map_or("(ninguno)".into(), mostrar)
                ))
            }
            (None, Some(r)) => {
                return Err(format!(
                    "evento {i}: esperado (ninguno), obtenido {}",
                    mostrar(r)
                ))
            }
            (None, None) => unreachable!(),
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ev(player: usize) -> Event {
        Event::LibraryReordered {
            player,
            reason: "shuffle".into(),
        }
    }

    fn zc() -> Event {
        Event::ZoneChange {
            object: 1,
            new_object: 2,
            owner: 0,
            from: Some(Zone::Library),
            to: Zone::Hand,
        }
    }

    fn esp(s: &str) -> Value {
        serde_yaml::from_str(s).unwrap()
    }

    #[test]
    fn exact_primer_distinto() {
        let e = esp("{mode: exact, events: [{type: ZoneChange}, {type: LibraryReordered}]}");
        let m = comparar_eventos(&e, &[zc(), zc()], &["alice", "bob"]).unwrap_err();
        assert!(
            m.starts_with("evento 1: esperado LibraryReordered, obtenido ZoneChange"),
            "{m}"
        );
    }

    #[test]
    fn subsecuencia_falta() {
        let e = esp("{mode: subsequence, events: [{type: ZoneChange}, {type: LibraryReordered}]}");
        let m = comparar_eventos(&e, &[zc()], &["alice"]).unwrap_err();
        assert!(
            m.contains("evento 1") && m.contains("LibraryReordered"),
            "{m}"
        );
        let e = esp("{mode: exact, events: [{type: ZoneChange}]}");
        let m = comparar_eventos(&e, &[], &["alice"]).unwrap_err();
        assert!(m.contains("obtenido (ninguno)"), "{m}");
    }

    #[test]
    fn coincide_por_campos() {
        let e = esp("{mode: exact, events: [{type: LibraryReordered, player: bob}]}");
        assert!(comparar_eventos(&e, &[ev(1)], &["alice", "bob"]).is_ok());
        assert!(comparar_eventos(&e, &[ev(0)], &["alice", "bob"]).is_err());
        let e = esp("{mode: exact, events: [{type: ZoneChange, to: Hand}]}");
        assert!(comparar_eventos(&e, &[zc()], &["alice"]).is_ok());
    }
}
