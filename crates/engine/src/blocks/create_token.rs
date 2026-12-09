//! Bloque `CreateToken`: crea fichas (111.1). Una ficha es una carta: su definición
//! está en `registry/tokens.yaml` y el motor la instancia al aplicar el evento.

use crate::block_api::{Block, BlockCtx};
use crate::events::{Event, PlayerId};

pub struct CreateToken;

pub struct Params {
    pub player: PlayerId,
    pub count: i32,
    /// Nombre de la ficha en el registro.
    pub token: String,
}

impl Block for CreateToken {
    const NAME: &'static str = "CreateToken";
    const VERSION: u32 = 1;
    type Params = Params;
    const EMITS: &'static [&'static str] = &["TokenCreated"];

    fn run(p: &Params, ctx: &mut BlockCtx) {
        for _ in 0..p.count.max(0) {
            let object = ctx.fresh_id();
            ctx.propose(Event::TokenCreated { object, controller: p.player, copy_of: None });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::block_api::testing::{ejecutar, estado};

    #[test]
    fn crea_tantas_como_count_con_ids_distintos() {
        let g = estado();
        let p = Params { player: 0, count: 2, token: "Rabbit".into() };
        let n = g.next_object_id();
        assert_eq!(
            ejecutar::<CreateToken>(&g, &p),
            vec![
                Event::TokenCreated { object: n, controller: 0, copy_of: None },
                Event::TokenCreated { object: n + 1, controller: 0, copy_of: None },
            ]
        );
    }
}
