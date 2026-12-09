//! Efectos: `enum` etiquetado por `do`. Todos llevan `optional` y `condition`.
//! (`flatten` no convive con `deny_unknown_fields`, de ahí la macro.)

use super::common::is_false;
use super::{
    tracked_otherwise, tracked_then, Amount, Color, Condition, Duration, Filter, Keyword, Position,
    Ref, TokenDef, Zone,
};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

macro_rules! effects {
    ($( $(#[$m:meta])* $name:ident { $($body:tt)* } )*) => {
        /// Bloque de efecto. Los campos `player`, `target`, `source` son referencias;
        /// `affected` es un filtro (efectos sobre muchos objetos).
        #[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
        #[serde(tag = "do", deny_unknown_fields)]
        pub enum Effect {
            $(
                $(#[$m])*
                $name {
                    #[serde(default, skip_serializing_if = "is_false")]
                    optional: bool,
                    #[serde(default, skip_serializing_if = "Option::is_none")]
                    condition: Option<Condition>,
                    $($body)*
                },
            )*
        }

        impl Effect {
            /// Condición del efecto, sea cual sea su variante.
            pub fn condition_mut(&mut self) -> &mut Option<Condition> {
                match self {
                    $( Effect::$name { condition, .. } => condition, )*
                }
            }
        }
    };
}

effects! {
    ModifyPT {
        #[serde(default, skip_serializing_if = "Option::is_none")] target: Option<Ref>,
        #[serde(default, skip_serializing_if = "Option::is_none")] affected: Option<Filter>,
        power: Amount,
        toughness: Amount,
        #[serde(default, skip_serializing_if = "Option::is_none")] duration: Option<Duration>,
    }
    SetPT {
        #[serde(default, skip_serializing_if = "Option::is_none")] target: Option<Ref>,
        #[serde(default, skip_serializing_if = "Option::is_none")] affected: Option<Filter>,
        power: Amount,
        toughness: Amount,
        #[serde(default, skip_serializing_if = "Option::is_none")] duration: Option<Duration>,
    }
    AddKeyword {
        #[serde(default, skip_serializing_if = "Option::is_none")] target: Option<Ref>,
        #[serde(default, skip_serializing_if = "Option::is_none")] affected: Option<Filter>,
        keyword: Keyword,
        #[serde(default, skip_serializing_if = "Option::is_none")] duration: Option<Duration>,
    }
    CantBeBlocked { target: Ref, #[serde(default, skip_serializing_if = "Option::is_none")] duration: Option<Duration> }
    PreventUntap { target: Ref, #[serde(default, skip_serializing_if = "Option::is_none")] duration: Option<Duration> }
    /// Añade maná; con varios colores, el jugador elige uno.
    AddMana { player: Ref, colors: Vec<Color> }
    /// Bloque v2 `DrawCards`: emite un evento `CardDrawn` por cada carta robada
    /// (en `spec/events.yaml`, `DrawCard` de `covers` es la primitiva v1).
    DrawCards { player: Ref, count: Amount }
    Discard { player: Ref, count: Amount }
    GainLife { player: Ref, amount: Amount }
    Scry { player: Ref, count: Amount }
    LookAtTop { player: Ref, count: Amount }
    RevealUntil { player: Ref, until: Filter }
    AddCounter {
        #[serde(default, skip_serializing_if = "Option::is_none")] target: Option<Ref>,
        #[serde(default, skip_serializing_if = "Option::is_none")] affected: Option<Filter>,
        counter: String,
        count: Amount,
    }
    MoveZone {
        target: Ref,
        to: Zone,
        #[serde(default, skip_serializing_if = "is_false")]
        tapped: bool,
        /// Solo con `to: Library`.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        position: Option<Position>,
    }
    Tap { target: Ref }
    Destroy { target: Ref }
    Attach { target: Ref, host: Ref }
    /// `source` por defecto es `self`; la forma canónica lo omite.
    DealDamage { #[serde(default, skip_serializing_if = "Option::is_none")] source: Option<Ref>, target: Ref, amount: Amount }
    CreateToken {
        player: Ref,
        #[serde(default, skip_serializing_if = "Option::is_none")] count: Option<Amount>,
        token: TokenDef,
    }
    CreateCopyToken { player: Ref, of: Ref }
    CopySpell { target: Ref }
    GrantPlay { player: Ref, target: Ref, duration: Duration }
    ReduceCost {
        #[serde(default, skip_serializing_if = "Option::is_none")] target: Option<Ref>,
        #[serde(default, skip_serializing_if = "Option::is_none")] affected: Option<Filter>,
        amount: Amount,
    }
    /// Efectos según una condición evaluada al resolver.
    If {
        #[serde(rename = "if")]
        test: Condition,
        #[serde(deserialize_with = "tracked_then")]
        then: Vec<Effect>,
        #[serde(default, skip_serializing_if = "Vec::is_empty", deserialize_with = "tracked_otherwise")]
        otherwise: Vec<Effect>,
    }
}
