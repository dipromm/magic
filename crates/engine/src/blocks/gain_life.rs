//! Bloque `GainLife`: un jugador gana vida (119.3).

use crate::block_api::{Block, BlockCtx};
use crate::events::{Event, PlayerId};

pub struct GainLife;

pub struct Params {
    pub player: PlayerId,
    pub amount: i32,
}

impl Block for GainLife {
    const NAME: &'static str = "GainLife";
    const VERSION: u32 = 1;
    type Params = Params;
    const EMITS: &'static [&'static str] = &["LifeChanged"];

    fn run(p: &Params, ctx: &mut BlockCtx) {
        if p.amount > 0 {
            let new_total = ctx.state().life(p.player) + p.amount;
            ctx.propose(Event::LifeChanged { player: p.player, delta: p.amount, new_total });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::block_api::testing::{ejecutar, estado};

    #[test]
    fn gana_vida() {
        assert_eq!(
            ejecutar::<GainLife>(&estado(), &Params { player: 0, amount: 3 }),
            vec![Event::LifeChanged { player: 0, delta: 3, new_total: 23 }]
        );
    }
}
