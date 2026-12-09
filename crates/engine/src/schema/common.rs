//! Piezas comunes: tipos, zonas, referencias, filtros, cantidades, condiciones, objetivos y costes.

use super::{is_default, tracked_token_abilities};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub enum CardType {
    Artifact,
    Battle,
    Creature,
    Enchantment,
    Instant,
    Kindred,
    Land,
    Planeswalker,
    Sorcery,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub enum Supertype {
    Basic,
    Legendary,
    Snow,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub enum Zone {
    Battlefield,
    Command,
    Exile,
    Graveyard,
    Hand,
    Library,
    Stack,
}

/// Color o maná incoloro.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub enum Color {
    W,
    U,
    B,
    R,
    G,
    C,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub enum Duration {
    EndOfTurn,
    EndOfYourNextTurn,
    Permanent,
}

/// Referencia en minúscula: `self`, `you`, `opponent`, `it` (último objeto producido),
/// `target.N` (objetivo N de la habilidad), `event.object`, `you.library.top`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(transparent)]
pub struct Ref(pub String);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub enum Controller {
    You,
    Opponent,
}

/// Filtro de objetos. `types` es una lista de alternativas (cualquiera de ellos).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Filter {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub types: Vec<CardType>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub not_types: Vec<CardType>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub subtypes: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub controller: Option<Controller>,
    /// Zona donde se buscan los objetos. Por defecto `Battlefield`; la forma canónica la omite.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub zone: Option<Zone>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub enum Attribute {
    Power,
    Toughness,
    ManaValue,
}

/// Expresión de cantidad calculada.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "from", deny_unknown_fields)]
pub enum AmountExpr {
    /// Atributo de un objeto referenciado.
    Attribute { attribute: Attribute, of: Ref },
    /// Número de objetos que cumplen el filtro.
    Count { filter: Filter },
}

/// Cantidad: un número fijo o una expresión.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(untagged)]
pub enum Amount {
    Fixed(i64),
    Expr(AmountExpr),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub enum Op {
    Eq,
    Ne,
    Gt,
    Ge,
    Lt,
    Le,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "type", deny_unknown_fields)]
pub enum Condition {
    Compare {
        left: Amount,
        op: Op,
        right: Amount,
    },
    /// El objeto referenciado cumple el filtro.
    Matches {
        target: Ref,
        filter: Filter,
    },
}

/// Objetivo de una habilidad; se referencia como `target.N` por su posición.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Target {
    pub filter: Filter,
    /// Mínimo de objetivos. Por defecto 1; la forma canónica lo omite.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min: Option<u32>,
    /// Máximo de objetivos. Por defecto 1; la forma canónica lo omite.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max: Option<u32>,
}

/// Parte de un coste.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "type", deny_unknown_fields)]
pub enum CostPart {
    Mana { mana: String },
    Tap,
    Sacrifice { target: Ref },
}

/// Ficha que se crea; es una carta con una sola cara implícita.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct TokenDef {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    pub power: i32,
    pub toughness: i32,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub colors: Vec<Color>,
    pub types: Vec<CardType>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub subtypes: Vec<String>,
    #[serde(
        default,
        skip_serializing_if = "Vec::is_empty",
        deserialize_with = "tracked_token_abilities"
    )]
    pub abilities: Vec<super::Ability>,
}

pub(crate) fn is_false(b: &bool) -> bool {
    is_default(b)
}
