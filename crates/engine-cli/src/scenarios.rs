//! Ejecutor de escenarios YAML (`spec/scenario.schema.json`) contra el motor.
//! Lo no soportado todavía es rojo explícito, salvo que lleve `pending: F3-x`.

use engine::events::{DamageTarget, Event, Step};
use engine::flow::{Action, CardDb, Game};
use engine::state::Zone;
use serde_json::{json, Value};
use std::collections::BTreeMap;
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
    let cartas = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../cards");
    // Las cartas de prueba de los escenarios viven aparte de las 39 del set.
    let pruebas = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../scenarios/fixtures/cards");
    let db = match CardDb::from_dirs(&[&cartas, &pruebas]) {
        Ok(db) => db,
        Err(e) => {
            eprintln!("no se pueden cargar las cartas: {e}");
            return 2;
        }
    };
    let resultados: Vec<Resultado> = ficheros
        .iter()
        .map(|f| Resultado {
            fichero: f.display().to_string(),
            estado: ejecutar_fichero(f, &db),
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

fn ejecutar_fichero(f: &Path, db: &CardDb) -> Estado {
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
    match ejecutar(&esc, db) {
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

type Refs = BTreeMap<String, Vec<u64>>;

fn paso(nombre: &str) -> Result<Step, String> {
    Ok(match nombre {
        "Untap" => Step::Untap,
        "Upkeep" => Step::Upkeep,
        "Draw" => Step::Draw,
        "PrecombatMain" => Step::PrecombatMain,
        "BeginCombat" => Step::BeginCombat,
        "DeclareAttackers" => Step::DeclareAttackers,
        "DeclareBlockers" => Step::DeclareBlockers,
        "CombatDamage" => Step::CombatDamage,
        "EndCombat" => Step::EndCombat,
        "PostcombatMain" => Step::PostcombatMain,
        "End" => Step::End,
        "Cleanup" => Step::Cleanup,
        otro => return Err(format!("paso desconocido: {otro}")),
    })
}

/// Cada referencia de `setup` con todas las encarnaciones que tuvo su objeto (400.7).
fn encarnaciones(g: &Game, iniciales: &BTreeMap<String, u64>) -> Refs {
    let mut siguiente = BTreeMap::new();
    for e in g.state().log() {
        if let Event::ZoneChange {
            object, new_object, ..
        } = e
        {
            siguiente.insert(*object, *new_object);
        }
    }
    iniciales
        .iter()
        .map(|(nombre, ini)| {
            let mut cadena = vec![*ini];
            while let Some(n) = siguiente.get(cadena.last().unwrap()) {
                cadena.push(*n);
            }
            (nombre.clone(), cadena)
        })
        .collect()
}

fn ejecutar(esc: &Value, db: &CardDb) -> Result<(), String> {
    let jugadores: Vec<&str> = esc["players"]
        .as_array()
        .ok_or("falta players")?
        .iter()
        .filter_map(Value::as_str)
        .collect();
    let setup = esc.get("setup").and_then(Value::as_object);
    let expect_state = esc.get("expect_state").and_then(Value::as_object);
    for j in setup.into_iter().flat_map(|s| s.keys()) {
        if !jugadores.contains(&j.as_str()) {
            return Err(format!("setup: jugador desconocido {j}"));
        }
    }
    let nombres = |p: usize, k: &str| -> Vec<String> {
        setup
            .and_then(|s| s.get(jugadores[p]))
            .and_then(|p| p.get(k))
            .and_then(Value::as_array)
            .map(|a| a.iter().map(nombre_carta).collect())
            .unwrap_or_default()
    };
    let bibliotecas: Vec<Vec<String>> = (0..jugadores.len())
        .map(|p| nombres(p, "library"))
        .collect();
    let mut g = match esc.get("start") {
        Some(s) => {
            let activo = s["active_player"].as_str().unwrap_or("");
            let activo = jugadores
                .iter()
                .position(|j| *j == activo)
                .ok_or(format!("start: jugador desconocido {activo}"))?;
            Game::at_step(
                0,
                bibliotecas,
                db.clone(),
                activo,
                paso(s["step"].as_str().unwrap_or(""))?,
            )
        }
        None => Game::new(0, bibliotecas, db.clone()),
    };
    // Cada posición de `setup` guarda su id inicial; la referencia sigue al objeto (400.7).
    let mut iniciales: BTreeMap<String, u64> = BTreeMap::new();
    for (p, j) in jugadores.iter().enumerate() {
        for (i, id) in g.state().library(p).iter().enumerate() {
            iniciales.insert(format!("{j}.library[{i}]"), *id);
        }
        for (clave, zona) in [("hand", Zone::Hand), ("battlefield", Zone::Battlefield)] {
            for (i, carta) in nombres(p, clave).iter().enumerate() {
                let id = g.place(p, carta, zona);
                iniciales.insert(format!("{j}.{clave}[{i}]"), id);
            }
        }
        if let Some(v) = setup
            .and_then(|s| s.get(*j))
            .and_then(|p| p.get("life"))
            .and_then(Value::as_i64)
        {
            g.set_life(p, v as i32);
        }
    }
    let acciones = esc["actions"].as_array().cloned().unwrap_or_default();
    // Sin acciones solo se comprueba el montaje: la partida no llega a arrancar.
    if !acciones.is_empty() {
        g.begin();
    }
    for (i, a) in acciones.iter().enumerate() {
        let nombre = a["action"].as_str().unwrap_or("?");
        let jugador = a["player"].as_str().unwrap_or("");
        let jugador = jugadores
            .iter()
            .position(|j| *j == jugador)
            .ok_or(format!("acción {i}: jugador desconocido {jugador}"))?;
        let refs = encarnaciones(&g, &iniciales);
        let accion = convertir(a, nombre, &jugadores, &refs)
            .map_err(|m| format!("acción {i} ({nombre}): {m}"))?;
        let antes = g.digest();
        let res = g.apply(jugador, accion);
        if a["illegal"].as_bool() == Some(true) {
            match res {
                Ok(()) => return Err(format!("acción {i} ({nombre}): debía ser ilegal")),
                Err(_) if g.digest() != antes => {
                    return Err(format!("acción {i} ({nombre}): la ilegal cambió el estado"))
                }
                Err(_) => {}
            }
        } else if let Err(e) = res {
            return Err(format!("acción {i} ({nombre}): ilegal: {}", e.0));
        }
    }

    let refs = encarnaciones(&g, &iniciales);
    if let Some(exp) = esc.get("expect_events") {
        comparar_eventos_con(exp, g.state().log(), &jugadores, &refs)?;
    }
    if let Some(exp) = expect_state {
        for (j, zonas) in exp {
            let p = jugadores
                .iter()
                .position(|x| x == j)
                .ok_or(format!("expect_state: jugador desconocido {j}"))?;
            if let Some(esperado) = zonas.get("life").and_then(Value::as_i64) {
                let real = i64::from(g.state().life(p));
                if real != esperado {
                    return Err(format!(
                        "estado {j}.life: esperado {esperado}, obtenido {real}"
                    ));
                }
            }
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
                    .state()
                    .zone(zona, Some(p))
                    .iter()
                    .filter(|id| g.state().object(**id).is_some_and(|o| o.owner == p))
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

/// Objeto vivo al que apunta una referencia `jugador.zona[i]`.
fn objeto(v: &Value, refs: &Refs) -> Result<u64, String> {
    let nombre = v.as_str().ok_or("referencia que no es texto")?;
    refs.get(nombre)
        .and_then(|c| c.last().copied())
        .ok_or(format!("referencia desconocida {nombre}"))
}

fn objetos(v: &Value, refs: &Refs) -> Result<Vec<u64>, String> {
    v.as_array()
        .map(|a| a.iter().map(|x| objeto(x, refs)).collect())
        .unwrap_or(Ok(vec![]))
}

fn convertir(a: &Value, nombre: &str, jugadores: &[&str], refs: &Refs) -> Result<Action, String> {
    Ok(match nombre {
        "keep" => Action::Keep,
        "mulligan" => Action::Mulligan,
        "pass_priority" => Action::PassPriority,
        "put_on_bottom" => Action::PutOnBottom {
            count: a["count"].as_u64().unwrap_or(1) as usize,
            cards: match a.get("cards") {
                Some(c) => Some(objetos(c, refs)?),
                None => None,
            },
        },
        "discard" => Action::Discard {
            cards: objetos(&a["cards"], refs)?,
        },
        "cast_spell" => {
            if a["targets"].as_array().is_some_and(|t| {
                t.iter()
                    .any(|x| x.as_str().is_some_and(|s| jugadores.contains(&s)))
            }) {
                return Err("no soportado: objetivo que es un jugador".into());
            }
            Action::CastSpell {
                spell: objeto(&a["spell"], refs)?,
                targets: objetos(&a["targets"], refs)?,
                x: a["x"].as_u64().unwrap_or(0) as u32,
                offspring: a["offspring"].as_bool().unwrap_or(false),
            }
        }
        "activate_ability" if a["ability"] == "mana" => Action::ActivateMana {
            source: objeto(&a["source"], refs)?,
            color: match a["color"].as_str() {
                None => None,
                Some(c) => Some(
                    serde_json::from_value(Value::from(c))
                        .map_err(|_| format!("color desconocido {c}"))?,
                ),
            },
        },
        "activate_ability" => Action::ActivateAbility {
            source: objeto(&a["source"], refs)?,
            ability: a["ability"].as_str().ok_or("falta `ability`")?.to_string(),
            targets: objetos(&a["targets"], refs)?,
        },
        "assign_combat_damage" => {
            let mut v = Vec::new();
            for x in a["assignments"].as_array().cloned().unwrap_or_default() {
                let destino = match x["target"].as_str() {
                    Some(n) if jugadores.contains(&n) => DamageTarget::Player(
                        jugadores.iter().position(|j| *j == n).expect("existe"),
                    ),
                    _ => DamageTarget::Object(objeto(&x["target"], refs)?),
                };
                let cantidad = x["amount"].as_i64().ok_or("falta `amount`")? as i32;
                v.push((objeto(&x["source"], refs)?, destino, cantidad));
            }
            Action::AssignCombatDamage { assignments: v }
        }
        "choose" => Action::Choose {
            yes: a["yes"].as_bool().ok_or("choose necesita `yes`")?,
        },
        "declare_attackers" => {
            let mut v = Vec::new();
            for x in a["attackers"].as_array().cloned().unwrap_or_default() {
                let atacado = match x.get("attacked").and_then(Value::as_str) {
                    Some(n) => Some(
                        jugadores
                            .iter()
                            .position(|j| *j == n)
                            .ok_or(format!("jugador desconocido {n}"))?,
                    ),
                    None => None,
                };
                v.push((objeto(&x["ref"], refs)?, atacado));
            }
            Action::DeclareAttackers { attackers: v }
        }
        "declare_blockers" => {
            let mut v = Vec::new();
            for x in a["blockers"].as_array().cloned().unwrap_or_default() {
                v.push((objeto(&x["ref"], refs)?, objeto(&x["blocking"], refs)?));
            }
            Action::DeclareBlockers { blockers: v }
        }
        otra => return Err(format!("no soportado: {otra}")),
    })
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

/// El esperado solo compara sus campos; un jugador puede darse por nombre y un objeto
/// por referencia (cualquiera de sus encarnaciones sirve).
fn coincide(esperado: &Value, real: &Value, jugadores: &[&str], refs: &Refs) -> bool {
    let (Some(e), Some(r)) = (esperado.as_object(), real.as_object()) else {
        return false;
    };
    e.iter().all(|(k, v)| match (v, r.get(k)) {
        (Value::String(s), Some(Value::Number(n))) => match refs.get(s) {
            Some(cadena) => n.as_u64().is_some_and(|n| cadena.contains(&n)),
            None => jugadores.iter().position(|j| j == s).map(|i| i as u64) == n.as_u64(),
        },
        (v, Some(x)) => v == x,
        (_, None) => false,
    })
}

#[cfg(test)]
fn comparar_eventos(exp: &Value, log: &[Event], jugadores: &[&str]) -> Result<(), String> {
    comparar_eventos_con(exp, log, jugadores, &Refs::new())
}

fn comparar_eventos_con(
    exp: &Value,
    log: &[Event],
    jugadores: &[&str],
    refs: &Refs,
) -> Result<(), String> {
    let esperados = exp["events"].as_array().cloned().unwrap_or_default();
    let reales: Vec<Value> = log.iter().map(plano).collect();
    let tipo = |v: &Value| v["type"].as_str().unwrap_or("?").to_string();
    if exp["mode"] == "subsequence" {
        let mut pos = 0;
        for (i, e) in esperados.iter().enumerate() {
            match reales[pos..]
                .iter()
                .position(|r| coincide(e, r, jugadores, refs))
            {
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
            (Some(e), Some(r)) if coincide(e, r, jugadores, refs) => {}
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
            tapped: false,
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
