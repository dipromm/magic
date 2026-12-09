//! Bloque `DealDamage`: hace daño a un jugador o a un objeto (120.3).

use crate::block_api::{Block, BlockCtx};
use crate::events::{DamageTarget, Event, ObjectId};

pub struct DealDamage;

pub struct Params {
    pub source: ObjectId,
    pub target: DamageTarget,
    pub amount: i32,
}

impl Block for DealDamage {
    const NAME: &'static str = "DealDamage";
    const VERSION: u32 = 1;
    type Params = Params;
    const EMITS: &'static [&'static str] = &["DamageDealt", "LifeChanged"];

    fn run(p: &Params, ctx: &mut BlockCtx) {
        if p.amount <= 0 {
            return;
        }
        ctx.propose(Event::DamageDealt { source: p.source, target: p.target, amount: p.amount, combat: false });
        if let DamageTarget::Player(player) = p.target {
            let new_total = ctx.state().life(player) - p.amount;
            ctx.propose(Event::LifeChanged { player, delta: -p.amount, new_total });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::block_api::testing::{ejecutar, estado};

    #[test]
    fn a_un_jugador_baja_la_vida() {
        let p = Params { source: 1, target: DamageTarget::Player(1), amount: 3 };
        assert_eq!(
            ejecutar::<DealDamage>(&estado(), &p),
            vec![
                Event::DamageDealt { source: 1, target: DamageTarget::Player(1), amount: 3, combat: false },
                Event::LifeChanged { player: 1, delta: -3, new_total: 17 },
            ]
        );
    }

    #[test]
    fn a_un_objeto_solo_marca_dano() {
        let p = Params { source: 1, target: DamageTarget::Object(7), amount: 2 };
        assert_eq!(ejecutar::<DealDamage>(&estado(), &p).len(), 1);
    }
}
