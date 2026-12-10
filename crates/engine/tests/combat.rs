//! Puntos de regla y combate para N jugadores (F3-10).

use engine::events::{DamageTarget, Event, Step};
use engine::flow::{Action, CardDb, Game};
use engine::registry::{rule_point_names, RulePoint};
use engine::schema::Keyword;
use engine::state::Zone;
use std::path::Path;

fn db() -> CardDb {
    CardDb::from_dir(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../../cards")).unwrap()
}

fn partida(n: usize, activo: usize, paso: Step, montaje: impl FnOnce(&mut Game)) -> Game {
    let libs = (0..n).map(|_| vec!["Forest".to_string(); 10]).collect();
    let mut g = Game::at_step(7, libs, db(), activo, paso);
    montaje(&mut g);
    g.begin();
    g
}

fn pasar_todos(g: &mut Game) {
    // Cada jugador con prioridad pasa hasta que cambie el paso.
    let paso = g.step();
    let mut n = 0;
    while g.step() == paso && n < 10 {
        let Some((p, _)) = g
            .pending()
            .into_iter()
            .find(|(_, d)| matches!(d, engine::flow::Decision::Priority))
        else {
            return;
        };
        g.apply(p, Action::PassPriority).unwrap();
        n += 1;
    }
}

fn danio(g: &Game, a: DamageTarget) -> i32 {
    g.state()
        .log()
        .iter()
        .filter_map(|e| match e {
            Event::DamageDealt { target, amount, .. } if *target == a => Some(*amount),
            _ => None,
        })
        .sum()
}

#[test]
fn once_puntos_de_regla() {
    assert_eq!(RulePoint::ALL.len(), 11);
    let md = std::fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../registry/rule_points.md"),
    )
    .unwrap();
    let nombres: Vec<String> = RulePoint::ALL.iter().map(|p| format!("{p:?}")).collect();
    assert_eq!(rule_point_names(&md), nombres);
}

#[test]
fn rule_points_expanden_keywords_concedidas() {
    let (mut volador, mut suelo) = (0, 0);
    let mut g = partida(2, 0, Step::DeclareAttackers, |g| {
        volador = g.place(0, "test_creature 2/2", Zone::Battlefield);
        suelo = g.place(1, "test_creature 2/2", Zone::Battlefield);
    });
    assert!(g.can_block(suelo, volador));
    g.grant_keyword(volador, Keyword::Flying);
    assert!(
        !g.can_block(suelo, volador),
        "una criatura sin Flying/Reach no bloquea a un volador"
    );
    g.grant_keyword(suelo, Keyword::Reach);
    assert!(g.can_block(suelo, volador));
}

/// Ataca `atq` (jugador 0) a `defensor` con los bloqueos dados y llega al paso de daño.
fn hasta_dano(g: &mut Game, atq: &[(u64, usize)], bloqueos: &[(usize, Vec<(u64, u64)>)]) {
    g.apply(
        0,
        Action::DeclareAttackers {
            attackers: atq.iter().map(|(a, d)| (*a, Some(*d))).collect(),
        },
    )
    .unwrap();
    pasar_todos(g);
    for (p, b) in bloqueos {
        g.apply(
            *p,
            Action::DeclareBlockers {
                blockers: b.clone(),
            },
        )
        .unwrap();
    }
    pasar_todos(g);
    assert_eq!(g.step(), Step::CombatDamage);
}

#[test]
fn varios_bloqueadores_orden_de_asignacion() {
    let (mut a, mut b1, mut b2) = (0, 0, 0);
    let mut g = partida(2, 0, Step::DeclareAttackers, |g| {
        a = g.place(0, "test_creature 5/5", Zone::Battlefield);
        b1 = g.place(1, "test_creature 2/2", Zone::Battlefield);
        b2 = g.place(1, "test_creature 2/2", Zone::Battlefield);
    });
    hasta_dano(&mut g, &[(a, 1)], &[(1, vec![(b1, a), (b2, a)])]);
    let asignar = |x: i32, y: i32| Action::AssignCombatDamage {
        assignments: vec![
            (a, DamageTarget::Object(b1), x),
            (a, DamageTarget::Object(b2), y),
        ],
    };
    assert!(
        g.apply(0, asignar(1, 4)).is_err(),
        "510.1c: el primero necesita letal antes"
    );
    assert!(
        g.apply(0, asignar(2, 2)).is_err(),
        "hay que asignar toda la fuerza"
    );
    g.apply(0, asignar(2, 3)).unwrap();
    assert_eq!(danio(&g, DamageTarget::Object(b2)), 3);
}

#[test]
fn r5_letal_descuenta_danio_marcado() {
    let (mut a, mut b) = (0, 0);
    let mut g = partida(2, 0, Step::DeclareAttackers, |g| {
        a = g.place(0, "Quaketusk Boar", Zone::Battlefield);
        b = g.place(1, "test_creature 4/4", Zone::Battlefield);
        g.mark_damage(b, 3);
    });
    assert_eq!(g.lethal_damage(b), 1);
    hasta_dano(&mut g, &[(a, 1)], &[(1, vec![(b, a)])]);
    g.apply(
        0,
        Action::AssignCombatDamage {
            assignments: vec![
                (a, DamageTarget::Object(b), 1),
                (a, DamageTarget::Player(1), 4),
            ],
        },
    )
    .unwrap();
    assert_eq!(g.state().life(1), 16);
}

#[test]
fn r4_sigue_bloqueado() {
    let (mut a, mut b) = (0, 0);
    let mut g = partida(2, 0, Step::DeclareAttackers, |g| {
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
    pasar_todos(&mut g);
    g.apply(
        1,
        Action::DeclareBlockers {
            blockers: vec![(b, a)],
        },
    )
    .unwrap();
    g.remove_for_test(b);
    pasar_todos(&mut g);
    assert_eq!(
        g.state().life(1),
        20,
        "509.1h y 510.1c: sigue bloqueado y no hace daño"
    );
}

#[test]
fn primer_golpe_dos_pasos() {
    let (mut a, mut b) = (0, 0);
    let mut g = partida(2, 0, Step::DeclareAttackers, |g| {
        a = g.place(0, "test_creature 3/3", Zone::Battlefield);
        b = g.place(1, "test_creature 4/4", Zone::Battlefield);
    });
    g.grant_keyword(a, Keyword::FirstStrike);
    hasta_dano(&mut g, &[(a, 1)], &[(1, vec![(b, a)])]);
    assert_eq!(danio(&g, DamageTarget::Object(b)), 3);
    assert_eq!(danio(&g, DamageTarget::Object(a)), 0);
    for p in [0, 1] {
        g.apply(p, Action::PassPriority).unwrap();
    }
    let pasos = g
        .state()
        .log()
        .iter()
        .filter(|e| {
            matches!(
                e,
                Event::StepBegins {
                    step: Step::CombatDamage,
                    ..
                }
            )
        })
        .count();
    assert_eq!(pasos, 2, "segundo paso de daño");
    for p in [0, 1] {
        g.apply(p, Action::PassPriority).unwrap();
    }
    assert_eq!(
        danio(&g, DamageTarget::Object(b)),
        3,
        "quien ya golpeó no repite"
    );
    assert_eq!(danio(&g, DamageTarget::Object(a)), 4);
}

#[test]
fn ataque_a_dos_jugadores() {
    let (mut a1, mut a2) = (0, 0);
    let mut g = partida(3, 0, Step::DeclareAttackers, |g| {
        a1 = g.place(0, "test_creature 2/2", Zone::Battlefield);
        a2 = g.place(0, "test_creature 3/3", Zone::Battlefield);
    });
    assert!(g
        .apply(
            0,
            Action::DeclareAttackers {
                attackers: vec![(a1, Some(0))]
            }
        )
        .is_err());
    g.apply(
        0,
        Action::DeclareAttackers {
            attackers: vec![(a1, Some(1)), (a2, Some(2))],
        },
    )
    .unwrap();
    pasar_todos(&mut g);
    for p in [1, 2] {
        g.apply(p, Action::DeclareBlockers { blockers: vec![] })
            .ok();
    }
    pasar_todos(&mut g);
    assert_eq!((g.state().life(1), g.state().life(2)), (18, 17));
}

#[test]
fn consultas_de_los_once_puntos() {
    let (mut a, mut b, mut c, mut eq) = (0, 0, 0, 0);
    let mut g = partida(2, 0, Step::DeclareAttackers, |g| {
        a = g.place(0, "test_creature 3/3", Zone::Battlefield);
        b = g.place(1, "test_creature 2/2", Zone::Battlefield);
        c = g.place(1, "test_creature 2/2", Zone::Battlefield);
        g.mark_damage(b, 1);
        g.mark_damage(c, 2);
        eq = g.place(0, "test_creature 1/1", Zone::Battlefield);
    });
    // Sin palabras clave que los expandan, los puntos sin consumidores responden «no».
    assert!(!g.must_block(a) && !g.has_attack_cost(a));
    assert!(!g.modifies_damage_dealt(a) && !g.replaces_destroy(a));
    // LethalDamage: solo arrollar permite el sobrante, y el letal ya marcado deja 0 (120.6).
    assert_eq!(g.lethal_damage(b), 1);
    assert_eq!(g.lethal_damage(c), 0);
    assert_eq!(g.lethal_to_spill(a, b), i32::MAX);
    g.grant_keyword(a, Keyword::Trample);
    assert_eq!(g.lethal_to_spill(a, b), 1);
    assert_eq!(g.lethal_to_spill(a, c), 0);
    // CanBeTargeted (Equip, 702.6a): solo criaturas que controla el jugador.
    assert!(g.can_be_targeted(eq, b, 0));
    g.grant_keyword(eq, Keyword::Equip);
    assert!(g.can_be_targeted(eq, a, 0));
    assert!(!g.can_be_targeted(eq, b, 0));
}
