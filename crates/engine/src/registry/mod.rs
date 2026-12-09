//! Bibliotecas del motor: palabras clave, fichas y puntos de regla.
//! Se cargan desde `registry/` y se validan con los tipos del esquema.

use crate::schema::{self, Card, Keyword, Level};
use serde::Deserialize;
use std::path::Path;

/// Lista cerrada de puntos de regla (`registry/rule_points.md`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
pub enum RulePoint {
    CanBlock,
    BlockRequirement,
    CanAttack,
    SummoningSickness,
    AttackCost,
    CombatDamageStep,
    DamageAssignment,
    LethalDamage,
    DamageDealt,
    Destroy,
    CanBeTargeted,
}

impl RulePoint {
    pub const ALL: [RulePoint; 11] = [
        RulePoint::CanBlock,
        RulePoint::BlockRequirement,
        RulePoint::CanAttack,
        RulePoint::SummoningSickness,
        RulePoint::AttackCost,
        RulePoint::CombatDamageStep,
        RulePoint::DamageAssignment,
        RulePoint::LethalDamage,
        RulePoint::DamageDealt,
        RulePoint::Destroy,
        RulePoint::CanBeTargeted,
    ];
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Expansion {
    pub point: RulePoint,
    pub rule: String,
    pub text: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct KeywordDef {
    pub keyword: Keyword,
    pub rule: String,
    pub expansion: Vec<Expansion>,
}

#[derive(Debug, Clone)]
pub struct Registry {
    pub keywords: Vec<KeywordDef>,
    pub tokens: Vec<Card>,
    pub rule_points: Vec<String>,
}

/// Nombres de la forma ``- `Nombre`: ...`` en `rule_points.md`.
pub fn rule_point_names(md: &str) -> Vec<String> {
    md.lines()
        .filter_map(|l| l.strip_prefix("- `"))
        .filter_map(|l| l.split('`').next())
        .map(str::to_string)
        .collect()
}

fn read(dir: &Path, name: &str) -> Result<String, String> {
    std::fs::read_to_string(dir.join(name)).map_err(|e| format!("{name}: {e}"))
}

fn yaml_err(name: &str, e: serde_yaml::Error) -> String {
    match e.location() {
        Some(l) => format!("{name}:{}: {e}", l.line()),
        None => format!("{name}: {e}"),
    }
}

/// Carga y valida las tres bibliotecas de `dir`. El error lleva `fichero:línea`.
pub fn load(dir: &str) -> Result<Registry, String> {
    let dir = Path::new(dir);

    let kw_text = read(dir, "keywords.yaml")?;
    let keywords: Vec<KeywordDef> =
        serde_yaml::from_str(&kw_text).map_err(|e| yaml_err("keywords.yaml", e))?;
    for (i, k) in keywords.iter().enumerate() {
        if keywords[..i].iter().any(|o| o.keyword == k.keyword) {
            return Err(format!(
                "keywords.yaml: palabra clave repetida {:?}",
                k.keyword
            ));
        }
    }
    for k in [
        Keyword::Flying,
        Keyword::Reach,
        Keyword::Haste,
        Keyword::Vigilance,
        Keyword::Trample,
        Keyword::FirstStrike,
        Keyword::Prowess,
        Keyword::Equip,
        Keyword::Enchant,
        Keyword::Offspring,
    ] {
        if !keywords.iter().any(|d| d.keyword == k) {
            return Err(format!("keywords.yaml: falta la palabra clave {k:?}"));
        }
    }

    let md = read(dir, "rule_points.md")?;
    let names = rule_point_names(&md);
    let want: Vec<String> = RulePoint::ALL.iter().map(|p| format!("{p:?}")).collect();
    for (i, n) in names.iter().enumerate() {
        if names[..i].contains(n) {
            return Err(format!("rule_points.md: punto de regla repetido `{n}`"));
        }
        if !want.contains(n) {
            let line = md
                .lines()
                .position(|l| l.starts_with(&format!("- `{n}`")))
                .unwrap_or(0)
                + 1;
            return Err(format!(
                "rule_points.md:{line}: punto de regla desconocido `{n}`"
            ));
        }
    }
    if let Some(m) = want.iter().find(|w| !names.contains(w)) {
        return Err(format!("rule_points.md: falta el punto de regla `{m}`"));
    }

    let tk_text = read(dir, "tokens.yaml")?;
    let raw: Vec<serde_yaml::Value> =
        serde_yaml::from_str(&tk_text).map_err(|e| yaml_err("tokens.yaml", e))?;
    let mut tokens = Vec::new();
    for (i, v) in raw.iter().enumerate() {
        let json = serde_json::to_string(v).map_err(|e| format!("tokens.yaml: {e}"))?;
        let card = schema::parse_card(&json).map_err(|e| format!("tokens.yaml[{i}].{e}"))?;
        for iss in schema::validate(&card) {
            if iss.level == Level::Error {
                return Err(format!("tokens.yaml[{i}] {}: {}", iss.path, iss.message));
            }
        }
        tokens.push(card);
    }

    Ok(Registry {
        keywords,
        tokens,
        rule_points: names,
    })
}
