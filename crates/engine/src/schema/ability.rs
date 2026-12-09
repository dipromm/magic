//! Los cinco tipos de habilidad.

use super::{tracked_effects, Condition, CostPart, Effect, Filter, Ref, Target};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub enum Event {
    Enters,
    Dies,
    Leaves,
    Sacrificed,
    Cast,
    Attacks,
    DealsDamage,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub enum Keyword {
    Flying,
    Reach,
    Haste,
    Vigilance,
    Trample,
    Prowess,
    Equip,
    Enchant,
    Offspring,
}

/// Disparador: un evento, a quién afecta y una condición opcional.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Trigger {
    pub event: Event,
    /// Objeto concreto que provoca el evento (p. ej. `self`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<Ref>,
    /// Filtro del objeto que provoca el evento.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub filter: Option<Filter>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub condition: Option<Condition>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub enum ReplaceModify {
    EnterTapped,
    EnterAsCopy,
}

/// Efecto de reemplazo: modifica un evento antes de que ocurra.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Replace {
    pub event: Event,
    pub modify: ReplaceModify,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum Ability {
    Spell {
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        targets: Vec<Target>,
        #[serde(deserialize_with = "tracked_effects")]
        effects: Vec<Effect>,
    },
    Activated {
        cost: Vec<CostPart>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        targets: Vec<Target>,
        #[serde(deserialize_with = "tracked_effects")]
        effects: Vec<Effect>,
    },
    Triggered {
        triggers: Vec<Trigger>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        targets: Vec<Target>,
        #[serde(deserialize_with = "tracked_effects")]
        effects: Vec<Effect>,
    },
    Static {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        replace: Option<Replace>,
        #[serde(
            default,
            skip_serializing_if = "Vec::is_empty",
            deserialize_with = "tracked_effects"
        )]
        effects: Vec<Effect>,
    },
    Keyword {
        keyword: Keyword,
        /// Parámetro de la palabra clave (coste de Equip, de Offspring…).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        value: Option<String>,
    },
}
