//! Acciones basadas en estado (704) y abandono de la partida (800.4a).

use super::{Game, Wait};
use crate::events::{Event, PlayerId};
use crate::state::Zone;

impl Game {
    /// Aplica las acciones basadas en estado hasta que no quede ninguna.
    /// Devuelve `false` si la partida terminó o si el turno se abortó (el activo se fue).
    pub(super) fn run_sba(&mut self) -> bool {
        if self.wait == Wait::Over {
            return false;
        }
        loop {
            let mut perdedores: Vec<(PlayerId, &str)> = Vec::new();
            for p in 0..self.state.players() {
                if self.state.has_lost(p) {
                    continue;
                }
                let vacia = self.state.take_drew_empty(p);
                if self.state.life(p) <= 0 {
                    perdedores.push((p, "zero_life")); // 704.5a
                } else if vacia {
                    perdedores.push((p, "empty_library")); // 704.5b
                }
            }
            let hay_perdedores = !perdedores.is_empty();
            for (player, reason) in perdedores {
                self.state.emit(Event::PlayerLost {
                    player,
                    reason: reason.to_string(),
                });
                self.state.remove_player(player); // 800.4a
            }
            if hay_perdedores {
                self.attackers
                    .retain(|(a, d)| self.state.exists(*a) && !self.state.has_lost(*d));
            }
            // 704.5f y 704.5g: toughness 0 o daño letal.
            let mueren: Vec<_> = self
                .state
                .zone(Zone::Battlefield, None)
                .iter()
                .copied()
                .filter(|id| {
                    self.info(*id).is_some_and(|i| i.is_creature())
                        && self
                            .info(*id)
                            .and_then(|i| i.toughness)
                            .is_some_and(|t| t <= 0 || self.state.damage(*id) >= t)
                })
                .collect();
            for id in &mueren {
                self.state
                    .move_object(*id, Zone::Graveyard)
                    .expect("existe");
            }
            if !hay_perdedores && mueren.is_empty() {
                break;
            }
            self.sba_acted = true;
        }
        let vivos: Vec<PlayerId> = (0..self.state.players())
            .filter(|p| !self.state.has_lost(*p))
            .collect();
        if vivos.len() <= 1 {
            self.state.emit(Event::GameOver {
                winner: vivos.first().copied(),
            });
            self.wait = Wait::Over;
            return false;
        }
        if self.state.has_lost(self.active) {
            // Se fue el jugador activo: su turno acaba y sigue el siguiente.
            self.next_turn();
            return false;
        }
        true
    }
}
