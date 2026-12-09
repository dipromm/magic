//! Bloque `DrawCards`: roba cartas, un `CardDrawn` por carta (121.1).

use crate::block_api::{Block, BlockCtx};
use crate::events::{Event, PlayerId};

pub struct DrawCards;

pub struct Params {
    pub player: PlayerId,
    pub count: i32,
}

impl Block for DrawCards {
    const NAME: &'static str = "DrawCards";
    const VERSION: u32 = 1;
    type Params = Params;
    const EMITS: &'static [&'static str] = &["CardDrawn"];

    fn run(p: &Params, ctx: &mut BlockCtx) {
        let lib = ctx.state().library(p.player).len();
        for i in 0..p.count.max(0) as usize {
            // La carta robada recibe un id nuevo (400.7); con la biblioteca vacía no hay carta.
            let card = (i < lib).then(|| ctx.fresh_id());
            ctx.propose(Event::CardDrawn { player: p.player, card });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::block_api::testing::{ejecutar, estado};

    #[test]
    fn roba_n_cartas() {
        let g = estado();
        let n = g.next_object_id();
        let ev = ejecutar::<DrawCards>(&g, &Params { player: 0, count: 2 });
        assert_eq!(
            ev,
            vec![
                Event::CardDrawn { player: 0, card: Some(n) },
                Event::CardDrawn { player: 0, card: Some(n + 1) },
            ]
        );
    }

    #[test]
    fn biblioteca_vacia_roba_sin_carta() {
        let g = estado();
        let ev = ejecutar::<DrawCards>(&g, &Params { player: 0, count: 6 });
        assert_eq!(ev.len(), 6);
        assert_eq!(ev[5], Event::CardDrawn { player: 0, card: None });
    }
}
