//! Prioridad en orden de turno (117.3) y ronda de pases.

use super::{illegal, Game, Illegal, Wait};
use crate::events::{Event, PlayerId};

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
