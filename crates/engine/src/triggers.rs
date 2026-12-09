//! Disparos (603), efectos continuos activos y estáticas con `while`.
//! Los disparos se buscan en el registro desde un cursor: solo ven eventos ya ocurridos.

use crate::compile::Program;
use crate::events::{Event, ObjectId, PlayerId};
use crate::flow::Game;
use crate::refs::{CCond, CRef, Ctx};
use crate::schema::Event as TEvent;
use crate::state::Zone;
use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ContKind {
    /// Suma de fuerza y resistencia.
    PT(i32, i32),
    /// El jugador puede jugar el objeto aunque no esté en su mano.
    GrantPlay(PlayerId),
}

/// Efecto continuo en marcha. Expira al limpiar el turno `expires_turn`.
#[derive(Clone, Debug)]
pub struct ContEffect {
    pub id: u64,
    pub affected: Vec<ObjectId>,
    pub kind: ContKind,
    pub expires_turn: Option<u32>,
}

/// Habilidad disparada en la pila.
#[derive(Clone, Debug)]
pub struct AbilityItem {
    pub controller: PlayerId,
    pub source: ObjectId,
    pub targets: Vec<ObjectId>,
    pub event_object: Option<ObjectId>,
    pub program: Program,
    /// La condición `if` del disparo, que se vuelve a comprobar al resolver.
    pub cond: Option<CCond>,
}

impl Game {
    /// Fuerza actual: base más efectos continuos y estáticas activas (sin capas, F3-9).
    pub fn power(&self, id: ObjectId) -> Option<i32> {
        Some(self.info(id)?.power? + self.pt_bonus(id).0)
    }

    pub fn toughness(&self, id: ObjectId) -> Option<i32> {
        Some(self.info(id)?.toughness? + self.pt_bonus(id).1)
    }

    fn pt_bonus(&self, id: ObjectId) -> (i32, i32) {
        let (mut p, mut t) = (0, 0);
        for e in &self.effects {
            if let ContKind::PT(a, b) = e.kind {
                if e.affected.contains(&id) {
                    p += a;
                    t += b;
                }
            }
        }
        if self
            .state
            .object(id)
            .is_some_and(|o| o.zone == Zone::Battlefield)
        {
            for &src in self.state.zone(Zone::Battlefield, None) {
                let Some(prog) = self.prog(src) else { continue };
                let owner = self.controller_of(src);
                for s in &prog.statics {
                    let c = Ctx {
                        controller: owner,
                        source: src,
                        targets: &[],
                        results: &[],
                        event_object: None,
                        each: None,
                        done: false,
                    };
                    // `while`: se comprueba cada vez que se pregunta.
                    if s.cond.as_ref().is_none_or(|k| self.cond(k, &c))
                        && self.matches_filter(id, &s.affected, owner, src)
                    {
                        p += self.amount(&s.power, &c).unwrap_or(0) as i32;
                        t += self.amount(&s.toughness, &c).unwrap_or(0) as i32;
                    }
                }
            }
        }
        (p, t)
    }

    pub(crate) fn has_grant(&self, player: PlayerId, obj: ObjectId) -> bool {
        self.effects
            .iter()
            .any(|e| e.kind == ContKind::GrantPlay(player) && e.affected.contains(&obj))
    }

    /// Turno en que acaba «tu próximo turno» (el siguiente en que `player` es activo).
    pub(crate) fn end_of_next_turn(&self, player: PlayerId) -> u32 {
        let n = self.state.players();
        let k = (player + n - self.active) % n;
        self.turn + if k == 0 { n as u32 } else { k as u32 }
    }

    /// Quita los efectos que acaban con este turno (514.2).
    pub(crate) fn expire_effects(&mut self) {
        let turn = self.turn;
        self.effects
            .retain(|e| e.expires_turn.is_none_or(|t| t > turn));
    }

    /// Controlador de un objeto. Aún no hay cambio de control: es su propietario;
    /// F3-9 lo sustituirá aquí, en un solo sitio.
    pub(crate) fn controller_of(&self, id: ObjectId) -> PlayerId {
        self.state.object(id).map_or(0, |o| o.owner)
    }

    /// Pone en la pila los disparos de los eventos nuevos del registro (603.3).
    /// Devuelve si puso alguno.
    pub(crate) fn put_triggers(&mut self) -> bool {
        let from = self.log_cursor;
        self.log_cursor = self.state.log().len();
        let batch: Vec<Event> = self.state.log()[from..].to_vec();
        // Un permanente solo ve los eventos posteriores a su entrada.
        let mut entered_at: BTreeMap<ObjectId, usize> = BTreeMap::new();
        for (i, e) in batch.iter().enumerate() {
            if let Event::ZoneChange {
                new_object,
                to: Zone::Battlefield,
                ..
            } = e
            {
                entered_at.insert(*new_object, i);
            }
        }
        // APNAP simplificado: primero el jugador activo.
        let n = self.state.players();
        let mut sources: Vec<ObjectId> = self.state.zone(Zone::Battlefield, None).to_vec();
        sources.sort_by_key(|s| {
            let o = self.controller_of(*s);
            ((o + n - self.active) % n, *s)
        });
        let mut found: Vec<(ObjectId, usize, PlayerId, ObjectId, Vec<ObjectId>)> = Vec::new();
        for (i, ev) in batch.iter().enumerate() {
            let (kind, obj) = match ev {
                Event::ZoneChange {
                    new_object,
                    to: Zone::Battlefield,
                    ..
                } => (TEvent::Enters, *new_object),
                Event::SpellCast { spell, .. } => (TEvent::Cast, *spell),
                Event::AttackerDeclared { attacker, .. } => (TEvent::Attacks, *attacker),
                Event::DamageDealt { source, .. } => (TEvent::DealsDamage, *source),
                _ => continue,
            };
            for &src in &sources {
                if entered_at.get(&src).is_some_and(|j| *j > i) {
                    continue;
                }
                let Some(prog) = self.prog(src) else { continue };
                let owner = self.controller_of(src);
                for (k, tp) in prog.triggers.iter().enumerate() {
                    if tp.trigger.event != kind {
                        continue;
                    }
                    let c = Ctx {
                        controller: owner,
                        source: src,
                        targets: &[],
                        results: &[],
                        event_object: Some(obj),
                        each: None,
                        done: false,
                    };
                    if let Some(s) = &tp.trigger.source {
                        let ok = CRef::parse(&s.0, None)
                            .ok()
                            .is_some_and(|r| self.ref_obj(&r, &c) == Some(obj));
                        if !ok {
                            continue;
                        }
                    }
                    if let Some(f) = &tp.trigger.filter {
                        let zone = self.state.object(obj).map(|o| o.zone);
                        let f = crate::schema::Filter {
                            zone: f.zone.or(zone.map(to_schema)),
                            ..f.clone()
                        };
                        if !self.matches_filter(obj, &f, owner, src) {
                            continue;
                        }
                    }
                    if tp.cond.as_ref().is_some_and(|k| !self.cond(k, &c)) {
                        continue;
                    }
                    // 603.3d: los objetivos de un disparo los elige su controlador. Aún no hay
                    // decisión de objetivos para disparos, así que se descartan (no soportado).
                    if tp.targets.iter().any(|t| t.min > 0) {
                        continue;
                    }
                    found.push((src, k, owner, obj, Vec::new()));
                }
            }
        }
        let any = !found.is_empty();
        for (src, k, owner, obj, targets) in found {
            let prog = self.prog(src).expect("existe");
            let tp = &prog.triggers[k];
            let card = self
                .state
                .object(src)
                .map(|o| o.card.clone())
                .unwrap_or_default();
            self.state.emit(Event::TriggerPut {
                controller: owner,
                source: src,
                ability: format!("{card}#{}", tp.index),
                targets: targets.clone(),
            });
            self.stack
                .push(crate::flow::Item::Ability(Box::new(AbilityItem {
                    controller: owner,
                    source: src,
                    targets,
                    event_object: Some(obj),
                    program: tp.program.clone(),
                    cond: tp.cond.clone(),
                })));
        }
        any
    }
}

fn to_schema(z: Zone) -> crate::schema::Zone {
    use crate::schema::Zone as S;
    match z {
        Zone::Battlefield => S::Battlefield,
        Zone::Exile => S::Exile,
        Zone::Graveyard => S::Graveyard,
        Zone::Hand => S::Hand,
        Zone::Library => S::Library,
        Zone::Stack => S::Stack,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::compile::{Chooser, Eff, Op, OpKind};
    use crate::events::{DamageTarget, Step};
    use crate::flow::{Action, CardDb, Decision, Resolution};
    use crate::refs::CAmount;
    use crate::schema::Filter;
    use std::path::Path;
    use std::sync::Arc;

    fn db() -> CardDb {
        CardDb::from_dir(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../../cards")).unwrap()
    }

    fn juego(db: CardDb, n: usize) -> Game {
        Game::at_step(1, vec![vec![]; n], db, 0, Step::PrecombatMain)
    }

    fn pasar_dos(g: &mut Game) {
        g.apply(0, Action::PassPriority).unwrap();
        g.apply(1, Action::PassPriority).unwrap();
    }

    fn tapear(g: &mut Game, tierras: &[ObjectId]) {
        for t in tierras {
            g.apply(
                0,
                Action::ActivateMana {
                    source: *t,
                    color: None,
                },
            )
            .unwrap();
        }
    }

    fn n_trigger_put(g: &Game) -> usize {
        g.state()
            .log()
            .iter()
            .filter(|e| matches!(e, Event::TriggerPut { .. }))
            .count()
    }

    /// Fecund en la mano con 5 bosques y una criatura 1/3 en la mano.
    fn con_fecund() -> (Game, ObjectId, ObjectId, Vec<ObjectId>) {
        let mut g = juego(db(), 2);
        let cria = g.place(0, "test_creature 1/3", Zone::Hand);
        let fecund = g.place(0, "Fecund Greenshell", Zone::Hand);
        let bosques: Vec<_> = (0..5)
            .map(|_| g.place(0, "Forest", Zone::Battlefield))
            .collect();
        for _ in 0..3 {
            g.place(0, "Forest", Zone::Library);
        }
        g.begin();
        (g, cria, fecund, bosques)
    }

    #[test]
    fn solo_eventos_ocurridos() {
        let (mut g, cria, fecund, bosques) = con_fecund();
        g.apply(
            0,
            Action::CastSpell {
                spell: cria,
                targets: vec![],
                x: 0,
            },
        )
        .unwrap();
        pasar_dos(&mut g);
        assert_eq!(n_trigger_put(&g), 0, "Fecund aún no está en el campo");
        tapear(&mut g, &bosques);
        g.apply(
            0,
            Action::CastSpell {
                spell: fecund,
                targets: vec![],
                x: 0,
            },
        )
        .unwrap();
        pasar_dos(&mut g);
        // Solo Fecund se ve a sí misma entrar; la criatura anterior no dispara nada.
        assert_eq!(n_trigger_put(&g), 1);
    }

    #[test]
    fn fecund_no_dispara_con_4_2() {
        let mut g = juego(db(), 2);
        let pathmaker = g.place(0, "Alania's Pathmaker", Zone::Hand);
        g.place(0, "Fecund Greenshell", Zone::Battlefield);
        let montes: Vec<_> = (0..4)
            .map(|_| g.place(0, "Mountain", Zone::Battlefield))
            .collect();
        for _ in 0..3 {
            g.place(0, "Forest", Zone::Library);
        }
        g.begin();
        tapear(&mut g, &montes);
        g.apply(
            0,
            Action::CastSpell {
                spell: pathmaker,
                targets: vec![],
                x: 0,
            },
        )
        .unwrap();
        pasar_dos(&mut g);
        // Solo el disparo de Pathmaker: el `if` de Fecund es falso al disparar.
        assert_eq!(n_trigger_put(&g), 1);
    }

    #[test]
    fn if_al_disparar_y_al_resolver() {
        let (mut g, cria, fecund, bosques) = con_fecund();
        tapear(&mut g, &bosques);
        g.apply(
            0,
            Action::CastSpell {
                spell: fecund,
                targets: vec![],
                x: 0,
            },
        )
        .unwrap();
        pasar_dos(&mut g);
        assert_eq!(n_trigger_put(&g), 1);
        // Resolver el disparo de Fecund (4/6 entra): cima es Forest y se pregunta.
        pasar_dos(&mut g);
        assert_eq!(g.pending(), vec![(0, Decision::Choose)]);
        g.apply(0, Action::Choose { yes: false }).unwrap();
        // Una 1/3 entra: dispara; antes de resolver sube su fuerza y la condición ya es falsa.
        g.apply(
            0,
            Action::CastSpell {
                spell: cria,
                targets: vec![],
                x: 0,
            },
        )
        .unwrap();
        pasar_dos(&mut g);
        assert_eq!(n_trigger_put(&g), 2, "al disparar: 3 > 1");
        let nueva = *g.state().zone(Zone::Battlefield, None).last().unwrap();
        g.effects.push(ContEffect {
            id: 1,
            affected: vec![nueva],
            kind: ContKind::PT(5, 0),
            expires_turn: None,
        });
        let reveladas = |g: &Game| {
            g.state()
                .log()
                .iter()
                .filter(|e| matches!(e, Event::Revealed { .. }))
                .count()
        };
        let antes = reveladas(&g);
        pasar_dos(&mut g);
        assert_eq!(reveladas(&g), antes, "al resolver: 6 > 3, no hace nada");
        assert!(g.pending().iter().all(|(_, d)| *d == Decision::Priority));
    }

    #[test]
    fn while_siempre() {
        let mut g = juego(db(), 2);
        let fecund = g.place(0, "Fecund Greenshell", Zone::Battlefield);
        let mut tierras: Vec<_> = (0..9)
            .map(|_| g.place(0, "Forest", Zone::Battlefield))
            .collect();
        g.begin();
        assert_eq!(g.power(fecund), Some(4));
        tierras.push(g.place_for_test(0, "Forest"));
        assert_eq!(g.power(fecund), Some(6));
        assert_eq!(g.toughness(fecund), Some(8));
        g.state_mut()
            .move_object(tierras[0], Zone::Graveyard)
            .unwrap();
        assert_eq!(
            g.power(fecund),
            Some(4),
            "al quitar una tierra vuelve a la base"
        );
    }

    #[test]
    fn for_each_y_chooser() {
        let mut g = juego(db(), 2);
        let fuente = g.place(0, "test_creature 2/2", Zone::Battlefield);
        let rival = g.place(1, "test_creature 3/3", Zone::Battlefield);
        g.begin();
        let danio = Op {
            optional: true,
            chooser: Chooser::Opponent,
            cond: None,
            kind: OpKind::Eff(Eff::DealDamage {
                source: crate::refs::CRef::SelfRef,
                target: crate::refs::CRef::Each,
                amount: CAmount::Fixed(1),
            }),
        };
        let filtro = Filter {
            types: vec![crate::schema::CardType::Creature],
            ..Default::default()
        };
        let prog = Arc::new(vec![Op {
            optional: false,
            chooser: Chooser::Controller,
            cond: None,
            kind: OpKind::ForEach {
                filter: filtro,
                body: Arc::new(vec![danio]),
            },
        }]);
        g.drive(Resolution::new(prog, 0, fuente, vec![], None));
        // Decide el rival, no el controlador.
        assert_eq!(g.pending(), vec![(1, Decision::Choose)]);
        g.apply(1, Action::Choose { yes: true }).unwrap();
        assert_eq!(g.pending(), vec![(1, Decision::Choose)]);
        g.apply(1, Action::Choose { yes: false }).unwrap();
        assert_eq!(g.pending(), vec![(0, Decision::Priority)]);
        let danios: Vec<_> = g
            .state()
            .log()
            .iter()
            .filter_map(|e| match e {
                Event::DamageDealt {
                    target: DamageTarget::Object(o),
                    ..
                } => Some(*o),
                _ => None,
            })
            .collect();
        assert_eq!(
            danios,
            vec![fuente],
            "solo el primero (el segundo se rechazó)"
        );
        let _ = rival;
    }
}
