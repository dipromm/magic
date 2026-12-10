//! Pasos del turno (500-514), acciones de turno, 103.8a y limpieza.

use super::{illegal, Game, Illegal, Wait};
use crate::events::{Event, PlayerId, Step};
use crate::state::Zone;

impl Game {
    /// Entra en un paso. Los pasos imposibles (sin atacantes ni bloqueadores) se saltan
    /// sin anunciarse. Para donde hace falta una decisión o una prioridad.
    pub(crate) fn enter(&mut self, step: Step, announce: bool) {
        let (mut step, mut announce) = (step, announce);
        loop {
            step = match step {
                Step::DeclareAttackers if !self.any_can_attack() => Step::EndCombat,
                Step::DeclareBlockers if self.defenders_able().is_empty() => Step::CombatDamage,
                s => s,
            };
            self.state.empty_pools(); // 106.4: el maná no pasa de un paso a otro
            self.step = step;
            if announce {
                self.state.emit(Event::StepBegins {
                    step,
                    active_player: self.active,
                });
            }
            announce = true;
            match step {
                Step::Untap => {
                    self.untap_all();
                    step = Step::Upkeep; // 502.4: nadie recibe prioridad
                }
                Step::Draw => {
                    self.state.draw_card(self.active);
                    return self.give_priority();
                }
                Step::DeclareAttackers => {
                    self.wait = Wait::Attackers;
                    return;
                }
                Step::DeclareBlockers => {
                    self.wait = Wait::Blockers(self.defenders_able());
                    return;
                }
                Step::CombatDamage => {
                    return self.start_damage_step();
                }
                Step::EndCombat => {
                    self.clear_combat();
                    return self.give_priority();
                }
                Step::Cleanup => return self.cleanup(),
                _ => return self.give_priority(),
            }
        }
    }

    /// Todos pasaron con la pila vacía: acaba el paso.
    pub(super) fn end_step(&mut self) {
        let siguiente = match self.step {
            Step::Untap => Step::Upkeep,
            // 103.8a: con dos jugadores, quien empieza se salta el robo (614.10).
            Step::Upkeep if self.opening && self.turn == 1 && self.state.players() == 2 => {
                Step::PrecombatMain
            }
            Step::Upkeep => Step::Draw,
            Step::Draw => Step::PrecombatMain,
            Step::PrecombatMain => Step::BeginCombat,
            Step::BeginCombat => Step::DeclareAttackers,
            Step::DeclareAttackers => Step::DeclareBlockers,
            Step::DeclareBlockers => Step::CombatDamage,
            // 510.4: tras el paso de primer golpe viene otro de daño normal.
            Step::CombatDamage if self.dmg_first => {
                self.fs_done = true;
                Step::CombatDamage
            }
            Step::CombatDamage => Step::EndCombat,
            Step::EndCombat => Step::PostcombatMain,
            Step::PostcombatMain => Step::End,
            Step::End => Step::Cleanup,
            // 514.3a: hubo acciones basadas en estado en la limpieza y hay otro paso de limpieza.
            Step::Cleanup => Step::Cleanup,
        };
        self.enter(siguiente, true);
    }

    fn clear_combat(&mut self) {
        self.attackers.clear();
        self.blocks.clear();
        self.blocked.clear();
        self.struck_first.clear();
        self.dmg_first = false;
        self.fs_done = false;
    }

    fn untap_all(&mut self) {
        let ids: Vec<_> = self
            .state
            .zone(Zone::Battlefield, None)
            .iter()
            .copied()
            .filter(|id| {
                self.state.is_tapped(*id)
                    && self
                        .state
                        .object(*id)
                        .is_some_and(|o| o.owner == self.active)
            })
            .collect();
        for id in ids {
            self.state.set_tapped(id, false);
            self.state.emit(Event::Untapped { object: id });
        }
    }

    /// 514.1: descartar hasta el tamaño máximo; 514.2: quitar el daño a todos.
    /// 514.3: nadie recibe prioridad y empieza el turno siguiente.
    fn cleanup(&mut self) {
        let mano = self.state.zone(Zone::Hand, Some(self.active)).to_vec();
        if mano.len() > self.max_hand {
            let n = mano.len() - self.max_hand;
            if n < mano.len() {
                self.wait = Wait::Discard(n);
                return;
            }
            // Solo hay una forma de descartar: todas las cartas.
            for id in mano {
                self.state.move_object(id, Zone::Graveyard).expect("existe");
            }
        }
        self.finish_cleanup();
    }

    fn finish_cleanup(&mut self) {
        for object in self.state.clear_damage() {
            self.state.emit(Event::DamageRemoved { object });
        }
        self.expire_effects();
        self.sba_acted = false;
        if !self.run_sba() {
            return;
        }
        if self.sba_acted {
            // 514.3a: los jugadores reciben prioridad y después hay otro paso de limpieza.
            self.passes = 0;
            self.wait = Wait::Priority(self.active);
            return;
        }
        self.next_turn();
    }

    /// Empieza el turno del siguiente jugador vivo.
    pub(super) fn next_turn(&mut self) {
        self.clear_combat();
        self.active = self.next_alive(self.active);
        self.turn += 1;
        self.enter(Step::Untap, true);
    }

    pub(super) fn discard(
        &mut self,
        player: PlayerId,
        cards: Vec<crate::events::ObjectId>,
    ) -> Result<(), Illegal> {
        let Wait::Discard(n) = self.wait else {
            return illegal("no hay que descartar");
        };
        if player != self.active {
            return illegal("solo descarta el jugador activo");
        }
        let mano = self.state.zone(Zone::Hand, Some(player));
        let mut vistas = cards.clone();
        vistas.sort_unstable();
        vistas.dedup();
        if cards.len() != n || vistas.len() != n {
            return illegal(format!(
                "hay que descartar exactamente {n} cartas distintas"
            ));
        }
        if cards.iter().any(|id| !mano.contains(id)) {
            return illegal("una carta no está en tu mano");
        }
        for id in cards {
            self.state.move_object(id, Zone::Graveyard).expect("existe");
        }
        self.finish_cleanup();
        Ok(())
    }
}
