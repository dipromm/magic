//! Esquema de carta v2: los tipos son la única fuente de verdad del formato.
//! El JSON Schema (`schema/card.schema.json`) se genera desde ellos.

mod ability;
mod canonical;
mod common;
mod effect;
mod validate;

pub use ability::*;
pub use canonical::*;
pub use common::*;
pub use effect::*;
pub use validate::*;

use schemars::{schema_for, JsonSchema};
use serde::{Deserialize, Serialize};

/// Disposición de las caras de una carta.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub enum Layout {
    #[default]
    Normal,
    Transform,
    Modal,
    Split,
    Adventure,
}

/// Una carta. Las caras (`faces`) van siempre, incluso con una sola.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Card {
    pub name: String,
    #[serde(default, skip_serializing_if = "is_default")]
    pub layout: Layout,
    #[schemars(length(min = 1))]
    pub faces: Vec<Face>,
}

/// Una cara de carta.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Face {
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mana_cost: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub supertypes: Vec<Supertype>,
    pub types: Vec<CardType>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub subtypes: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub power: Option<i32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub toughness: Option<i32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub oracle_text: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Vec::is_empty",
        deserialize_with = "tracked_vec"
    )]
    pub abilities: Vec<Ability>,
}

pub(crate) fn is_default<T: Default + PartialEq>(v: &T) -> bool {
    *v == T::default()
}

const MARK: &str = "@@";

fn join_path(a: &str, b: &str) -> String {
    let a = if a == "." { "" } else { a };
    match (a.is_empty(), b.is_empty() || b.starts_with('[')) {
        (true, _) => b.to_string(),
        (_, true) => format!("{a}{b}"),
        _ => format!("{a}.{b}"),
    }
}

/// Quita el sufijo ` at line N column M` que añade serde_json; solo si es exactamente ese.
fn strip_location(msg: &str) -> &str {
    if let Some((m, tail)) = msg.rsplit_once(" at line ") {
        if let Some((l, c)) = tail.split_once(" column ") {
            let digits = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
            if digits(l) && digits(c) {
                return m;
            }
        }
    }
    msg
}

/// Separa un mensaje con ruta relativa codificada (`@@ruta@@mensaje`).
/// El texto ` at line ` dentro de un valor del JSON se conserva.
/// Limitación: un valor que contenga `@@` al principio del mensaje puede confundir la ruta.
fn decode(msg: &str) -> (String, String) {
    let msg = strip_location(msg);
    match msg.strip_prefix(MARK).and_then(|r| r.split_once(MARK)) {
        Some((p, m)) => (p.to_string(), m.to_string()),
        None => (String::new(), msg.to_string()),
    }
}

/// Lee una lista de enums etiquetados conservando la ruta del fallo.
/// serde pierde la ruta dentro de los enums con etiqueta interna; aquí cada
/// elemento se lee aparte y el error vuelve con su ruta relativa.
///
/// `name` es el campo, para cuando el serde de fuera no lo ve (dentro de un enum
/// con etiqueta interna); vacío si la ruta hasta la lista ya es correcta.
fn tracked<'de, D, T>(d: D, name: &str) -> Result<Vec<T>, D::Error>
where
    D: serde::Deserializer<'de>,
    T: serde::de::DeserializeOwned,
{
    let vals = Vec::<serde_json::Value>::deserialize(d)?;
    let mut out = Vec::with_capacity(vals.len());
    for (i, v) in vals.into_iter().enumerate() {
        match serde_path_to_error::deserialize::<_, T>(v) {
            Ok(t) => out.push(t),
            Err(e) => {
                let (q, msg) = decode(&e.inner().to_string());
                let rest = join_path(&e.path().to_string(), &q);
                let rel = join_path(&join_path(name, &format!("[{i}]")), &rest);
                return Err(serde::de::Error::custom(format!("{MARK}{rel}{MARK}{msg}")));
            }
        }
    }
    Ok(out)
}

macro_rules! tracked_fn {
    ($fname:ident, $name:expr) => {
        pub(crate) fn $fname<'de, D, T>(d: D) -> Result<Vec<T>, D::Error>
        where
            D: serde::Deserializer<'de>,
            T: serde::de::DeserializeOwned,
        {
            tracked(d, $name)
        }
    };
}

tracked_fn!(tracked_vec, "");
tracked_fn!(tracked_effects, "effects");
tracked_fn!(tracked_then, "then");
tracked_fn!(tracked_otherwise, "otherwise");
tracked_fn!(tracked_token_abilities, "token.abilities");

/// Lee una carta desde JSON. El error incluye la ruta del fallo.
pub fn parse_card(json: &str) -> Result<Card, String> {
    let mut de = serde_json::Deserializer::from_str(json);
    serde_path_to_error::deserialize(&mut de).map_err(|e| {
        let (q, msg) = decode(&e.inner().to_string());
        format!("{}: {}", join_path(&e.path().to_string(), &q), msg)
    })
}

/// JSON Schema de `Card`, en texto estable (indentado, `\n` final).
pub fn card_json_schema() -> String {
    let mut s = serde_json::to_string_pretty(&schema_for!(Card)).expect("schema serializable");
    s.push('\n');
    s
}

#[cfg(test)]
mod tests {
    use super::decode;

    #[test]
    fn decode_keeps_at_line_in_value() {
        let (p, m) = decode("@@p@@unknown variant `x at line y`");
        assert_eq!(
            (p.as_str(), m.as_str()),
            ("p", "unknown variant `x at line y`")
        );
        let (p, m) = decode("@@p@@boom at line 3 column 7");
        assert_eq!((p.as_str(), m.as_str()), ("p", "boom"));
    }
}
