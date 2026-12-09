//! Los cinco tipos de habilidad.

use super::common::is_false;
use super::{tracked_effects, Amount, Condition, CostPart, Effect, Filter, Ref, Target};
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
    FirstStrike,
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
    /// Entra con contadores (`counter`, `amount`).
    EnterWithCounters,
}

/// Efecto de reemplazo: transforma un evento antes de que ocurra (614, 615).
/// Lleva exactamente uno de `modify`, `instead` y `prevent`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Replace {
    pub event: Event,
    /// Modifica el evento (`EnterTapped`, `EnterWithCounters`…).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub modify: Option<ReplaceModify>,
    /// Sustituye el evento por estos efectos (solo `MoveZone` de sí mismo).
    #[serde(
        default,
        skip_serializing_if = "Vec::is_empty",
        deserialize_with = "tracked_effects"
    )]
    pub instead: Vec<Effect>,
    /// Previene el evento (615).
    #[serde(default, skip_serializing_if = "is_false")]
    pub prevent: bool,
    /// `EnterWithCounters`: tipo de contador.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub counter: Option<String>,
    /// `EnterWithCounters`: cuántos contadores.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub amount: Option<Amount>,
    /// «Puedes»: el jugador decide si se aplica.
    #[serde(default, skip_serializing_if = "is_false")]
    pub optional: bool,
    /// `EnterAsCopy`: filtro de los objetos que se pueden copiar.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub filter: Option<Filter>,
    /// `EnterAsCopy`: valor de maná máximo del objeto copiado.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_mana_value: Option<Amount>,
    /// `EnterAsCopy`: subtipos que se añaden a la copia.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub add_subtypes: Vec<String>,
    /// `EnterAsCopy`: palabras clave que se añaden a la copia.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub add_keywords: Vec<Keyword>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[allow(clippy::large_enum_variant)]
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
