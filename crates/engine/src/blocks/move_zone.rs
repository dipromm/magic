//! Bloque `MoveZone`: mueve un objeto a otra zona de su propietario (400.3, 400.7).

use crate::block_api::{Block, BlockCtx};
use crate::events::{Event, ObjectId};
use crate::state::Zone;

pub struct MoveZone;

pub struct Params {
    pub target: ObjectId,
    pub to: Zone,
}

impl Block for MoveZone {
    const NAME: &'static str = "MoveZone";
    const VERSION: u32 = 1;
    type Params = Params;
    const EMITS: &'static [&'static str] = &["ZoneChange"];

    fn run(p: &Params, ctx: &mut BlockCtx) {
        let Some(o) = ctx.state().object(p.target) else {
            return;
        };
        let (owner, from) = (o.owner, o.zone);
        let new_object = ctx.fresh_id();
        ctx.propose(Event::ZoneChange { object: p.target, new_object, owner, from: Some(from), to: p.to, tapped: false });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::block_api::testing::{ejecutar, estado};

    #[test]
    fn mueve_de_biblioteca_a_exilio() {
        let g = estado();
        let nuevo = g.next_object_id();
        assert_eq!(
            ejecutar::<MoveZone>(&g, &Params { target: 6, to: Zone::Exile }),
            vec![Event::ZoneChange { object: 6, new_object: nuevo, owner: 1, from: Some(Zone::Library), to: Zone::Exile, tapped: false }]
        );
    }

    #[test]
    fn objeto_inexistente_no_propone() {
        assert!(ejecutar::<MoveZone>(&estado(), &Params { target: 99, to: Zone::Hand }).is_empty());
    }
}
