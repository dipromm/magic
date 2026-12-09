//! Costes (118, 601.2f-h): girar, sacrificar y maná con X. `Cost::check` es la única autoridad:
//! lo que ofrece `can_cast`, lo que acepta `cast` y lo que se paga salen del mismo plan.
//! `check` no muta nada; `Payment::apply` solo se llama con un plan ya válido.

use crate::events::{Event, ObjectId, PlayerId};
use crate::flow::{Game, Illegal};
use crate::mana::{mostrar_mana, plan_payment, Color, ManaCost, ManaSource, Origin};
use crate::schema::CostPart;
#[cfg(test)]
use crate::schema::Ref;
use crate::state::Zone;

fn error<T>(m: impl Into<String>) -> Result<T, Illegal> {
    Err(Illegal(m.into()))
}

/// Coste de un hechizo o de una habilidad.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Cost {
    pub mana: Option<ManaCost>,
    pub tap_source: bool,
    pub sacrifice_source: bool,
}

/// Pago ya comprobado, listo para aplicar.
#[derive(Clone, Debug)]
pub struct Payment {
    player: PlayerId,
    paid: Vec<Color>,
    pool_idx: Vec<usize>,
    taps: Vec<ObjectId>,
    source: Option<ObjectId>,
    tap_source: bool,
    sacrifice_source: bool,
}

/// Fuentes de maná del jugador: permanentes suyos, enderezados y con habilidad de maná.
pub fn sources(g: &Game, player: PlayerId, excluding: Option<ObjectId>) -> Vec<ManaSource> {
    g.state()
        .zone(Zone::Battlefield, None)
        .iter()
        .filter(|id| Some(**id) != excluding && !g.state().is_tapped(**id))
        .filter(|id| g.state().object(**id).is_some_and(|o| o.owner == player))
        .filter_map(|id| {
            let colors = g.info(*id)?.mana_ability;
            (!colors.is_empty()).then_some(ManaSource {
                id: Some(*id),
                colors,
            })
        })
        .collect()
}

impl Cost {
    /// Coste de maná de una carta al lanzarla.
    pub fn spell(mana_cost: Option<&str>) -> Result<Cost, String> {
        Ok(Cost {
            mana: mana_cost.map(ManaCost::parse).transpose()?,
            ..Cost::default()
        })
    }

    /// Coste de una habilidad activada. Sacrificar solo admite `self`.
    pub fn from_parts(parts: &[CostPart]) -> Result<Cost, String> {
        let mut c = Cost::default();
        for p in parts {
            match p {
                CostPart::Mana { mana } => {
                    let m = ManaCost::parse(mana)?;
                    c.mana = Some(match c.mana.take() {
                        None => m,
                        Some(mut a) => {
                            a.colors.extend(m.colors);
                            a.generic += m.generic;
                            a.x_count += m.x_count;
                            a
                        }
                    });
                }
                CostPart::Tap => c.tap_source = true,
                CostPart::Sacrifice { target } if target.0 == "self" => c.sacrifice_source = true,
                CostPart::Sacrifice { .. } => return Err("solo se sacrifica `self`".into()),
            }
        }
        Ok(c)
    }

    /// ¿Hay X en el coste?
    pub fn has_x(&self) -> bool {
        self.mana.as_ref().is_some_and(|m| m.x_count > 0)
    }

    /// Comprueba el coste sin cambiar nada. `source` es la carta de la habilidad (girar,
    /// sacrificar); no se usa como fuente de maná del mismo coste.
    pub fn check(
        &self,
        g: &Game,
        player: PlayerId,
        source: Option<ObjectId>,
        x: u32,
    ) -> Result<Payment, Illegal> {
        if x > 0 && !self.has_x() {
            return error("el coste no tiene X");
        }
        if self.tap_source || self.sacrifice_source {
            let Some(s) = source.filter(|s| g.state().exists(*s)) else {
                return error("el coste necesita una fuente");
            };
            if self.tap_source && g.state().is_tapped(s) {
                return error("la fuente ya está girada");
            }
        }
        let coste = self.mana.as_ref().map(|m| m.with_x(x)).unwrap_or_default();
        let fuentes = sources(g, player, source);
        let pool = g.state().pool(player);
        let Some(plan) = plan_payment(&coste, pool, &fuentes) else {
            return error("no se puede pagar el coste de maná");
        };
        let mut pago = Payment {
            player,
            paid: Vec::new(),
            pool_idx: Vec::new(),
            taps: Vec::new(),
            source,
            tap_source: self.tap_source,
            sacrifice_source: self.sacrifice_source,
        };
        for (origen, color) in plan {
            pago.paid.push(color);
            match origen {
                Origin::Pool(i) => pago.pool_idx.push(i),
                Origin::Source(i) => pago
                    .taps
                    .push(fuentes[i].id.expect("las fuentes llevan id")),
            }
        }
        Ok(pago)
    }
}

impl Payment {
    /// Aplica el pago: gira la fuente y las tierras, gasta la reserva y sacrifica.
    pub fn apply(&self, g: &mut Game) {
        let st = g.state_mut();
        if self.tap_source {
            let s = self.source.expect("comprobado");
            st.set_tapped(s, true);
            st.emit(Event::Tapped { object: s });
        }
        for t in &self.taps {
            st.set_tapped(*t, true);
            st.emit(Event::Tapped { object: *t });
        }
        st.take_pool(self.player, &self.pool_idx);
        if !self.paid.is_empty() {
            st.emit(Event::ManaSpent {
                player: self.player,
                mana: mostrar_mana(&self.paid),
            });
        }
        if self.sacrifice_source {
            let s = self.source.expect("comprobado");
            st.move_object(s, Zone::Graveyard).expect("existe");
        }
    }

    /// Maná gastado.
    pub fn paid(&self) -> &[Color] {
        &self.paid
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::events::Step;
    use crate::flow::CardDb;
    use std::path::Path;

    fn db() -> CardDb {
        CardDb::from_dir(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../../cards")).unwrap()
    }

    fn partida(montaje: impl FnOnce(&mut Game)) -> Game {
        let mut g = Game::at_step(1, vec![vec![], vec![]], db(), 0, Step::PrecombatMain);
        montaje(&mut g);
        g.begin();
        g
    }

    fn en_campo(g: &Game) -> Vec<u64> {
        g.state().zone(Zone::Battlefield, None).to_vec()
    }

    #[test]
    fn girar_fuente_girada_no_paga() {
        let mut g = partida(|g| {
            g.place(0, "Carrot Cake", Zone::Battlefield);
            g.place(0, "Forest", Zone::Battlefield);
            g.place(0, "Forest", Zone::Battlefield);
        });
        let id = en_campo(&g)[0];
        let coste = Cost::from_parts(&[CostPart::Tap]).unwrap();
        let pago = coste.check(&g, 0, Some(id), 0).unwrap();
        pago.apply(&mut g);
        assert!(g.state().is_tapped(id));
        assert!(matches!(g.state().log().last(), Some(Event::Tapped { object }) if *object == id));
        assert!(coste.check(&g, 0, Some(id), 0).is_err());
    }

    fn tarta_coste() -> Cost {
        Cost::from_parts(&[
            CostPart::Mana { mana: "{2}".into() },
            CostPart::Tap,
            CostPart::Sacrifice {
                target: Ref("self".into()),
            },
        ])
        .unwrap()
    }

    #[test]
    fn sacrificar_carrot_cake() {
        let mut g = partida(|g| {
            g.place(0, "Carrot Cake", Zone::Battlefield);
            g.place(0, "Forest", Zone::Battlefield);
            g.place(0, "Island", Zone::Battlefield);
        });
        let ids = en_campo(&g);
        let pago = tarta_coste().check(&g, 0, Some(ids[0]), 0).unwrap();
        pago.apply(&mut g);
        assert!(g.state().is_tapped(ids[1]) && g.state().is_tapped(ids[2]));
        assert!(!g.state().exists(ids[0]));
        assert_eq!(g.state().zone(Zone::Graveyard, Some(0)).len(), 1);

        let g = partida(|g| {
            g.place(0, "Carrot Cake", Zone::Battlefield);
            g.place(0, "Forest", Zone::Battlefield);
        });
        let antes = g.digest();
        let id = en_campo(&g)[0];
        assert!(tarta_coste().check(&g, 0, Some(id), 0).is_err());
        assert_eq!(g.digest(), antes);
    }

    #[test]
    fn x_mind_spring() {
        let g = partida(|g| {
            for _ in 0..4 {
                g.place(0, "Island", Zone::Battlefield);
            }
        });
        let coste = Cost::spell(Some("{X}{U}{U}")).unwrap();
        assert!(coste.check(&g, 0, None, 2).is_ok());
        assert!(coste.check(&g, 0, None, 3).is_err());
        let pago = coste.check(&g, 0, None, 2).unwrap();
        assert_eq!(pago.paid().len(), 4);
    }
}
