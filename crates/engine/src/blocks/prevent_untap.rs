//! Bloque `PreventUntap`: efecto continuo.

use crate::block_api::{start_continuous, Block, BlockCtx, Continuous, Layer};

pub struct PreventUntap;

impl Block for PreventUntap {
    const NAME: &'static str = "PreventUntap";
    const VERSION: u32 = 1;
    type Params = Continuous;
    const EMITS: &'static [&'static str] = &["ContinuousEffectStarted"];
    const CONTINUOUS: bool = true;
    const LAYER: Option<Layer> = None;

    fn run(p: &Continuous, ctx: &mut BlockCtx) {
        start_continuous(ctx, p);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::block_api::testing::{ejecutar, estado};
    use crate::events::Event;

    #[test]
    fn propone_efecto_continuo() {
        let g = estado();
        let p = Continuous { effect: 99, affected: vec![2], duration: Some("EndOfTurn".into()) };
        let ev = ejecutar::<PreventUntap>(&g, &p);
        assert_eq!(
            ev,
            vec![Event::ContinuousEffectStarted {
                effect: 99,
                source: Some(1),
                affected: vec![2],
                duration: Some("EndOfTurn".into())
            }]
        );
    }

    #[test]
    fn capa_declarada() {
        assert_eq!(<PreventUntap as Block>::LAYER, None);
    }
}
