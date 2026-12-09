//! Mulligan de Londres (103.5): se roban siete, se pone al fondo una carta por mulligan
//! y se decide. Cada jugador decide por su cuenta, sin esperar a los demás.

use super::{illegal, Action, Decision, Game, Illegal, Mull, Wait};
use crate::events::{ObjectId, PlayerId};
use crate::state::Zone;

const MANO_INICIAL: usize = 7;

impl Game {
    /// 103.3-103.4: barajar y robar siete.
    pub(super) fn open_game(&mut self) {
        let n = self.state.players();
        for p in 0..n {
            self.state.shuffle_library(p);
        }
        for p in 0..n {
            for _ in 0..MANO_INICIAL {
                self.state.draw_card(p);
            }
        }
        self.mull = vec![Mull::Deciding(0); n];
        self.wait = Wait::Mulligan;
    }

    pub(super) fn pending_mulligan(&self) -> Vec<(PlayerId, Decision)> {
        self.mull
            .iter()
            .enumerate()
            .filter_map(|(p, m)| match m {
                Mull::Deciding(_) => Some((p, Decision::Mulligan)),
                Mull::Bottom(n) => Some((
                    p,
                    Decision::PutOnBottom {
                        count: (*n).min(self.state.zone(Zone::Hand, Some(p)).len()),
                    },
                )),
                Mull::Kept => None,
            })
            .collect()
    }

    pub(super) fn mulligan_action(&mut self, p: PlayerId, action: Action) -> Result<(), Illegal> {
        if self.wait != Wait::Mulligan {
            return illegal("no es el momento del mulligan");
        }
        match (self.mull[p], action) {
            (Mull::Deciding(_), Action::Keep) => {
                self.mull[p] = Mull::Kept;
                if self.mull.iter().all(|m| *m == Mull::Kept) {
                    self.active = 0;
                    self.turn = 1;
                    self.wait = Wait::Setup;
                    self.enter(crate::events::Step::Untap, true);
                }
                Ok(())
            }
            (Mull::Deciding(n), Action::Mulligan) => {
                for id in self.state.zone(Zone::Hand, Some(p)).to_vec() {
                    self.state.move_object(id, Zone::Library).expect("existe");
                }
                self.state.shuffle_library(p);
                for _ in 0..MANO_INICIAL {
                    self.state.draw_card(p);
                }
                self.mull[p] = Mull::Bottom(n + 1);
                Ok(())
            }
            (Mull::Bottom(n), Action::PutOnBottom { count, cards }) => {
                let mano = self.state.zone(Zone::Hand, Some(p)).to_vec();
                if count != n.min(mano.len()) {
                    return illegal(format!("hay que poner {n} cartas al fondo"));
                }
                let elegidas: Vec<ObjectId> = match cards {
                    None => mano[mano.len() - count..].to_vec(),
                    Some(c) => {
                        let mut vistas = c.clone();
                        vistas.sort_unstable();
                        vistas.dedup();
                        if c.len() != count || vistas.len() != count {
                            return illegal("cartas repetidas o en cantidad distinta");
                        }
                        if c.iter().any(|id| !mano.contains(id)) {
                            return illegal("una carta no está en la mano");
                        }
                        c
                    }
                };
                for id in elegidas {
                    self.state.move_object(id, Zone::Library).expect("existe");
                }
                self.mull[p] = Mull::Deciding(n);
                Ok(())
            }
            _ => illegal("esa acción no corresponde al estado de tu mulligan"),
        }
    }
}
