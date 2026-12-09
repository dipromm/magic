//! Bloque `LookAtTop`: mira las primeras cartas de la biblioteca (701.20); solo las ve él.

use crate::block_api::{Block, BlockCtx};
use crate::events::{Event, PlayerId};

pub struct LookAtTop;

pub struct Params {
    pub player: PlayerId,
    pub count: i32,
}

impl Block for LookAtTop {
    const NAME: &'static str = "LookAtTop";
    const VERSION: u32 = 1;
    type Params = Params;
    const EMITS: &'static [&'static str] = &["Revealed"];

    fn run(p: &Params, ctx: &mut BlockCtx) {
        let cards: Vec<_> = ctx.state().library(p.player).iter().take(p.count.max(0) as usize).copied().collect();
        if !cards.is_empty() {
            ctx.propose(Event::Revealed { player: p.player, cards, to_players: vec![p.player] });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::block_api::testing::{ejecutar, estado};

    #[test]
    fn ve_las_n_primeras() {
        let g = estado();
        let ev = ejecutar::<LookAtTop>(&g, &Params { player: 1, count: 2 });
        assert_eq!(ev, vec![Event::Revealed { player: 1, cards: vec![6, 7], to_players: vec![1] }]);
    }

    #[test]
    fn mas_que_la_biblioteca_ve_las_que_hay() {
        let ev = ejecutar::<LookAtTop>(&estado(), &Params { player: 0, count: 9 });
        assert!(matches!(&ev[0], Event::Revealed { cards, .. } if cards.len() == 5));
    }
}
