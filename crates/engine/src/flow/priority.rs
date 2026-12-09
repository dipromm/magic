//! Prioridad en orden de turno (117.3) y ronda de pases.

use super::{illegal, Game, Illegal, Wait};
use crate::events::{Event, ObjectId, PlayerId, Step};
use crate::state::Zone;

impl Game {
    /// Antes de dar prioridad se aplican las acciones basadas en estado (117.5).
    pub(super) fn give_priority(&mut self) {
        self.passes = 0;
        // 117.5: acciones basadas en estado y después disparos, hasta que no quede nada.
        loop {
            if !self.run_sba() {
                return;
            }
            if !self.put_triggers() {
                break;
            }
        }
        self.wait = Wait::Priority(self.active);
    }

    /// 305.1 y 305.2: una tierra por turno, en tu fase principal con la pila vacía.
    pub(super) fn play_land(&mut self, player: PlayerId, card: ObjectId) -> Result<(), Illegal> {
        if self.wait != Wait::Priority(player) {
            return illegal("no tienes prioridad");
        }
        let Some(obj) = self.state.object(card) else {
            return illegal("la carta no existe");
        };
        if obj.owner != player || obj.zone != Zone::Hand {
            return illegal("la carta no está en tu mano");
        }
        if !self.info(card).is_some_and(|i| i.is_land()) {
            return illegal("no es una tierra");
        }
        let principal = matches!(self.step, Step::PrecombatMain | Step::PostcombatMain);
        if player != self.active || !principal || !self.stack.is_empty() {
            return illegal("solo en tu fase principal con la pila vacía");
        }
        if self.land_played == Some(self.turn) {
            return illegal("ya jugaste una tierra este turno");
        }
        self.land_played = Some(self.turn);
        self.move_with_replacements(card, Zone::Battlefield);
        // 603.3: los disparos de la entrada esperan a que haya prioridad.
        self.give_priority();
        Ok(())
    }

    pub(super) fn pass_priority(&mut self, player: PlayerId) -> Result<(), Illegal> {
        if self.wait != Wait::Priority(player) {
            return illegal("no tienes prioridad");
        }
        self.state.emit(Event::PriorityPassed { player });
        self.passes += 1;
        if self.passes < self.alive() {
            self.wait = Wait::Priority(self.next_alive(player));
        } else if self.stack.is_empty() {
            self.end_step();
        } else {
            // 117.4: todos pasan en sucesión; se resuelve solo el tope (117.3b).
            self.resolve_top();
            if self.resolving.is_none() {
                self.give_priority();
            }
        }
        Ok(())
    }
}
