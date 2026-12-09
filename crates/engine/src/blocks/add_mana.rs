//! Bloque `AddMana`: añade maná a la reserva (106.4). El color ya está elegido.

use crate::block_api::{Block, BlockCtx};
use crate::events::{Event, PlayerId};

pub struct AddMana;

pub struct Params {
    pub player: PlayerId,
    /// Maná como `{G}`.
    pub mana: String,
}

impl Block for AddMana {
    const NAME: &'static str = "AddMana";
    const VERSION: u32 = 1;
    type Params = Params;
    const EMITS: &'static [&'static str] = &["ManaAdded"];

    fn run(p: &Params, ctx: &mut BlockCtx) {
        let source = ctx.source();
        ctx.propose(Event::ManaAdded { player: p.player, mana: p.mana.clone(), source });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::block_api::testing::{ejecutar, estado};

    #[test]
    fn propone_mana() {
        let p = Params { player: 1, mana: "{G}".into() };
        assert_eq!(
            ejecutar::<AddMana>(&estado(), &p),
            vec![Event::ManaAdded { player: 1, mana: "{G}".into(), source: Some(1) }]
        );
    }
}
