//! Turnos, prioridad y pila para N jugadores (F3-5).

use engine::events::{DamageTarget, Event, Step};
use engine::flow::{Action, CardDb, Decision, Game};
use engine::state::Zone;
use std::path::Path;

fn db() -> CardDb {
    CardDb::from_dir(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../../cards")).unwrap()
}

fn libs(n: usize, size: usize) -> Vec<Vec<String>> {
    (0..n).map(|_| vec!["Forest".to_string(); size]).collect()
}

/// Partida que empieza en un paso, ya arrancada.
fn en_paso(jugadores: usize, activo: usize, paso: Step, montaje: impl FnOnce(&mut Game)) -> Game {
    let mut g = Game::at_step(7, libs(jugadores, 10), db(), activo, paso);
    montaje(&mut g);
    g.begin();
    g
}

fn quien_tiene_prioridad(g: &Game) -> usize {
    g.pending()
        .iter()
        .find(|(_, d)| matches!(d, Decision::Priority))
        .map(|(p, _)| *p)
        .expect("alguien debería tener prioridad")
}

fn pasar(g: &mut Game) {
    let p = quien_tiene_prioridad(g);
    g.apply(p, Action::PassPriority).unwrap();
}

fn pasos(g: &Game) -> Vec<Step> {
    g.state()
        .log()
        .iter()
        .filter_map(|e| match e {
            Event::StepBegins { step, .. } => Some(*step),
            _ => None,
        })
        .collect()
}

fn cuenta(g: &Game, f: impl Fn(&Event) -> bool) -> usize {
    g.state().log().iter().filter(|e| f(e)).count()
}

fn mano(g: &Game, p: usize) -> usize {
    g.state().zone(Zone::Hand, Some(p)).len()
}

fn cementerio(g: &Game, p: usize) -> usize {
    g.state().zone(Zone::Graveyard, Some(p)).len()
}

fn pila(g: &Game) -> Vec<u64> {
    g.state().zone(Zone::Stack, None).to_vec()
}

#[test]
fn orden_de_pasos() {
    let mut g = en_paso(2, 0, Step::Upkeep, |_| {});
    for _ in 0..40 {
        if g.active() == 1 && g.step() == Step::Upkeep {
            break;
        }
        pasar(&mut g);
        pasar(&mut g);
    }
    assert_eq!(
        pasos(&g),
        vec![
            Step::Draw,
            Step::PrecombatMain,
            Step::BeginCombat,
            Step::EndCombat,
            Step::PostcombatMain,
            Step::End,
            Step::Cleanup,
            Step::Untap,
            Step::Upkeep
        ]
    );
    assert_eq!(g.active(), 1);
}

fn dos_en_mulligan() -> Game {
    let mut g = Game::new(1, libs(2, 10), db());
    g.begin();
    g
}

#[test]
fn r1_sin_robo_primer_turno_2j() {
    let mut g = dos_en_mulligan();
    // 103.5: decide primero quien empieza.
    assert_eq!(g.pending(), vec![(0, Decision::Mulligan)]);
    assert!(g.apply(1, Action::Keep).is_err());
    g.apply(0, Action::Keep).unwrap();
    assert_eq!(g.pending(), vec![(1, Decision::Mulligan)]);
    g.apply(1, Action::Keep).unwrap();
    assert_eq!((mano(&g, 0), mano(&g, 1)), (7, 7));
    assert_eq!((g.active(), g.step()), (0, Step::Upkeep));
    pasar(&mut g);
    pasar(&mut g);
    assert_eq!(g.step(), Step::PrecombatMain);
    assert!(!pasos(&g).contains(&Step::Draw));
    assert_eq!(cuenta(&g, |e| matches!(e, Event::CardDrawn { .. })), 14);
    assert_eq!(g.state().library(0).len(), 3);
    // El segundo turno sí roba.
    while g.active() == 0 {
        pasar(&mut g);
    }
    while g.step() != Step::Draw {
        pasar(&mut g);
    }
    assert_eq!(mano(&g, 1), 8);
}

#[test]
fn con_3j_todos_roban() {
    let mut g = Game::new(1, libs(3, 10), db());
    g.begin();
    for p in 0..3 {
        g.apply(p, Action::Keep).unwrap();
    }
    for _ in 0..3 {
        pasar(&mut g);
    }
    assert_eq!(g.step(), Step::Draw);
    assert_eq!(mano(&g, 0), 8);
}

#[test]
fn prioridad_en_orden_de_turno_4j() {
    let mut g = en_paso(4, 1, Step::PrecombatMain, |_| {});
    for _ in 0..4 {
        pasar(&mut g);
    }
    let orden: Vec<usize> = g
        .state()
        .log()
        .iter()
        .filter_map(|e| match e {
            Event::PriorityPassed { player } => Some(*player),
            _ => None,
        })
        .collect();
    assert_eq!(orden, vec![1, 2, 3, 0]);
    assert_eq!(g.step(), Step::BeginCombat);
    assert_eq!(quien_tiene_prioridad(&g), 1);
}

fn con_hechizos(jugadores: usize) -> (Game, Vec<u64>) {
    let mut ids = Vec::new();
    let g = en_paso(jugadores, 0, Step::PrecombatMain, |g| {
        ids.push(g.place(0, "Giant Growth", Zone::Hand));
        ids.push(g.place(0, "Giant Growth", Zone::Hand));
        ids.push(g.place(0, "test_creature 2/2", Zone::Battlefield));
        ids.push(g.place(1, "Giant Growth", Zone::Hand));
        // Maná para pagar los hechizos (F3-6).
        for p in [0, 0, 1] {
            g.place(p, "Forest", Zone::Battlefield);
        }
    });
    (g, ids)
}

#[test]
fn pila_lifo() {
    let (mut g, ids) = con_hechizos(2);
    g.apply(
        0,
        Action::CastSpell {
            x: 0,
            spell: ids[0],
            targets: vec![ids[2]],
            offspring: false,
        },
    )
    .unwrap();
    g.apply(
        0,
        Action::CastSpell {
            x: 0,
            spell: ids[1],
            targets: vec![ids[2]],
            offspring: false,
        },
    )
    .unwrap();
    let p = pila(&g);
    assert_eq!(p.len(), 2);
    pasar(&mut g);
    pasar(&mut g);
    // Una ronda de pases resuelve solo el tope (117.4, 405.5).
    let resueltos: Vec<u64> = g
        .state()
        .log()
        .iter()
        .filter_map(|e| match e {
            Event::Resolved {
                object,
                countered: false,
            } => Some(*object),
            _ => None,
        })
        .collect();
    assert_eq!(resueltos, vec![p[1]]);
    assert_eq!(pila(&g), vec![p[0]]);
    assert_eq!(cementerio(&g, 0), 1);
    assert_eq!(mano(&g, 0), 0);
    pasar(&mut g);
    pasar(&mut g);
    let resueltos: Vec<u64> = g
        .state()
        .log()
        .iter()
        .filter_map(|e| match e {
            Event::Resolved { object, .. } => Some(*object),
            _ => None,
        })
        .collect();
    assert_eq!(resueltos, vec![p[1], p[0]]);
    assert!(pila(&g).is_empty());
}

#[test]
fn tras_resolver_prioridad_al_activo() {
    let (mut g, ids) = con_hechizos(3);
    pasar(&mut g); // p0
    assert_eq!(quien_tiene_prioridad(&g), 1);
    g.apply(
        1,
        Action::CastSpell {
            x: 0,
            spell: ids[3],
            targets: vec![ids[2]],
            offspring: false,
        },
    )
    .unwrap();
    for _ in 0..3 {
        pasar(&mut g); // p1, p2, p0
    }
    assert!(pila(&g).is_empty());
    assert_eq!(cementerio(&g, 1), 1);
    assert_eq!(quien_tiene_prioridad(&g), 0);
}

#[test]
fn lanzador_conserva_prioridad() {
    let (mut g, ids) = con_hechizos(2);
    g.apply(
        0,
        Action::CastSpell {
            x: 0,
            spell: ids[0],
            targets: vec![ids[2]],
            offspring: false,
        },
    )
    .unwrap();
    assert_eq!(quien_tiene_prioridad(&g), 0);
    let antes = g.digest();
    assert!(g
        .apply(
            1,
            Action::CastSpell {
                x: 0,
                spell: ids[3],
                targets: vec![ids[2]],
                offspring: false,
            }
        )
        .is_err());
    assert_eq!(g.digest(), antes);
    g.apply(
        0,
        Action::CastSpell {
            x: 0,
            spell: ids[1],
            targets: vec![ids[2]],
            offspring: false,
        },
    )
    .unwrap();
    assert_eq!(
        cuenta(&g, |e| matches!(e, Event::SpellCast { player: 0, .. })),
        2
    );
}

#[test]
fn accion_ilegal_no_cambia_estado() {
    let (mut g, ids) = con_hechizos(2);
    let antes = g.digest();
    assert!(g
        .apply(
            1,
            Action::CastSpell {
                x: 0,
                spell: ids[3],
                targets: vec![ids[2]],
                offspring: false,
            }
        )
        .is_err());
    assert!(g.apply(1, Action::PassPriority).is_err());
    assert!(g.apply(0, Action::Keep).is_err());
    assert!(g
        .apply(
            0,
            Action::CastSpell {
                x: 0,
                spell: ids[3],
                targets: vec![],
                offspring: false,
            }
        )
        .is_err()); // carta ajena
    assert!(g
        .apply(
            0,
            Action::CastSpell {
                x: 0,
                spell: ids[2],
                targets: vec![],
                offspring: false,
            }
        )
        .is_err()); // no está en la mano
    assert_eq!(g.digest(), antes);
}

#[test]
fn mulligan_londres() {
    let mut g = dos_en_mulligan();
    g.apply(0, Action::Mulligan).unwrap();
    g.apply(0, Action::Mulligan).unwrap();
    // Se decide viendo siete cartas; aún no se ha puesto nada al fondo.
    assert_eq!((mano(&g, 0), g.state().library(0).len()), (7, 3));
    assert_eq!(g.pending(), vec![(0, Decision::Mulligan)]);
    g.apply(0, Action::Keep).unwrap();
    assert_eq!(g.pending(), vec![(0, Decision::PutOnBottom { count: 2 })]);
    let antes = g.digest();
    assert!(g.apply(0, Action::Keep).is_err());
    assert!(g.apply(1, Action::Keep).is_err());
    assert!(g
        .apply(
            0,
            Action::PutOnBottom {
                count: 1,
                cards: None
            }
        )
        .is_err());
    assert_eq!(g.digest(), antes);
    g.apply(
        0,
        Action::PutOnBottom {
            count: 2,
            cards: None,
        },
    )
    .unwrap();
    g.apply(1, Action::Keep).unwrap();
    assert_eq!((mano(&g, 0), g.state().library(0).len()), (5, 5));
    assert_eq!((mano(&g, 1), g.state().library(1).len()), (7, 3));
    // Barajado inicial + uno por mulligan.
    assert_eq!(
        cuenta(&g, |e| matches!(
            e,
            Event::LibraryReordered { player: 0, .. }
        )),
        3
    );
    assert_eq!(g.step(), Step::Upkeep);
}

/// R2: la 2/2 de alice ataca y la 3/3 de bob bloquea.
fn combate_r2() -> (Game, u64, u64) {
    let (mut a, mut b) = (0, 0);
    let mut g = en_paso(2, 0, Step::DeclareAttackers, |g| {
        a = g.place(0, "test_creature 2/2", Zone::Battlefield);
        b = g.place(1, "test_creature 3/3", Zone::Battlefield);
    });
    g.apply(
        0,
        Action::DeclareAttackers {
            attackers: vec![(a, Some(1))],
        },
    )
    .unwrap();
    pasar(&mut g);
    pasar(&mut g);
    g.apply(
        1,
        Action::DeclareBlockers {
            blockers: vec![(b, a)],
        },
    )
    .unwrap();
    (g, a, b)
}

#[test]
fn limpieza_quita_danio_a_todos() {
    let (mut g, a, b) = combate_r2();
    pasar(&mut g);
    pasar(&mut g);
    assert!(
        cuenta(&g, |e| matches!(
            e,
            Event::DamageDealt { target: DamageTarget::Object(x), amount: 2, combat: true, .. } if *x == b
        )) == 1
    );
    assert!(!g.state().exists(a), "la 2/2 muere con 3 de daño (704.5g)");
    assert_eq!(g.state().damage(b), 2);
    while !pasos(&g).contains(&Step::Cleanup) {
        pasar(&mut g);
    }
    assert_eq!(g.state().damage(b), 0);
    assert_eq!(
        cuenta(
            &g,
            |e| matches!(e, Event::DamageRemoved { object } if *object == b)
        ),
        1
    );
    assert_eq!(g.state().zone(Zone::Battlefield, None).len(), 1);
    sin_prioridad_en_limpieza(&g);
}

fn sin_prioridad_en_limpieza(g: &Game) {
    let log = g.state().log();
    let i = log
        .iter()
        .position(|e| {
            matches!(
                e,
                Event::StepBegins {
                    step: Step::Cleanup,
                    ..
                }
            )
        })
        .unwrap();
    let j = log
        .iter()
        .position(|e| {
            matches!(
                e,
                Event::StepBegins {
                    step: Step::Untap,
                    ..
                }
            )
        })
        .unwrap();
    assert!(j > i);
    assert!(log[i..j]
        .iter()
        .all(|e| !matches!(e, Event::PriorityPassed { .. })));
}

#[test]
fn descarte_a_siete() {
    let mut cartas = Vec::new();
    let mut g = en_paso(2, 0, Step::End, |g| {
        for _ in 0..9 {
            cartas.push(g.place(0, "Forest", Zone::Hand));
        }
    });
    pasar(&mut g);
    pasar(&mut g);
    assert_eq!(g.pending(), vec![(0, Decision::Discard { count: 2 })]);
    let antes = g.digest();
    assert!(g
        .apply(
            0,
            Action::Discard {
                cards: vec![cartas[0]]
            }
        )
        .is_err());
    assert!(g
        .apply(
            1,
            Action::Discard {
                cards: vec![cartas[0], cartas[1]]
            }
        )
        .is_err());
    assert_eq!(g.digest(), antes);
    g.apply(
        0,
        Action::Discard {
            cards: vec![cartas[0], cartas[1]],
        },
    )
    .unwrap();
    assert_eq!((mano(&g, 0), cementerio(&g, 0)), (7, 2));
    assert_eq!((g.active(), g.step()), (1, Step::Upkeep));
    sin_prioridad_en_limpieza(&g);
}

#[test]
fn sba_vida_cero_y_danio_letal() {
    // 704.5a
    let mut g = en_paso(2, 0, Step::PrecombatMain, |g| g.set_life(1, 0));
    let log = g.state().log().to_vec();
    assert!(log
        .iter()
        .any(|e| matches!(e, Event::PlayerLost { player: 1, .. })));
    assert_eq!(log.last(), Some(&Event::GameOver { winner: Some(0) }));
    assert!(g.pending().is_empty());
    assert!(g.apply(0, Action::PassPriority).is_err());
    // 704.5g: la 2/2 que bloquea a una 3/3 muere y la 3/3 sobrevive marcada.
    let (mut a, mut b) = (0, 0);
    let mut g = en_paso(2, 0, Step::DeclareAttackers, |g| {
        a = g.place(0, "test_creature 3/3", Zone::Battlefield);
        b = g.place(1, "test_creature 2/2", Zone::Battlefield);
    });
    g.apply(
        0,
        Action::DeclareAttackers {
            attackers: vec![(a, Some(1))],
        },
    )
    .unwrap();
    pasar(&mut g);
    pasar(&mut g);
    g.apply(
        1,
        Action::DeclareBlockers {
            blockers: vec![(b, a)],
        },
    )
    .unwrap();
    pasar(&mut g);
    pasar(&mut g);
    assert!(!g.state().exists(b));
    assert_eq!(cementerio(&g, 1), 1);
    assert_eq!(g.state().damage(a), 2);
}

#[test]
fn jugador_que_pierde_sale_3j() {
    let mut carta = 0;
    let mut g = en_paso(3, 0, Step::PrecombatMain, |g| {
        g.set_life(1, 0);
        carta = g.place(1, "Forest", Zone::Hand);
    });
    assert!(cuenta(&g, |e| matches!(e, Event::PlayerLost { player: 1, .. })) == 1);
    assert!(!g.state().exists(carta), "sus objetos salen (800.4a)");
    assert_eq!(cuenta(&g, |e| matches!(e, Event::GameOver { .. })), 0);
    pasar(&mut g);
    assert_eq!(quien_tiene_prioridad(&g), 2, "la prioridad salta a bob");
    while g.active() == 0 {
        pasar(&mut g);
    }
    assert_eq!(g.active(), 2, "el turno salta a bob");
    while g.active() == 2 {
        pasar(&mut g);
    }
    assert_eq!(g.active(), 0);
    // Dos pierden a la vez: queda uno y la partida acaba.
    let g = en_paso(3, 0, Step::PrecombatMain, |g| {
        g.set_life(1, 0);
        g.set_life(2, -3);
    });
    assert_eq!(
        g.state().log().last(),
        Some(&Event::GameOver { winner: Some(0) })
    );
}

#[test]
fn una_sola_opcion_automatica() {
    let mut a = 0;
    let mut g = en_paso(2, 0, Step::DeclareAttackers, |g| {
        a = g.place(0, "test_creature 2/2", Zone::Battlefield);
    });
    g.apply(
        0,
        Action::DeclareAttackers {
            attackers: vec![(a, None)],
        },
    )
    .unwrap();
    assert_eq!(
        cuenta(&g, |e| matches!(
            e,
            Event::AttackerDeclared { attacked: 1, .. }
        )),
        1
    );
    // Con dos rivales hay que elegir.
    let mut g = en_paso(3, 0, Step::DeclareAttackers, |g| {
        a = g.place(0, "test_creature 2/2", Zone::Battlefield);
    });
    let antes = g.digest();
    assert!(g
        .apply(
            0,
            Action::DeclareAttackers {
                attackers: vec![(a, None)]
            }
        )
        .is_err());
    assert_eq!(g.digest(), antes);
    // Descarte que vacía la mano: sin preguntar.
    let mut g = Game::at_step(7, libs(2, 5), db(), 0, Step::End);
    g.set_max_hand(0);
    for _ in 0..3 {
        g.place(0, "Forest", Zone::Hand);
    }
    g.begin();
    pasar(&mut g);
    pasar(&mut g);
    assert_eq!(cementerio(&g, 0), 3);
    assert!(g
        .pending()
        .iter()
        .all(|(_, d)| matches!(d, Decision::Priority)));
    // La prioridad nunca es automática: con una sola opción sigue pidiéndose.
    assert_eq!(g.pending().len(), 1);
}

fn spec_flow() -> serde_yaml::Mapping {
    let texto = std::fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../spec/events.yaml"),
    )
    .unwrap();
    let v: serde_yaml::Value = serde_yaml::from_str(&texto).unwrap();
    v["events"].as_mapping().unwrap().clone()
}

#[test]
fn eventos_existen_en_spec_flow() {
    let spec = spec_flow();
    let mut juegos = Vec::new();
    let mut r2 = combate_r2().0;
    while !pasos(&r2).contains(&Step::Cleanup) {
        pasar(&mut r2);
    }
    juegos.push(r2);
    let (mut g, ids) = con_hechizos(2);
    g.apply(
        0,
        Action::CastSpell {
            x: 0,
            spell: ids[0],
            targets: vec![ids[2]],
            offspring: false,
        },
    )
    .unwrap();
    pasar(&mut g);
    pasar(&mut g);
    juegos.push(g);
    let mut f = 0;
    let mut g = en_paso(2, 0, Step::PrecombatMain, |g| {
        f = g.place(0, "Forest", Zone::Battlefield);
    });
    g.apply(
        0,
        Action::ActivateMana {
            source: f,
            color: None,
        },
    )
    .unwrap();
    pasar(&mut g);
    pasar(&mut g);
    juegos.push(g);
    let mut g = dos_en_mulligan();
    g.apply(0, Action::Mulligan).unwrap();
    g.apply(0, Action::Keep).unwrap();
    g.apply(
        0,
        Action::PutOnBottom {
            count: 1,
            cards: None,
        },
    )
    .unwrap();
    g.apply(1, Action::Keep).unwrap();
    for _ in 0..13 {
        pasar(&mut g);
    }
    juegos.push(g);
    juegos.push(en_paso(2, 0, Step::PrecombatMain, |g| g.set_life(1, 0)));
    let mut a = 0;
    let mut g = en_paso(2, 0, Step::DeclareAttackers, |g| {
        a = g.place(0, "test_creature 5/5", Zone::Battlefield);
    });
    g.apply(
        0,
        Action::DeclareAttackers {
            attackers: vec![(a, None)],
        },
    )
    .unwrap();
    pasar(&mut g);
    pasar(&mut g);
    assert_eq!(g.state().life(1), 15);
    while g.active() == 0 {
        pasar(&mut g);
    }
    while g.active() == 1 {
        pasar(&mut g);
    }
    juegos.push(g);

    let mut vistos = std::collections::BTreeSet::new();
    for g in &juegos {
        for e in g.state().log() {
            let v = serde_json::to_value(e).unwrap();
            let (nombre, campos) = v.as_object().unwrap().iter().next().unwrap();
            let def = spec
                .get(nombre.as_str())
                .unwrap_or_else(|| panic!("{nombre} no está en spec/events.yaml"));
            let def = def["fields"].as_mapping().unwrap();
            let campos = campos.as_object().cloned().unwrap_or_default();
            for k in campos.keys() {
                assert!(
                    def.contains_key(k.as_str()),
                    "{nombre}.{k} no está en la spec"
                );
            }
            for (k, d) in def {
                if d["required"].as_bool() == Some(true) {
                    assert!(
                        campos.contains_key(k.as_str().unwrap()),
                        "{nombre} sin el campo obligatorio {k:?}"
                    );
                }
            }
            vistos.insert(nombre.clone());
        }
    }
    for n in [
        "StepBegins",
        "PriorityPassed",
        "SpellCast",
        "Resolved",
        "CardDrawn",
        "DamageDealt",
        "DamageRemoved",
        "AttackerDeclared",
        "BlockerDeclared",
        "LifeChanged",
        "PlayerLost",
        "GameOver",
        "Tapped",
        "Untapped",
        "ManaAdded",
        "ManaSpent",
        "ManaEmptied",
    ] {
        assert!(vistos.contains(n), "los tests no emiten {n}");
    }
}
