//! Bloque `Scry`: adivinar (701.22). La reordenación la decide el jugador; el bloque
//! solo propone que la biblioteca se reordena.

use crate::block_api::{Block, BlockCtx};
use crate::events::{Event, PlayerId};

pub struct Scry;

pub struct Params {
    pub player: PlayerId,
    pub count: i32,
}

impl Block for Scry {
    const NAME: &'static str = "Scry";
    const VERSION: u32 = 1;
    type Params = Params;
    const EMITS: &'static [&'static str] = &["LibraryReordered"];

    fn run(p: &Params, ctx: &mut BlockCtx) {
        if p.count > 0 && !ctx.state().library(p.player).is_empty() {
            ctx.propose(Event::LibraryReordered { player: p.player, reason: "scry".into() });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::block_api::testing::{ejecutar, estado};

    #[test]
    fn propone_reordenar() {
        assert_eq!(
            ejecutar::<Scry>(&estado(), &Params { player: 0, count: 2 }),
            vec![Event::LibraryReordered { player: 0, reason: "scry".into() }]
        );
    }

    #[test]
    fn count_cero_no_propone() {
        assert!(ejecutar::<Scry>(&estado(), &Params { player: 0, count: 0 }).is_empty());
    }
}
