//! Forma canónica de una carta y diff por ruta.
//!
//! Orden de claves = orden de campos de los structs (se trabaja sobre `Card` tipado).
//! Listas de conjuntos (tipos, subtipos, colores) ordenadas por su texto JSON; sin valores
//! por defecto del esquema; objetivos numerados por primer uso en orden de lectura.

use super::*;
use serde::Serialize;
use serde_json::Value;

/// Diferencia entre dos cartas en una ruta (`faces[0].abilities[0].effects[0].power`).
/// `None` = el valor no existe en ese lado.
#[derive(Debug, Clone, PartialEq)]
pub struct DiffEntry {
    pub path: String,
    pub left: Option<Value>,
    pub right: Option<Value>,
}

// ---------------------------------------------------------------------------
// Recorrido mutable de referencias (lo usan canonicalize y validate)
// ---------------------------------------------------------------------------

/// Visitante: referencia, su ruta y si hay un efecto previo (para `it`).
pub(crate) type RefFn<'a> = &'a mut dyn FnMut(&mut Ref, &str, bool);

fn walk_amount(a: &mut Amount, p: &str, prior: bool, f: RefFn) {
    if let Amount::Expr(
        AmountExpr::Attribute { of, .. }
        | AmountExpr::Counters { of, .. }
        | AmountExpr::ManaSpent { of },
    ) = a
    {
        f(of, &format!("{p}.of"), prior);
    }
}

fn walk_condition(c: &mut Condition, p: &str, prior: bool, f: RefFn) {
    match c {
        Condition::Compare { left, right, .. } => {
            walk_amount(left, &format!("{p}.left"), prior, f);
            walk_amount(right, &format!("{p}.right"), prior, f);
        }
        Condition::Done => {}
        Condition::Matches { target, .. } => f(target, &format!("{p}.target"), prior),
        Condition::Any { conditions } | Condition::All { conditions } => {
            for (i, c) in conditions.iter_mut().enumerate() {
                walk_condition(c, &format!("{p}.conditions[{i}]"), prior, f);
            }
        }
    }
}

fn walk_effects(effs: &mut [Effect], base: &str, prior: bool, f: RefFn) {
    for (i, e) in effs.iter_mut().enumerate() {
        let p = format!("{base}[{i}]");
        let pr = prior || i > 0;
        if let Some(c) = e.condition_mut() {
            walk_condition(c, &format!("{p}.condition"), pr, f);
        }
        match e {
            Effect::ModifyPT {
                target,
                power,
                toughness,
                ..
            }
            | Effect::SetPT {
                target,
                power,
                toughness,
                ..
            } => {
                if let Some(t) = target {
                    f(t, &format!("{p}.target"), pr);
                }
                walk_amount(power, &format!("{p}.power"), pr, f);
                walk_amount(toughness, &format!("{p}.toughness"), pr, f);
            }
            Effect::AddKeyword { target, .. } => {
                if let Some(t) = target {
                    f(t, &format!("{p}.target"), pr);
                }
            }
            Effect::CantBeBlocked { target, .. }
            | Effect::PreventUntap { target, .. }
            | Effect::MoveZone { target, .. }
            | Effect::Tap { target, .. }
            | Effect::Destroy { target, .. }
            | Effect::CopySpell { target, .. } => f(target, &format!("{p}.target"), pr),
            Effect::AddMana { player, .. } | Effect::RevealUntil { player, .. } => {
                f(player, &format!("{p}.player"), pr)
            }
            Effect::DrawCards { player, count, .. }
            | Effect::Discard { player, count, .. }
            | Effect::Scry { player, count, .. }
            | Effect::LookAtTop { player, count, .. } => {
                f(player, &format!("{p}.player"), pr);
                walk_amount(count, &format!("{p}.count"), pr, f);
            }
            Effect::GainLife { player, amount, .. } => {
                f(player, &format!("{p}.player"), pr);
                walk_amount(amount, &format!("{p}.amount"), pr, f);
            }
            Effect::AddCounter { target, count, .. } => {
                if let Some(t) = target {
                    f(t, &format!("{p}.target"), pr);
                }
                walk_amount(count, &format!("{p}.count"), pr, f);
            }
            Effect::Attach { target, host, .. } => {
                f(target, &format!("{p}.target"), pr);
                f(host, &format!("{p}.host"), pr);
            }
            Effect::DealDamage {
                source,
                target,
                amount,
                ..
            } => {
                if let Some(s) = source {
                    f(s, &format!("{p}.source"), pr);
                }
                f(target, &format!("{p}.target"), pr);
                walk_amount(amount, &format!("{p}.amount"), pr, f);
            }
            Effect::CreateToken { player, count, .. } => {
                f(player, &format!("{p}.player"), pr);
                if let Some(c) = count {
                    walk_amount(c, &format!("{p}.count"), pr, f);
                }
            }
            Effect::CreateCopyToken { player, of, .. } => {
                f(player, &format!("{p}.player"), pr);
                f(of, &format!("{p}.of"), pr);
            }
            Effect::GrantPlay { player, target, .. } => {
                f(player, &format!("{p}.player"), pr);
                f(target, &format!("{p}.target"), pr);
            }
            Effect::ReduceCost { target, amount, .. } => {
                if let Some(t) = target {
                    f(t, &format!("{p}.target"), pr);
                }
                walk_amount(amount, &format!("{p}.amount"), pr, f)
            }
            Effect::If {
                test,
                then,
                otherwise,
                ..
            } => {
                walk_condition(test, &format!("{p}.if"), pr, f);
                walk_effects(then, &format!("{p}.then"), pr, f);
                walk_effects(otherwise, &format!("{p}.otherwise"), pr, f);
            }
        }
    }
}

/// Recorre las referencias de una habilidad (coste, disparadores y efectos), no las de
/// las habilidades de fichas (ámbito propio).
pub(crate) fn walk_ability(ab: &mut Ability, base: &str, f: RefFn) {
    match ab {
        Ability::Spell { effects, .. } => {
            walk_effects(effects, &format!("{base}.effects"), false, f)
        }
        Ability::Activated { cost, effects, .. } => {
            for (i, c) in cost.iter_mut().enumerate() {
                if let CostPart::Sacrifice { target } = c {
                    f(target, &format!("{base}.cost[{i}].target"), false);
                }
            }
            walk_effects(effects, &format!("{base}.effects"), false, f);
        }
        Ability::Triggered {
            triggers, effects, ..
        } => {
            for (i, t) in triggers.iter_mut().enumerate() {
                let p = format!("{base}.triggers[{i}]");
                if let Some(s) = &mut t.source {
                    f(s, &format!("{p}.source"), false);
                }
                if let Some(c) = &mut t.condition {
                    walk_condition(c, &format!("{p}.condition"), false, f);
                }
            }
            walk_effects(effects, &format!("{base}.effects"), false, f);
        }
        Ability::Static { replace, effects } => {
            if let Some(r) = replace {
                if let Some(a) = &mut r.max_mana_value {
                    walk_amount(a, &format!("{base}.replace.max_mana_value"), false, f);
                }
                if let Some(a) = &mut r.amount {
                    walk_amount(a, &format!("{base}.replace.amount"), false, f);
                }
                walk_effects(&mut r.instead, &format!("{base}.replace.instead"), false, f);
            }
            walk_effects(effects, &format!("{base}.effects"), false, f)
        }
        Ability::Keyword { .. } => {}
    }
}

pub(crate) fn targets_mut(ab: &mut Ability) -> Option<&mut Vec<Target>> {
    match ab {
        Ability::Spell { targets, .. }
        | Ability::Activated { targets, .. }
        | Ability::Triggered { targets, .. } => Some(targets),
        _ => None,
    }
}

pub(crate) fn effects_mut(ab: &mut Ability) -> Option<&mut Vec<Effect>> {
    match ab {
        Ability::Spell { effects, .. }
        | Ability::Activated { effects, .. }
        | Ability::Triggered { effects, .. }
        | Ability::Static { effects, .. } => Some(effects),
        Ability::Keyword { .. } => None,
    }
}

// ---------------------------------------------------------------------------
// Canonicalización
// ---------------------------------------------------------------------------

fn sort_dedup<T: Serialize + PartialEq>(v: &mut Vec<T>) {
    v.sort_by_key(|x| serde_json::to_string(x).expect("serializable"));
    v.dedup();
}

/// Ordena las listas del filtro. No toca `zone`.
fn canon_filter_lists(f: &mut Filter) {
    sort_dedup(&mut f.types);
    sort_dedup(&mut f.not_types);
    sort_dedup(&mut f.subtypes);
    sort_dedup(&mut f.without_keywords);
    f.any_of.iter_mut().for_each(canon_filter_lists);
    sort_dedup(&mut f.any_of);
}

/// Filtros de objetivo, de recuento, de condición y de disparador: además de
/// ordenar, `zone: Battlefield` es el valor por defecto y se omite.
/// (`RevealUntil.until` usa solo `canon_filter_lists`: su zona natural es la biblioteca.)
fn canon_filter(f: &mut Filter) {
    canon_filter_lists(f);
    if f.zone == Some(Zone::Battlefield) {
        f.zone = None;
    }
    f.any_of.iter_mut().for_each(canon_filter);
    sort_dedup(&mut f.any_of);
}

fn canon_amount(a: &mut Amount) {
    if let Amount::Expr(
        AmountExpr::Count { filter }
        | AmountExpr::CastThisTurn { filter }
        | AmountExpr::Sum { filter, .. },
    ) = a
    {
        canon_filter(filter);
    }
}

fn canon_condition(c: &mut Condition) {
    match c {
        Condition::Compare { left, right, .. } => {
            canon_amount(left);
            canon_amount(right);
        }
        Condition::Done => {}
        Condition::Matches { filter, .. } => canon_filter(filter),
        Condition::Any { conditions } | Condition::All { conditions } => {
            conditions.iter_mut().for_each(canon_condition)
        }
    }
}

fn canon_effects(effs: &mut [Effect]) {
    for e in effs {
        if let Some(c) = e.condition_mut() {
            canon_condition(c);
        }
        match e {
            Effect::ModifyPT {
                affected,
                power,
                toughness,
                ..
            }
            | Effect::SetPT {
                affected,
                power,
                toughness,
                ..
            } => {
                if let Some(f) = affected {
                    canon_filter(f);
                }
                canon_amount(power);
                canon_amount(toughness);
            }
            Effect::AddKeyword {
                affected: Some(f), ..
            } => canon_filter(f),
            Effect::AddCounter {
                affected, count, ..
            } => {
                if let Some(f) = affected {
                    canon_filter(f);
                }
                canon_amount(count);
            }
            Effect::AddMana { colors, .. } => sort_dedup(colors),
            Effect::RevealUntil { until, .. } => canon_filter_lists(until),
            Effect::DrawCards { count, .. }
            | Effect::Discard { count, .. }
            | Effect::Scry { count, .. }
            | Effect::LookAtTop { count, .. } => canon_amount(count),
            Effect::GainLife { amount, .. } => canon_amount(amount),
            Effect::DealDamage { source, amount, .. } => {
                canon_amount(amount);
                if source.as_ref().is_some_and(|s| s.0 == "self") {
                    *source = None;
                }
            }
            Effect::ReduceCost {
                affected, amount, ..
            } => {
                if let Some(f) = affected {
                    canon_filter(f);
                }
                canon_amount(amount);
            }
            Effect::CreateToken { count, token, .. } => {
                if let Some(c) = count {
                    canon_amount(c);
                }
                sort_dedup(&mut token.colors);
                sort_dedup(&mut token.types);
                sort_dedup(&mut token.subtypes);
                token.abilities.iter_mut().for_each(canon_ability);
            }
            Effect::If {
                test,
                then,
                otherwise,
                ..
            } => {
                canon_condition(test);
                canon_effects(then);
                canon_effects(otherwise);
            }
            _ => {}
        }
    }
}

fn target_index(r: &Ref, n: usize) -> Option<usize> {
    r.0.strip_prefix("target.")
        .and_then(|s| s.parse::<usize>().ok())
        .filter(|&i| i < n)
}

/// Numera los objetivos por primer uso y reescribe todas las referencias.
fn renumber_targets(ab: &mut Ability) {
    let n = targets_mut(ab).map_or(0, |t| t.len());
    if n < 2 {
        return;
    }
    let mut order: Vec<usize> = Vec::new();
    walk_ability(ab, "", &mut |r, _, _| {
        if let Some(i) = target_index(r, n) {
            if !order.contains(&i) {
                order.push(i);
            }
        }
    });
    let rest: Vec<usize> = (0..n).filter(|i| !order.contains(i)).collect();
    order.extend(rest);
    let mut map = vec![0; n];
    for (new, &old) in order.iter().enumerate() {
        map[old] = new;
    }
    walk_ability(ab, "", &mut |r, _, _| {
        if let Some(i) = target_index(r, n) {
            r.0 = format!("target.{}", map[i]);
        }
    });
    let ts = targets_mut(ab).expect("tiene objetivos");
    let old = std::mem::take(ts);
    let mut slots: Vec<Option<Target>> = old.into_iter().map(Some).collect();
    *ts = order
        .iter()
        .map(|&o| slots[o].take().expect("cada objetivo una vez"))
        .collect();
}

fn canon_ability(ab: &mut Ability) {
    renumber_targets(ab);
    if let Some(ts) = targets_mut(ab) {
        for t in ts {
            canon_filter(&mut t.filter);
            if t.min == Some(1) {
                t.min = None;
            }
            if t.max == Some(1) {
                t.max = None;
            }
        }
    }
    if let Ability::Triggered { triggers, .. } = ab {
        for t in triggers {
            if let Some(f) = &mut t.filter {
                canon_filter(f);
            }
            if let Some(c) = &mut t.condition {
                canon_condition(c);
            }
        }
    }
    if let Ability::Static {
        replace: Some(r), ..
    } = ab
    {
        if let Some(f) = &mut r.filter {
            canon_filter(f);
        }
        if let Some(a) = &mut r.max_mana_value {
            canon_amount(a);
        }
        if let Some(a) = &mut r.amount {
            canon_amount(a);
        }
        canon_effects(&mut r.instead);
        sort_dedup(&mut r.add_subtypes);
        sort_dedup(&mut r.add_keywords);
    }
    if let Some(effs) = effects_mut(ab) {
        canon_effects(effs);
    }
}

/// Forma canónica de una carta: una única representación correcta.
pub fn canonicalize(card: &Card) -> Card {
    let mut c = card.clone();
    for face in &mut c.faces {
        sort_dedup(&mut face.supertypes);
        sort_dedup(&mut face.types);
        sort_dedup(&mut face.subtypes);
        face.abilities.iter_mut().for_each(canon_ability);
    }
    c
}

// ---------------------------------------------------------------------------
// Diff
// ---------------------------------------------------------------------------

fn diff_values(path: &str, a: Option<&Value>, b: Option<&Value>, out: &mut Vec<DiffEntry>) {
    match (a, b) {
        (Some(Value::Object(x)), Some(Value::Object(y))) => {
            for (k, v) in x {
                diff_values(&join(path, k), Some(v), y.get(k), out);
            }
            for (k, v) in y {
                if !x.contains_key(k) {
                    diff_values(&join(path, k), None, Some(v), out);
                }
            }
        }
        (Some(Value::Array(x)), Some(Value::Array(y))) => {
            for i in 0..x.len().max(y.len()) {
                diff_values(&format!("{path}[{i}]"), x.get(i), y.get(i), out);
            }
        }
        (a, b) if a == b => {}
        (a, b) => out.push(DiffEntry {
            path: path.to_string(),
            left: a.cloned(),
            right: b.cloned(),
        }),
    }
}

fn join(path: &str, key: &str) -> String {
    if path.is_empty() {
        key.to_string()
    } else {
        format!("{path}.{key}")
    }
}

/// Diferencias entre dos cartas, por ruta. Vacío si son iguales.
pub fn diff(a: &Card, b: &Card) -> Vec<DiffEntry> {
    let (x, y) = (
        serde_json::to_value(a).expect("serializable"),
        serde_json::to_value(b).expect("serializable"),
    );
    let mut out = Vec::new();
    diff_values("", Some(&x), Some(&y), &mut out);
    out
}
