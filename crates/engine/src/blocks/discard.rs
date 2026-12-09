//! Bloque `Discard`: descarta cartas de la mano (701.9). Las cartas ya están elegidas.

use crate::block_api::{Block, BlockCtx};
use crate::events::{Event, ObjectId};
use crate::state::Zone;

pub struct Discard;

pub struct Params {
    pub cards: Vec<ObjectId>,
}

impl Block for Discard {
    const NAME: &'static str = "Discard";
    const VERSION: u32 = 1;
    type Params = Params;
    const EMITS: &'static [&'static str] = &["ZoneChange"];

    fn run(p: &Params, ctx: &mut BlockCtx) {
        for &c in &p.cards {
            let Some(o) = ctx.state().object(c) else {
                continue;
            };
            if o.zone != Zone::Hand {
                continue;
            }
            let owner = o.owner;
            let new_object = ctx.fresh_id();
            ctx.propose(Event::ZoneChange {
                object: c,
                new_object,
                owner,
                from: Some(Zone::Hand),
                to: Zone::Graveyard,
                tapped: false,
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::block_api::testing::{ejecutar, estado};

    #[test]
    fn descarta_solo_cartas_en_mano() {
        let mut g = estado();
        let m = g.place(1, "Mano", Zone::Hand);
        let nuevo = g.next_object_id();
        let ev = ejecutar::<Discard>(&g, &Params { cards: vec![m, 1] });
        assert_eq!(
            ev,
            vec![Event::ZoneChange { object: m, new_object: nuevo, owner: 1, from: Some(Zone::Hand), to: Zone::Graveyard, tapped: false }]
        );
    }
}
