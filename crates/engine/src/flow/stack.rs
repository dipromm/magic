//! Lanzar hechizos y resolver el tope de la pila (117, 405, 601, 608).
//! Los costes se pagan con `costs`; los efectos llegan en F3-7/F3-8.

use super::{illegal, Game, Illegal, Wait};
use crate::costs::{Cost, Payment};
use crate::events::{Event, ObjectId, PlayerId, Step};
use crate::mana::Color;
use crate::state::Zone;

impl Game {
    /// ¿Puede `player` lanzar `spell` con este X ahora mismo? Misma comprobación que `cast`.
    pub fn can_cast(&self, player: PlayerId, spell: ObjectId, x: u32) -> bool {
        self.check_cast(player, spell, &[], x).is_ok()
    }

    /// Todas las comprobaciones de 601.2, incluido el pago, sin cambiar nada.
    fn check_cast(
        &self,
        player: PlayerId,
        spell: ObjectId,
        targets: &[ObjectId],
        x: u32,
    ) -> Result<Payment, Illegal> {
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
        let coste = Cost::spell(info.mana_cost.as_deref()).map_err(Illegal)?;
        coste.check(self, player, None, x)
    }

    pub(super) fn cast(
        &mut self,
        player: PlayerId,
        spell: ObjectId,
        targets: Vec<ObjectId>,
        x: u32,
    ) -> Result<(), Illegal> {
        let pago = self.check_cast(player, spell, &targets, x)?;
        pago.apply(self);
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

    /// 605: gira un permanente para añadir maná; no usa la pila ni cambia la ronda de pases.
    pub(super) fn activate_mana(
        &mut self,
        player: PlayerId,
        source: ObjectId,
        color: Option<Color>,
    ) -> Result<(), Illegal> {
        if self.wait != Wait::Priority(player) {
            return illegal("no tienes prioridad");
        }
        let Some(obj) = self.state.object(source) else {
            return illegal("la fuente no existe");
        };
        if obj.owner != player || obj.zone != Zone::Battlefield {
            return illegal("la fuente no es tuya o no está en el campo");
        }
        if self.state.is_tapped(source) {
            return illegal("la fuente ya está girada");
        }
        let colores = self
            .info(source)
            .map(|i| i.mana_ability)
            .unwrap_or_default();
        let Some(primero) = colores.first().copied() else {
            return illegal("la fuente no tiene habilidad de maná");
        };
        let color = color.unwrap_or(primero);
        if !colores.contains(&color) {
            return illegal("la fuente no produce ese color");
        }
        self.state.set_tapped(source, true);
        self.state.emit(Event::Tapped { object: source });
        self.state.add_mana(player, color, Some(source));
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
