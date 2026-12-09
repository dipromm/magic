//! Bloque `AddCounter`: pone contadores en un objeto o jugador (122.1).

use crate::block_api::{Block, BlockCtx};
use crate::events::{DamageTarget, Event};

pub struct AddCounter;

pub struct Params {
    pub target: DamageTarget,
    pub counter: String,
    pub count: i32,
}

impl Block for AddCounter {
    const NAME: &'static str = "AddCounter";
    const VERSION: u32 = 1;
    type Params = Params;
    const EMITS: &'static [&'static str] = &["CounterAdded"];

    fn run(p: &Params, ctx: &mut BlockCtx) {
        if p.count > 0 {
            ctx.propose(Event::CounterAdded {
                target: p.target,
                counter: p.counter.clone(),
                amount: p.count,
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::block_api::testing::{ejecutar, estado};

    #[test]
    fn propone_contadores() {
        let g = estado();
        let p = Params { target: DamageTarget::Object(2), counter: "+1/+1".into(), count: 2 };
        assert_eq!(
            ejecutar::<AddCounter>(&g, &p),
            vec![Event::CounterAdded { target: DamageTarget::Object(2), counter: "+1/+1".into(), amount: 2 }]
        );
    }

    #[test]
    fn cero_no_propone() {
        let p = Params { target: DamageTarget::Player(0), counter: "x".into(), count: 0 };
        assert!(ejecutar::<AddCounter>(&estado(), &p).is_empty());
    }
}
