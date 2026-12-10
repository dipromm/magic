//! Maná y costes con una sola autoridad (F3-6).

use engine::events::{Event, Step};
use engine::flow::{Action, CardDb, Game};
use engine::state::Zone;
use std::path::Path;

fn db() -> CardDb {
    CardDb::from_dir(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../../cards")).unwrap()
}

fn pasar(g: &mut Game) {
    let p = g.pending()[0].0;
    g.apply(p, Action::PassPriority).unwrap();
}

/// Un RNG mínimo (SplitMix64) para no depender del interno del motor.
struct Azar(u64);

impl Azar {
    fn below(&mut self, n: u64) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        (z ^ (z >> 31)) % n
    }
}

#[test]
fn ofrecer_igual_que_pagar() {
    const TIERRAS: [&str; 6] = [
        "Forest",
        "Mountain",
        "Island",
        "Plains",
        "Blossoming Sands",
        "Swiftwater Cliffs",
    ];
    // Hechizos de maná sin objetivo exigido por el motor (los objetivos aún no se validan).
    const HECHIZOS: [&str; 7] = [
        "Giant Growth",
        "Rabid Bite",
        "Mind Spring",
        "Mockingbird",
        "Flame Lash",
        "Charmed Sleep",
        "Pearl of Wisdom",
    ];
    let mut az = Azar(7);
    let (mut si, mut no) = (0, 0);
    for _ in 0..1000 {
        let mut mano = Vec::new();
        let mut g = Game::at_step(1, vec![vec![], vec![]], db(), 0, Step::PrecombatMain);
        for _ in 0..az.below(6) {
            g.place(0, TIERRAS[az.below(6) as usize], Zone::Battlefield);
        }
        for _ in 0..3 {
            mano.push(g.place(0, HECHIZOS[az.below(7) as usize], Zone::Hand));
        }
        g.begin();
        if az.below(2) == 0 {
            // A veces ya hay maná en la reserva.
            let tierra = g.state().zone(Zone::Battlefield, None).first().copied();
            if let Some(t) = tierra {
                g.apply(
                    0,
                    Action::ActivateMana {
                        source: t,
                        color: None,
                    },
                )
                .unwrap();
            }
        }
        for s in mano {
            let x = az.below(4) as u32;
            let ofrecido = g.can_cast(0, s, x);
            let mut copia = g.clone();
            let antes = copia.digest();
            let r = copia.apply(
                0,
                Action::CastSpell {
                    spell: s,
                    targets: vec![],
                    x,
                    offspring: false,
                },
            );
            assert_eq!(ofrecido, r.is_ok(), "x={x}");
            if r.is_err() {
                assert_eq!(copia.digest(), antes);
                no += 1;
            } else {
                si += 1;
            }
        }
    }
    assert!(si > 100 && no > 100, "{si} {no}");
}

#[test]
fn reserva_se_vacia_al_acabar_paso() {
    let mut g = Game::at_step(1, vec![vec![], vec![]], db(), 0, Step::PrecombatMain);
    let f = g.place(0, "Forest", Zone::Battlefield);
    g.begin();
    g.apply(
        0,
        Action::ActivateMana {
            source: f,
            color: None,
        },
    )
    .unwrap();
    assert_eq!(g.state().pool(0).len(), 1);
    pasar(&mut g);
    pasar(&mut g);
    let log = g.state().log();
    let a = log
        .iter()
        .position(|e| matches!(e, Event::ManaAdded { player: 0, .. }))
        .unwrap();
    let e = log
        .iter()
        .position(|e| matches!(e, Event::ManaEmptied { player: 0, .. }))
        .unwrap();
    assert!(a < e);
    assert!(g.state().pool(0).is_empty());
}
