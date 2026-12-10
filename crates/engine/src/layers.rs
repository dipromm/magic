//! Características de un objeto por capas (613). Una sola vista: `Game::characteristics`.
//!
//! Dentro de una capa los efectos se aplican por marca de tiempo (613.7). La marca de un
//! efecto es el siguiente id libre cuando nace; la de una estática, el id de su fuente (que
//! crece con cada entrada al campo). Hoy solo hay efectos de la capa 7c (modifican fuerza y
//! resistencia) y las palabras clave de la carta; las demás capas no tienen bloques que las usen.

use crate::block_api::Layer;
use crate::events::ObjectId;
use crate::flow::Game;
use crate::refs::Ctx;
use crate::schema::{CardType, Keyword};
use crate::state::Zone;
use crate::triggers::ContKind;

/// Características actuales de un objeto, ya con todas las capas aplicadas.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Characteristics {
    pub types: Vec<CardType>,
    pub power: Option<i32>,
    pub toughness: Option<i32>,
    pub keywords: Vec<Keyword>,
}

/// Un cambio pendiente de aplicar, con su capa y su marca de tiempo.
#[derive(Clone, Copy, Debug)]
struct Change {
    layer: Layer,
    timestamp: u64,
    power: i32,
    toughness: i32,
}

impl Game {
    /// Características del objeto; con índice de fuentes y, en depuración, comprobadas
    /// contra el recálculo sin índice.
    pub fn characteristics(&self, id: ObjectId) -> Option<Characteristics> {
        let c = self.characteristics_from(id, self.state.static_sources().iter().copied())?;
        debug_assert_eq!(
            Some(&c),
            self.characteristics_scan(id).as_ref(),
            "el índice de estáticas no coincide con el recálculo completo"
        );
        Some(c)
    }

    /// Lo mismo sin índice: recorre todo el campo de batalla. Comparten el criterio
    /// (objetos con estáticas compiladas), así que la comprobación vigila el
    /// mantenimiento del índice en los cambios de zona, no ese criterio.
    pub fn characteristics_scan(&self, id: ObjectId) -> Option<Characteristics> {
        let fuentes = self
            .state
            .zone(Zone::Battlefield, None)
            .iter()
            .copied()
            .filter(|s| self.prog(*s).is_some_and(|p| !p.statics.is_empty()));
        self.characteristics_from(id, fuentes)
    }

    fn characteristics_from(
        &self,
        id: ObjectId,
        fuentes: impl Iterator<Item = ObjectId>,
    ) -> Option<Characteristics> {
        let info = self.info(id)?;
        let prog = self.prog(id)?;
        let mut cambios: Vec<Change> = Vec::new();
        let mut keywords = prog.keywords.clone();
        let mut ganar = |k: Keyword| {
            if !keywords.contains(&k) {
                keywords.push(k);
            }
        };
        for e in &self.effects {
            if let ContKind::Keyword(k) = e.kind {
                if e.affected.contains(&id) {
                    ganar(k);
                }
            }
            if let ContKind::PT(p, t) = e.kind {
                if e.affected.contains(&id) {
                    cambios.push(Change {
                        layer: Layer::L7c,
                        timestamp: e.timestamp,
                        power: p,
                        toughness: t,
                    });
                }
            }
        }
        if self.state.object(id)?.zone == Zone::Battlefield {
            let n = self.state.counter_count(id, "+1/+1");
            if n != 0 {
                cambios.push(Change {
                    layer: Layer::L7c,
                    timestamp: 0,
                    power: n,
                    toughness: n,
                });
            }
            // Equipos y Auras unidos a este objeto (capa 6).
            for (att, _) in self.attachments.iter().filter(|(_, to)| **to == id) {
                if self
                    .state
                    .object(*att)
                    .is_some_and(|o| o.zone == Zone::Battlefield)
                {
                    for k in self
                        .prog(*att)
                        .iter()
                        .flat_map(|p| p.attached_keywords.clone())
                    {
                        ganar(k);
                    }
                }
            }
            for src in fuentes {
                let Some(p) = self.prog(src) else { continue };
                let owner = self.controller_of(src);
                for s in &p.statics {
                    let c = Ctx {
                        controller: owner,
                        source: src,
                        targets: &[],
                        results: &[],
                        event_object: None,
                        each: None,
                        done: false,
                    };
                    // `while`: se comprueba cada vez que se pregunta.
                    let alcanza = if s.attached {
                        self.attachments.get(&src) == Some(&id)
                    } else {
                        self.matches_filter(id, &s.affected, owner, src)
                    };
                    if s.cond.as_ref().is_none_or(|k| self.cond(k, &c)) && alcanza {
                        cambios.push(Change {
                            layer: Layer::L7c,
                            timestamp: src,
                            power: self.amount(&s.power, &c).unwrap_or(0) as i32,
                            toughness: self.amount(&s.toughness, &c).unwrap_or(0) as i32,
                        });
                    }
                }
            }
        }
        // Por capa y, dentro de ella, por marca de tiempo (613.7).
        cambios.sort_by_key(|c| (layer_order(c.layer), c.timestamp));
        let (mut power, mut toughness) = (info.power, info.toughness);
        for c in cambios {
            power = power.map(|p| p + c.power);
            toughness = toughness.map(|t| t + c.toughness);
        }
        Some(Characteristics {
            types: info.types,
            power,
            toughness,
            keywords,
        })
    }
}

fn layer_order(l: Layer) -> u8 {
    match l {
        Layer::L6 => 6,
        Layer::L7b => 8,
        Layer::L7c => 9,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::events::Step;
    use crate::flow::{CardDb, Game};
    use crate::triggers::ContEffect;
    use std::path::Path;

    fn db() -> CardDb {
        CardDb::from_dir(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../../cards")).unwrap()
    }

    fn juego() -> Game {
        Game::at_step(1, vec![vec![]; 2], db(), 0, Step::PrecombatMain)
    }

    fn pt(g: &Game, id: ObjectId) -> (Option<i32>, Option<i32>) {
        let c = g.characteristics(id).unwrap();
        (c.power, c.toughness)
    }

    #[test]
    fn static_and_eot_by_timestamp() {
        let mut g = juego();
        g.place(0, "Fecund Greenshell", Zone::Battlefield);
        let tierras: Vec<_> = (0..10)
            .map(|_| g.place(0, "Forest", Zone::Battlefield))
            .collect();
        let cria = g.place(0, "test_creature 1/1", Zone::Battlefield);
        g.begin();
        assert_eq!(pt(&g, cria), (Some(3), Some(3)), "solo la estática +2/+2");
        let turno = g.turn;
        g.effects.push(ContEffect {
            id: 1,
            affected: vec![cria],
            kind: ContKind::PT(3, 3),
            expires_turn: Some(turno),
            timestamp: g.state.next_object_id(),
        });
        assert_eq!(pt(&g, cria), (Some(6), Some(6)));
        g.state_mut()
            .move_object(tierras[0], Zone::Graveyard)
            .unwrap();
        assert_eq!(pt(&g, cria), (Some(4), Some(4)), "sin la décima tierra");
        let t = g.place_for_test(0, "Forest");
        assert_eq!(pt(&g, cria), (Some(6), Some(6)));
        g.expire_effects();
        assert_eq!(pt(&g, cria), (Some(3), Some(3)), "tras la limpieza");
        g.state_mut().move_object(t, Zone::Graveyard).unwrap();
        assert_eq!(pt(&g, cria), (Some(1), Some(1)));
    }

    #[test]
    fn index_matches_full_scan() {
        let mut g = juego();
        let a = g.place(0, "Fecund Greenshell", Zone::Battlefield);
        let cria = g.place(0, "test_creature 2/2", Zone::Battlefield);
        for _ in 0..10 {
            g.place(0, "Forest", Zone::Battlefield);
        }
        g.begin();
        let igual = |g: &Game| {
            for id in g.state().zone(Zone::Battlefield, None).to_vec() {
                assert_eq!(g.characteristics(id), g.characteristics_scan(id));
            }
            let indice: Vec<_> = g.state().static_sources().iter().copied().collect();
            let barrido: Vec<_> = g
                .state()
                .zone(Zone::Battlefield, None)
                .iter()
                .copied()
                .filter(|s| g.prog(*s).is_some_and(|p| !p.statics.is_empty()))
                .collect();
            let mut b = barrido;
            b.sort_unstable();
            assert_eq!(indice, b);
        };
        igual(&g);
        // Una segunda fuente entra, la primera sale y la segunda muere.
        let b = g.place_for_test(0, "Fecund Greenshell");
        igual(&g);
        let a2 = g.state_mut().move_object(a, Zone::Exile).unwrap();
        igual(&g);
        assert_eq!(g.state().static_sources().len(), 1);
        g.state_mut().move_object(b, Zone::Graveyard).unwrap();
        igual(&g);
        assert!(g.state().static_sources().is_empty());
        let _ = (cria, a2);
    }
}
