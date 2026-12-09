//! Bloque `Tap`: gira un permanente (701.26).

use crate::block_api::{Block, BlockCtx};
use crate::events::{Event, ObjectId};
use crate::state::Zone;

pub struct Tap;

pub struct Params {
    pub target: ObjectId,
}

impl Block for Tap {
    const NAME: &'static str = "Tap";
    const VERSION: u32 = 1;
    type Params = Params;
    const EMITS: &'static [&'static str] = &["Tapped"];

    fn run(p: &Params, ctx: &mut BlockCtx) {
        let st = ctx.state();
        if st.object(p.target).is_some_and(|o| o.zone == Zone::Battlefield) && !st.is_tapped(p.target) {
            ctx.propose(Event::Tapped { object: p.target });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::block_api::testing::{ejecutar, estado};

    #[test]
    fn gira_un_permanente_enderezado() {
        let mut g = estado();
        let c = g.place(0, "Oso", Zone::Battlefield);
        assert_eq!(ejecutar::<Tap>(&g, &Params { target: c }), vec![Event::Tapped { object: c }]);
    }

    #[test]
    fn girado_o_fuera_del_campo_no_propone() {
        let mut g = estado();
        let c = g.place(0, "Oso", Zone::Battlefield);
        g.set_tapped(c, true);
        assert!(ejecutar::<Tap>(&g, &Params { target: c }).is_empty());
        assert!(ejecutar::<Tap>(&g, &Params { target: 1 }).is_empty());
    }
}
