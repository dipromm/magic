//! Validación semántica: referencias, condiciones y objetivos.
//!
//! «Condición fuera de sitio» significa solo esto: una referencia dentro de una
//! condición (`condition` de un efecto, `if` de `If`, `condition` de un disparador)
//! que no tiene sentido donde está. Se aplican las mismas reglas que a cualquier
//! referencia: `event.*` solo en habilidades disparadas, `it` solo con un efecto
//! previo, `target.N` declarado. No se comprueba nada más (tipos de `Amount`,
//! operadores, coherencia entre `left` y `right`).

use super::canonical::{diff, effects_mut, walk_ability};
use super::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Level {
    Error,
    Warning,
}

impl Level {
    pub fn as_str(self) -> &'static str {
        match self {
            Level::Error => "error",
            Level::Warning => "warning",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Issue {
    pub level: Level,
    pub path: String,
    pub message: String,
}

fn issue(level: Level, path: &str, message: impl Into<String>) -> Issue {
    Issue {
        level,
        path: path.to_string(),
        message: message.into(),
    }
}

fn tokens_in(effs: &mut [Effect], base: &str, out: &mut Vec<Issue>) {
    for (i, e) in effs.iter_mut().enumerate() {
        let p = format!("{base}[{i}]");
        match e {
            Effect::CreateToken { token, .. } => {
                for (j, ab) in token.abilities.iter_mut().enumerate() {
                    validate_ability(ab, &format!("{p}.token.abilities[{j}]"), out);
                }
            }
            Effect::If {
                then, otherwise, ..
            } => {
                tokens_in(then, &format!("{p}.then"), out);
                tokens_in(otherwise, &format!("{p}.otherwise"), out);
            }
            _ => {}
        }
    }
}

fn validate_ability(ab: &mut Ability, base: &str, out: &mut Vec<Issue>) {
    let n = match ab {
        Ability::Spell { targets, .. }
        | Ability::Activated { targets, .. }
        | Ability::Triggered { targets, .. } => targets.len(),
        _ => 0,
    };
    if let Ability::Static {
        replace: Some(r), ..
    } = ab
    {
        let formas = usize::from(r.modify.is_some())
            + usize::from(!r.instead.is_empty())
            + usize::from(r.prevent);
        if formas != 1 {
            out.push(issue(
                Level::Error,
                &format!("{base}.replace"),
                "un reemplazo lleva exactamente uno de `modify`, `instead` y `prevent`",
            ));
        }
        if r.modify == Some(ReplaceModify::EnterWithCounters)
            && (r.counter.is_none() || r.amount.is_none())
        {
            out.push(issue(
                Level::Error,
                &format!("{base}.replace"),
                "`EnterWithCounters` necesita `counter` y `amount`",
            ));
        }
    }
    let triggered = matches!(ab, Ability::Triggered { .. });
    let mut used = vec![false; n];
    walk_ability(ab, base, &mut |r, path, prior| {
        let t = r.0.as_str();
        match t {
            "self" | "you" | "opponent" | "you.library.top" => {}
            "attached" => {}
            "it" | "it.rest" => {
                if !prior {
                    out.push(issue(Level::Error, path, "`it` sin un efecto previo"));
                }
            }
            _ if t.starts_with("event.") => {
                if !triggered {
                    out.push(issue(
                        Level::Error,
                        path,
                        format!("`{t}` solo existe en habilidades disparadas"),
                    ));
                }
            }
            _ => match t.strip_prefix("target.").map(str::parse::<usize>) {
                Some(Ok(i)) if i < n => used[i] = true,
                Some(Ok(_)) => out.push(issue(
                    Level::Error,
                    path,
                    format!("`{t}` no está declarado en los objetivos"),
                )),
                _ => out.push(issue(
                    Level::Error,
                    path,
                    format!("referencia desconocida `{t}`"),
                )),
            },
        }
    });
    for (i, u) in used.iter().enumerate() {
        if !u {
            out.push(issue(
                Level::Warning,
                &format!("{base}.targets[{i}]"),
                "objetivo declarado y sin usar",
            ));
        }
    }
    if let Some(effs) = effects_mut(ab) {
        tokens_in(effs, &format!("{base}.effects"), out);
    }
}

/// Errores y avisos de sentido de una carta. Vacío si está bien y es canónica.
pub fn validate(card: &Card) -> Vec<Issue> {
    let mut out = Vec::new();
    let mut c = card.clone();
    for (i, face) in c.faces.iter_mut().enumerate() {
        for (j, ab) in face.abilities.iter_mut().enumerate() {
            validate_ability(ab, &format!("faces[{i}].abilities[{j}]"), &mut out);
        }
    }
    if let Some(first) = diff(&canonicalize(card), card).first() {
        out.push(issue(
            Level::Error,
            &first.path,
            "la carta no está en forma canónica",
        ));
    }
    out
}
