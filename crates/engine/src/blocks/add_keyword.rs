//! Bloque `AddKeyword`: efecto continuo.

use crate::block_api::{start_continuous, Block, BlockCtx, Continuous, Layer};

pub struct AddKeyword;

impl Block for AddKeyword {
    const NAME: &'static str = "AddKeyword";
    const VERSION: u32 = 1;
    type Params = Continuous;
    const EMITS: &'static [&'static str] = &["ContinuousEffectStarted"];
    const CONTINUOUS: bool = true;
    const LAYER: Option<Layer> = Some(Layer::L6);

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
        let ev = ejecutar::<AddKeyword>(&g, &p);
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
        assert_eq!(<AddKeyword as Block>::LAYER, Some(Layer::L6));
    }
}
