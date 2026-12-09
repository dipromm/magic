//! Efectos de reemplazo y prevención (614, 615).
//!
//! `Game::propose` recibe un evento que *iba* a ocurrir, lo transforma con los reemplazos que
//! encajan (`modify`, `instead`, `prevent`) y devuelve el evento final, o `None` si se previno.
//! Tras cada reemplazo el evento se vuelve a comprobar contra los demás, y un mismo reemplazo
//! se aplica una sola vez por evento (614.5). Los aplicados quedan en `replacements_applied`.
//! Por ahora solo hay reemplazos sobre la propia fuente (`self`); la elección del afectado
//! cuando hay varios (616.1) llega con las decisiones; mientras, se toma el primero que encaje,
//! por orden de habilidad dentro de la fuente.

use crate::compile::{ReplKind, ReplProg};
use crate::events::{DamageTarget, Event, ObjectId};
use crate::flow::Game;
use crate::refs::Ctx;
use crate::schema::Event as TEvent;
use crate::state::Zone;

/// Evento tras los reemplazos, con lo que acompaña a la entrada (contadores).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Proposed {
    pub event: Event,
    /// Contadores con los que entra el objeto: `(nombre, cantidad)`.
    pub counters: Vec<(String, i32)>,
}

/// Un reemplazo que se aplicó: su fuente, la habilidad de la carta y qué hizo.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Applied {
    pub source: ObjectId,
    pub ability: usize,
    pub kind: &'static str,
}

fn kind_name(k: &ReplKind) -> &'static str {
    match k {
        ReplKind::EnterTapped => "EnterTapped",
        ReplKind::EnterWithCounters { .. } => "EnterWithCounters",
        ReplKind::InsteadMoveTo(_) => "Instead",
        ReplKind::Prevent => "Prevent",
        ReplKind::Unsupported => "Unsupported",
    }
}

impl Game {
    /// Reemplazos aplicados desde el principio de la partida, en orden.
    pub fn replacements_applied(&self) -> &[Applied] {
        &self.replacements_applied
    }

    /// Objeto afectado por un evento: el que cambia de zona o el que hace el daño.
    fn affected_by(ev: &Event) -> Option<ObjectId> {
        match ev {
            Event::ZoneChange { object, .. } => Some(*object),
            Event::DamageDealt { source, .. } => Some(*source),
            _ => None,
        }
    }

    /// ¿Encaja este reemplazo con el evento tal y como está ahora?
    fn replacement_fits(&self, ev: &Event, src: ObjectId, r: &ReplProg) -> bool {
        match ev {
            Event::ZoneChange { from, to, .. } => {
                let entra = *to == Zone::Battlefield;
                let sale = *from == Some(Zone::Battlefield);
                let (ok_evento, ok_kind) = (
                    match r.event {
                        TEvent::Enters => entra,
                        TEvent::Dies => sale && *to == Zone::Graveyard,
                        TEvent::Leaves => sale,
                        _ => false,
                    },
                    match r.kind {
                        ReplKind::EnterTapped | ReplKind::EnterWithCounters { .. } => entra,
                        ReplKind::InsteadMoveTo(_) | ReplKind::Prevent => true,
                        ReplKind::Unsupported => false,
                    },
                );
                ok_evento && ok_kind
            }
            Event::DamageDealt { .. } => {
                // La estática de una fuente solo actúa mientras está en el campo.
                r.event == TEvent::DealsDamage
                    && r.kind == ReplKind::Prevent
                    && self
                        .state
                        .object(src)
                        .is_some_and(|o| o.zone == Zone::Battlefield)
            }
            _ => false,
        }
    }

    /// Transforma un evento propuesto. `None`: el evento se previno y no ocurre.
    pub fn propose(&mut self, ev: Event) -> Option<Proposed> {
        let mut p = Proposed {
            event: ev,
            counters: Vec::new(),
        };
        let Some(src) = Self::affected_by(&p.event) else {
            return Some(p);
        };
        let Some(prog) = self.prog(src) else {
            return Some(p);
        };
        let owner = self.controller_of(src);
        // 614.5: cada reemplazo se aplica una vez por evento.
        let mut usados: Vec<usize> = Vec::new();
        while let Some(r) = prog
            .replacements
            .iter()
            .find(|r| !usados.contains(&r.index) && self.replacement_fits(&p.event, src, r))
        {
            usados.push(r.index);
            self.replacements_applied.push(Applied {
                source: src,
                ability: r.index,
                kind: kind_name(&r.kind),
            });
            match (&r.kind, &mut p.event) {
                (ReplKind::Prevent, _) => return None,
                (ReplKind::EnterTapped, Event::ZoneChange { tapped, .. }) => *tapped = true,
                (ReplKind::EnterWithCounters { counter, amount }, _) => {
                    let c = Ctx {
                        controller: owner,
                        source: src,
                        targets: &[],
                        results: &[],
                        event_object: None,
                        each: None,
                        done: false,
                    };
                    let n = self.amount(amount, &c).unwrap_or(0) as i32;
                    if n > 0 {
                        p.counters.push((counter.clone(), n));
                    }
                }
                (ReplKind::InsteadMoveTo(z), Event::ZoneChange { to, .. }) => {
                    *to = crate::flow::zona(*z);
                }
                _ => {}
            }
        }
        Some(p)
    }

    /// Mueve un objeto pasando antes por los reemplazos. Devuelve el objeto nuevo (400.7),
    /// o `None` si no existe o el movimiento se previno.
    pub(crate) fn move_with_replacements(
        &mut self,
        object: ObjectId,
        to: Zone,
    ) -> Option<ObjectId> {
        let o = self.state.object(object)?;
        let ev = Event::ZoneChange {
            object,
            new_object: object,
            owner: o.owner,
            from: Some(o.zone),
            to,
            tapped: false,
        };
        let p = self.propose(ev)?;
        let Event::ZoneChange { to, tapped, .. } = p.event else {
            return None;
        };
        let nuevo = self.state.move_object_tapped(object, to, tapped).ok()?;
        if to == Zone::Battlefield {
            self.entered.insert(nuevo, self.turn);
        }
        for (counter, amount) in p.counters {
            self.state.add_counter(nuevo, &counter, amount);
            self.state.emit(Event::CounterAdded {
                target: DamageTarget::Object(nuevo),
                counter,
                amount,
            });
        }
        Some(nuevo)
    }

    /// Hace daño pasando antes por los reemplazos y prevenciones (615).
    pub(crate) fn deal_damage_with_replacements(
        &mut self,
        source: ObjectId,
        target: DamageTarget,
        amount: i32,
        combat: bool,
    ) {
        let ev = Event::DamageDealt {
            source,
            target,
            amount,
            combat,
        };
        let Some(p) = self.propose(ev) else {
            return;
        };
        let Event::DamageDealt { target, amount, .. } = p.event else {
            return;
        };
        self.state.emit(p.event);
        match target {
            DamageTarget::Object(id) => self.state.add_damage(id, amount),
            DamageTarget::Player(pl) => self.state.change_life(pl, -amount),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::compile::CardLib;
    use crate::events::Step;
    use crate::flow::CardDb;
    use std::sync::Arc;

    const OSO: &str = include_str!("../../../scenarios/fixtures/cards/test_counter_bear.json");
    const PACIFISTA: &str = include_str!("../../../scenarios/fixtures/cards/test_pacifist.json");
    const ARENAS: &str = include_str!("../../../cards/blossoming_sands.json");
    const FENIX: &str = r#"{"name":"Test Phoenix","faces":[{"name":"Test Phoenix","types":["Creature"],
        "power":2,"toughness":2,"abilities":[{"kind":"static","replace":{"event":"Dies",
        "instead":[{"do":"MoveZone","target":"self","to":"Exile"}]}}]}]}"#;

    fn juego() -> Game {
        let mut lib = CardLib::new();
        for t in [OSO, PACIFISTA, ARENAS, FENIX] {
            lib.add_text(t).unwrap();
        }
        let mut g = Game::at_step(
            1,
            vec![vec![]; 2],
            CardDb::from(Arc::new(lib)),
            0,
            Step::PrecombatMain,
        );
        g.begin();
        g
    }

    fn zc(object: ObjectId, from: Zone, to: Zone) -> Event {
        Event::ZoneChange {
            object,
            new_object: object,
            owner: 0,
            from: Some(from),
            to,
            tapped: false,
        }
    }

    #[test]
    fn modify_enter_tapped() {
        let mut g = juego();
        let t = g.state.place(0, "Blossoming Sands", Zone::Hand);
        let p = g.propose(zc(t, Zone::Hand, Zone::Battlefield)).unwrap();
        assert!(matches!(p.event, Event::ZoneChange { tapped: true, .. }));
        assert_eq!(g.replacements_applied().len(), 1);
        assert_eq!(g.replacements_applied()[0].kind, "EnterTapped");
        assert_eq!(g.replacements_applied()[0].source, t);
    }

    #[test]
    fn modify_enter_with_counters() {
        let mut g = juego();
        let o = g.state.place(0, "Test Counter Bear", Zone::Hand);
        let p = g.propose(zc(o, Zone::Hand, Zone::Battlefield)).unwrap();
        assert_eq!(p.counters, vec![("+1/+1".to_string(), 2)]);
        assert_eq!(g.replacements_applied()[0].kind, "EnterWithCounters");
        // No entra al campo: no se aplica.
        let o2 = g.state.place(0, "Test Counter Bear", Zone::Hand);
        let p = g.propose(zc(o2, Zone::Hand, Zone::Graveyard)).unwrap();
        assert!(p.counters.is_empty());
        assert_eq!(g.replacements_applied().len(), 1);
    }

    #[test]
    fn instead_dies_to_exile() {
        let mut g = juego();
        let f = g.state.place(0, "Test Phoenix", Zone::Battlefield);
        let p = g
            .propose(zc(f, Zone::Battlefield, Zone::Graveyard))
            .unwrap();
        assert!(matches!(
            p.event,
            Event::ZoneChange {
                to: Zone::Exile,
                ..
            }
        ));
        assert_eq!(g.replacements_applied()[0].kind, "Instead");
        // Con el movimiento completo, la carta acaba en el exilio y no en el cementerio.
        let nuevo = g.move_with_replacements(f, Zone::Graveyard).unwrap();
        assert_eq!(g.state.object(nuevo).unwrap().zone, Zone::Exile);
    }

    #[test]
    fn prevent_damage() {
        let mut g = juego();
        let c = g.state.place(0, "Test Pacifist", Zone::Battlefield);
        let antes = g.state.log().len();
        g.deal_damage_with_replacements(c, DamageTarget::Player(1), 3, true);
        assert_eq!(g.state.life(1), 20);
        assert_eq!(g.state.log().len(), antes, "no se emite DamageDealt");
        assert_eq!(g.replacements_applied()[0].kind, "Prevent");
        // Una criatura sin prevención hace su daño.
        let otra = g.state.place(0, "test_creature 2/2", Zone::Battlefield);
        g.deal_damage_with_replacements(otra, DamageTarget::Player(1), 2, true);
        assert_eq!(g.state.life(1), 18);
    }

    #[test]
    fn applies_once_per_event() {
        let mut g = juego();
        let o = g.state.place(0, "Test Counter Bear", Zone::Hand);
        let p = g.propose(zc(o, Zone::Hand, Zone::Battlefield)).unwrap();
        // El evento sigue siendo una entrada, pero el reemplazo no se repite (614.5).
        assert_eq!(p.counters.len(), 1);
        assert_eq!(g.replacements_applied().len(), 1);
        let n = g.move_with_replacements(o, Zone::Battlefield).unwrap();
        assert_eq!(g.state.counter_count(n, "+1/+1"), 2);
        assert_eq!(g.power(n), Some(3));
    }
}
