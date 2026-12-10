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
        // (`LifeChanged` se emite al aplicar el daño, vía `change_life`.) La vida baja al aplicar `DamageDealt` (tras reemplazos y prevenciones):
        // no se propone `LifeChanged` aparte, o el daño contaría dos veces.
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::block_api::testing::{ejecutar, estado};

    #[test]
    fn a_un_jugador_propone_solo_dano() {
        let p = Params { source: 1, target: DamageTarget::Player(1), amount: 3 };
        assert_eq!(
            ejecutar::<DealDamage>(&estado(), &p),
            vec![Event::DamageDealt { source: 1, target: DamageTarget::Player(1), amount: 3, combat: false }]
        );
    }

    #[test]
    fn a_un_objeto_solo_marca_dano() {
        let p = Params { source: 1, target: DamageTarget::Object(7), amount: 2 };
        assert_eq!(ejecutar::<DealDamage>(&estado(), &p).len(), 1);
    }
}
