//! Bloque `If`: efectos según una condición. No emite eventos por sí mismo: la
//! condición se evalúa al resolver y la rama elegida la ejecuta el intérprete (F3-8).

use crate::block_api::{Block, BlockCtx};

pub struct If;

impl Block for If {
    const NAME: &'static str = "If";
    const VERSION: u32 = 1;
    type Params = ();
    const EMITS: &'static [&'static str] = &[];

    fn run(_: &(), _: &mut BlockCtx) {}
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::block_api::testing::{ejecutar, estado};

    #[test]
    fn no_propone_eventos() {
        assert!(ejecutar::<If>(&estado(), &()).is_empty());
    }
}
