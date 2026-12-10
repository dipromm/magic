//! Puntos de regla: el combate y los turnos preguntan aquí, no a cada palabra clave.
//! Las palabras clave de un objeto (impresas, concedidas por efectos o por Equipo) se
//! expanden con `registry/keywords.yaml` a pares `(palabra clave, punto)`.

use crate::events::ObjectId;
use crate::flow::Game;
use crate::schema::Keyword;

pub use crate::registry::RulePoint;

impl Game {
    /// Palabras clave actuales (capas) expandidas a puntos de regla.
    fn points_of(&self, id: ObjectId) -> Vec<(Keyword, RulePoint)> {
        self.characteristics(id)
            .map(|c| self.lib().expand(&c.keywords))
            .unwrap_or_default()
    }

    fn answers(&self, id: ObjectId, keyword: Keyword, point: RulePoint) -> bool {
        self.points_of(id).contains(&(keyword, point))
    }

    fn is_creature_now(&self, id: ObjectId) -> bool {
        self.characteristics(id)
            .is_some_and(|c| c.types.contains(&crate::schema::CardType::Creature))
    }

    /// 302.6 y 702.10b: mal de invocación (entró este turno y no tiene Haste).
    pub(crate) fn summoning_sick(&self, id: ObjectId) -> bool {
        self.entered.get(&id) == Some(&self.turn)
            && !self.answers(id, Keyword::Haste, RulePoint::SummoningSickness)
    }

    /// 508.1: ¿puede ser declarada atacante por el jugador activo?
    pub(crate) fn can_attack_with(&self, id: ObjectId) -> bool {
        self.state
            .object(id)
            .is_some_and(|o| o.owner == self.active && o.zone == crate::state::Zone::Battlefield)
            && self.is_creature_now(id)
            && !self.state.is_tapped(id)
            && !self.summoning_sick(id)
    }

    /// 508.1f y 702.20b: atacar gira a la criatura salvo que tenga Vigilance.
    pub(crate) fn taps_to_attack(&self, id: ObjectId) -> bool {
        !self.answers(id, Keyword::Vigilance, RulePoint::CanAttack)
    }

    /// 509.1 y 702.9b: ¿puede `blocker` bloquear a `attacker`? No mira de quién es cada uno.
    pub fn can_block(&self, blocker: ObjectId, attacker: ObjectId) -> bool {
        if !self.is_creature_now(blocker) || self.state.is_tapped(blocker) {
            return false;
        }
        // Solo bloquea a un volador quien tenga un punto CanBlock (Flying o Reach).
        let restringe = self.answers(attacker, Keyword::Flying, RulePoint::CanBlock);
        !restringe
            || self
                .points_of(blocker)
                .iter()
                .any(|(_, p)| *p == RulePoint::CanBlock)
    }

    /// 702.7b: reparte daño en el paso de primer golpe.
    pub(crate) fn deals_first_strike(&self, id: ObjectId) -> bool {
        self.answers(id, Keyword::FirstStrike, RulePoint::CombatDamageStep)
    }

    /// 702.19b: puede asignar el daño sobrante al jugador atacado.
    pub(crate) fn may_trample(&self, id: ObjectId) -> bool {
        self.answers(id, Keyword::Trample, RulePoint::DamageAssignment)
    }

    /// 510.1c: daño letal para asignar a `id`: resistencia menos el daño ya marcado (mínimo 1).
    pub fn lethal_damage(&self, id: ObjectId) -> i32 {
        let t = self.toughness(id).unwrap_or(0);
        (t - self.state.damage(id)).max(1)
    }
}
