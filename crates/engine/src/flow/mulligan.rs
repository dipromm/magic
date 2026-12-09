//! Mulligan de Londres (103.5): se roban siete, se decide en orden de turno y, al quedarse,
//! se ponen al fondo tantas cartas como mulligans se hayan hecho.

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

    /// 103.5: se decide en orden de turno; solo el primero que no se ha quedado.
    fn turno_de_mulligan(&self) -> Option<PlayerId> {
        self.mull.iter().position(|m| *m != Mull::Kept)
    }

    pub(super) fn pending_mulligan(&self) -> Vec<(PlayerId, Decision)> {
        let Some(p) = self.turno_de_mulligan() else {
            return vec![];
        };
        match self.mull[p] {
            Mull::Deciding(_) => vec![(p, Decision::Mulligan)],
            Mull::Bottom(n) => vec![(
                p,
                Decision::PutOnBottom {
                    count: n.min(self.state.zone(Zone::Hand, Some(p)).len()),
                },
            )],
            Mull::Kept => vec![],
        }
    }

    fn terminar_si_todos(&mut self) {
        if self.mull.iter().all(|m| *m == Mull::Kept) {
            self.active = 0;
            self.turn = 1;
            self.wait = Wait::Setup;
            self.enter(crate::events::Step::Untap, true);
        }
    }

    pub(super) fn mulligan_action(&mut self, p: PlayerId, action: Action) -> Result<(), Illegal> {
        if self.wait != Wait::Mulligan {
            return illegal("no es el momento del mulligan");
        }
        if self.turno_de_mulligan() != Some(p) {
            return illegal("no es tu turno de decidir el mulligan");
        }
        match (self.mull[p], action) {
            (Mull::Deciding(n), Action::Keep) => {
                // 103.5: al quedarse con la mano, se ponen N cartas al fondo.
                self.mull[p] = if n == 0 { Mull::Kept } else { Mull::Bottom(n) };
                self.terminar_si_todos();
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
                self.mull[p] = Mull::Deciding(n + 1);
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
                self.mull[p] = Mull::Kept;
                self.terminar_si_todos();
                Ok(())
            }
            _ => illegal("esa acción no corresponde al estado de tu mulligan"),
        }
    }
}
