//! Estado, zonas, eventos y determinismo (F3-3).

use engine::events::Event;
use engine::state::{GameState, Zone};

fn bibliotecas(jugadores: usize) -> Vec<Vec<String>> {
    (0..jugadores)
        .map(|j| (0..10).map(|i| format!("Carta{j}-{i}")).collect())
        .collect()
}

fn guion(g: &mut GameState) {
    g.shuffle_library(0);
    g.shuffle_library(1);
    let mut mano = Vec::new();
    for _ in 0..3 {
        let top = g.library(0)[0];
        mano.push(g.move_object(top, Zone::Hand).unwrap());
    }
    let top = g.library(0)[0];
    let campo = g.move_object(top, Zone::Battlefield).unwrap();
    g.move_object(campo, Zone::Graveyard).unwrap();
}

fn partida(semilla: u64) -> GameState {
    let mut g = GameState::new(semilla, bibliotecas(2));
    guion(&mut g);
    g
}

fn log_json(g: &GameState) -> String {
    serde_json::to_string(g.log()).unwrap()
}

#[test]
fn misma_semilla_mismo_registro_y_resumen() {
    let (a, b) = (partida(7), partida(7));
    assert_eq!(log_json(&a), log_json(&b));
    assert_eq!(a.digest(), b.digest());
}

#[test]
fn distinta_semilla_distinto_registro_y_resumen() {
    let (a, b) = (partida(7), partida(8));
    assert_ne!(log_json(&a), log_json(&b));
    assert_ne!(a.digest(), b.digest());
}

#[test]
fn copia_evoluciona_igual() {
    let mut original = GameState::new(7, bibliotecas(2));
    original.shuffle_library(0);
    let mut copia = original.clone();
    assert_eq!(original.digest(), copia.digest());
    guion(&mut copia);
    // El original no cambia al tocar la copia.
    assert_eq!(original.log().len(), 1);
    assert_ne!(original.digest(), copia.digest());
    guion(&mut original);
    assert_eq!(log_json(&original), log_json(&copia));
    assert_eq!(original.digest(), copia.digest());
}

#[test]
fn cambio_de_zona_crea_objeto_nuevo() {
    // 400.7
    let mut g = GameState::new(1, bibliotecas(2));
    let viejo = g.library(1)[0];
    let nuevo = g.move_object(viejo, Zone::Hand).unwrap();
    assert_ne!(viejo, nuevo);
    assert!(!g.exists(viejo));
    assert!(g.exists(nuevo));
    assert!(g.move_object(viejo, Zone::Hand).is_err());
    match g.log().last().unwrap() {
        Event::ZoneChange {
            object,
            new_object,
            owner,
            from,
            to,
            ..
        } => {
            assert_eq!((*object, *new_object, *owner), (viejo, nuevo, 1));
            assert_eq!((*from, *to), (Some(Zone::Library), Zone::Hand));
        }
        e => panic!("evento inesperado: {e:?}"),
    }
}

#[test]
fn cada_mutacion_emite_evento() {
    let fuentes = [
        include_str!("../src/state/mod.rs"),
        include_str!("../src/state/rng.rs"),
        include_str!("../src/state/digest.rs"),
    ];
    let mut encontradas = Vec::new();
    for src in fuentes {
        for linea in src.lines() {
            if let Some(resto) = linea.trim().strip_prefix("pub fn ") {
                if resto.contains("(&mut self") {
                    encontradas.push(resto.split('(').next().unwrap().to_string());
                }
            }
        }
    }
    encontradas.sort();
    let tabla = ["move_object", "shuffle_library"];
    assert_eq!(
        encontradas, tabla,
        "hay mutaciones fuera de la tabla del test"
    );

    let mut g = GameState::new(3, bibliotecas(2));
    for nombre in tabla {
        let antes = g.log().len();
        match nombre {
            "move_object" => {
                let id = g.library(0)[0];
                g.move_object(id, Zone::Exile).unwrap();
            }
            "shuffle_library" => g.shuffle_library(0),
            _ => unreachable!(),
        }
        assert!(g.log().len() > antes, "{nombre} no emite evento");
    }
}

#[test]
fn eventos_existen_en_spec() {
    let ruta = concat!(env!("CARGO_MANIFEST_DIR"), "/../../spec/events.yaml");
    let spec: serde_yaml::Value =
        serde_yaml::from_str(&std::fs::read_to_string(ruta).unwrap()).unwrap();
    let eventos = &spec["events"];
    let mut g = GameState::new(1, bibliotecas(1));
    g.shuffle_library(0);
    let id = g.library(0)[0];
    g.move_object(id, Zone::Hand).unwrap();
    assert_eq!(g.log().len(), 2);
    for ev in g.log() {
        let v = serde_json::to_value(ev).unwrap();
        let (nombre, campos) = v.as_object().unwrap().iter().next().unwrap();
        let def = &eventos[nombre.as_str()];
        assert!(!def.is_null(), "{nombre} no está en la spec");
        for campo in campos.as_object().unwrap().keys() {
            assert!(
                !def["fields"][campo.as_str()].is_null(),
                "{nombre}.{campo} no está en la spec"
            );
        }
    }
}

#[test]
fn n_jugadores() {
    let a = GameState::new(5, bibliotecas(4));
    let b = GameState::new(5, bibliotecas(4));
    assert_eq!(a.players(), 4);
    for j in 0..4 {
        assert_eq!(a.library(j).len(), 10);
        assert!(a.zone(Zone::Hand, Some(j)).is_empty());
        assert!(a.zone(Zone::Graveyard, Some(j)).is_empty());
    }
    assert_eq!(a.digest(), b.digest());
}
