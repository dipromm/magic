//! Lanzar hechizos y resolver el tope de la pila (117, 405, 601, 608).
//! F3-5 no paga costes (el maná llega en F3-6) ni aplica efectos (F3-7/F3-8).

use super::{illegal, Game, Illegal, Wait};
use crate::events::{Event, ObjectId, PlayerId, Step};
use crate::state::Zone;

impl Game {
    pub(super) fn cast(
        &mut self,
        player: PlayerId,
        spell: ObjectId,
        targets: Vec<ObjectId>,
    ) -> Result<(), Illegal> {
        if self.wait != Wait::Priority(player) {
            return illegal("no tienes prioridad");
        }
        let Some(obj) = self.state.object(spell) else {
            return illegal("el hechizo no existe");
        };
        if obj.owner != player || obj.zone != Zone::Hand {
            return illegal("el hechizo no está en tu mano");
        }
        let Some(info) = self.info(spell) else {
            return illegal(format!("carta desconocida: {}", obj.card));
        };
        if info.is_land() {
            return illegal("las tierras no se lanzan");
        }
        if !info.is_instant() {
            let principal = matches!(self.step, Step::PrecombatMain | Step::PostcombatMain);
            if player != self.active || !principal || !self.state.zone(Zone::Stack, None).is_empty()
            {
                return illegal("solo a velocidad de instantáneo");
            }
        }
        if let Some(t) = targets.iter().find(|t| !self.state.exists(**t)) {
            return illegal(format!("el objetivo {t} no existe"));
        }
        let en_pila = self.state.move_object(spell, Zone::Stack).expect("existe");
        self.state.emit(Event::SpellCast {
            player,
            spell: en_pila,
            targets,
        });
        // 117.3c: el lanzador recibe prioridad de nuevo, con la ronda de pases a cero.
        self.passes = 0;
        Ok(())
    }

    /// 608.2: resuelve el tope; el permanente va al campo y lo demás al cementerio.
    pub(super) fn resolve_top(&mut self) {
        let Some(top) = self.state.zone(Zone::Stack, None).last().copied() else {
            return;
        };
        let permanente = self.info(top).is_some_and(|i| i.is_permanent());
        self.state.emit(Event::Resolved {
            object: top,
            countered: false,
        });
        let destino = if permanente {
            Zone::Battlefield
        } else {
            Zone::Graveyard
        };
        let nuevo = self.state.move_object(top, destino).expect("existe");
        if permanente {
            self.entered.insert(nuevo, self.turn);
        }
    }
}
