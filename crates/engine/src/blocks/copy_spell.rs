//! Bloque `CopySpell`: copia un hechizo en la pila (707.10). La copia nace en la pila.

use crate::block_api::{Block, BlockCtx};
use crate::events::{Event, ObjectId};
use crate::state::Zone;

pub struct CopySpell;

pub struct Params {
    pub spell: ObjectId,
}

impl Block for CopySpell {
    const NAME: &'static str = "CopySpell";
    const VERSION: u32 = 1;
    type Params = Params;
    const EMITS: &'static [&'static str] = &["ZoneChange"];

    fn run(p: &Params, ctx: &mut BlockCtx) {
        let Some(owner) = ctx.state().object(p.spell).map(|o| o.owner) else {
            return;
        };
        let copia = ctx.fresh_id();
        ctx.propose(Event::ZoneChange {
            object: copia,
            new_object: copia,
            owner,
            from: None,
            to: Zone::Stack,
            tapped: false,
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::block_api::testing::{ejecutar, estado};

    #[test]
    fn la_copia_nace_en_la_pila() {
        let g = estado();
        let ev = ejecutar::<CopySpell>(&g, &Params { spell: 7 });
        let id = g.next_object_id();
        assert_eq!(
            ev,
            vec![Event::ZoneChange { object: id, new_object: id, owner: 1, from: None, to: Zone::Stack, tapped: false }]
        );
    }

    #[test]
    fn hechizo_inexistente_no_propone() {
        assert!(ejecutar::<CopySpell>(&estado(), &Params { spell: 999 }).is_empty());
    }
}
