//! Bloque `RevealUntil`: revela cartas del tope hasta una que cumpla (701.20); la
//! revelan a todos. El filtro ya está resuelto a los nombres de carta que lo cumplen.

use crate::block_api::{Block, BlockCtx};
use crate::events::{Event, PlayerId};

pub struct RevealUntil;

pub struct Params {
    pub player: PlayerId,
    pub until: Vec<String>,
}

impl Block for RevealUntil {
    const NAME: &'static str = "RevealUntil";
    const VERSION: u32 = 1;
    type Params = Params;
    const EMITS: &'static [&'static str] = &["Revealed"];

    fn run(p: &Params, ctx: &mut BlockCtx) {
        let st = ctx.state();
        let mut cards = Vec::new();
        for &id in st.library(p.player) {
            cards.push(id);
            if st.object(id).is_some_and(|o| p.until.contains(&o.card)) {
                break;
            }
        }
        if !cards.is_empty() {
            let to_players = (0..st.players()).collect();
            ctx.propose(Event::Revealed { player: p.player, cards, to_players });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::block_api::testing::{ejecutar, estado};

    #[test]
    fn revela_hasta_la_primera_que_cumple() {
        let ev = ejecutar::<RevealUntil>(&estado(), &Params { player: 0, until: vec!["C0-2".into()] });
        assert_eq!(ev, vec![Event::Revealed { player: 0, cards: vec![1, 2, 3], to_players: vec![0, 1] }]);
    }

    #[test]
    fn si_ninguna_cumple_revela_toda_la_biblioteca() {
        let ev = ejecutar::<RevealUntil>(&estado(), &Params { player: 0, until: vec![] });
        assert!(matches!(&ev[0], Event::Revealed { cards, .. } if cards.len() == 5));
    }
}
