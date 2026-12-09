//! Bloque `Destroy`: destruye un permanente, lo manda al cementerio (701.8).

use crate::block_api::{Block, BlockCtx};
use crate::events::{Event, ObjectId};
use crate::state::Zone;

pub struct Destroy;

pub struct Params {
    pub target: ObjectId,
}

impl Block for Destroy {
    const NAME: &'static str = "Destroy";
    const VERSION: u32 = 1;
    type Params = Params;
    const EMITS: &'static [&'static str] = &["ZoneChange"];

    fn run(p: &Params, ctx: &mut BlockCtx) {
        let Some(o) = ctx.state().object(p.target) else {
            return;
        };
        if o.zone != Zone::Battlefield {
            return;
        }
        let owner = o.owner;
        let new_object = ctx.fresh_id();
        ctx.propose(Event::ZoneChange {
            object: p.target,
            new_object,
            owner,
            from: Some(Zone::Battlefield),
            to: Zone::Graveyard,
            tapped: false,
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::block_api::testing::{ejecutar, estado};

    #[test]
    fn destruye_un_permanente() {
        let mut g = estado();
        let c = g.place(0, "Oso", Zone::Battlefield);
        let nuevo = g.next_object_id();
        assert_eq!(
            ejecutar::<Destroy>(&g, &Params { target: c }),
            vec![Event::ZoneChange {
                object: c,
                new_object: nuevo,
                owner: 0,
                from: Some(Zone::Battlefield), to: Zone::Graveyard, tapped: false }]
        );
    }

    #[test]
    fn fuera_del_campo_no_hace_nada() {
        assert!(ejecutar::<Destroy>(&estado(), &Params { target: 1 }).is_empty());
    }
}
