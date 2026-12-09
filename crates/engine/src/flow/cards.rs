//! Lo que el flujo necesita saber de una carta: tipos y fuerza/resistencia.
//! Los efectos llegan con el intérprete (F3-7, F3-8).

use crate::schema::{Ability, CardType, Color, CostPart, Effect};
use std::collections::BTreeMap;
use std::path::Path;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CardInfo {
    pub types: Vec<CardType>,
    pub power: Option<i32>,
    pub toughness: Option<i32>,
    /// Coste de maná de la carta (`{1}{G}`).
    pub mana_cost: Option<String>,
    /// Colores de su habilidad de maná `{T}: Add ...` (vacío si no tiene).
    pub mana_ability: Vec<Color>,
}

impl CardInfo {
    pub fn is_creature(&self) -> bool {
        self.types.contains(&CardType::Creature)
    }

    pub fn is_instant(&self) -> bool {
        self.types.contains(&CardType::Instant)
    }

    pub fn is_land(&self) -> bool {
        self.types.contains(&CardType::Land)
    }

    /// Un hechizo permanente acaba en el campo de batalla (608.3).
    pub fn is_permanent(&self) -> bool {
        self.types.iter().any(|t| {
            matches!(
                t,
                CardType::Artifact
                    | CardType::Battle
                    | CardType::Creature
                    | CardType::Enchantment
                    | CardType::Land
                    | CardType::Planeswalker
            )
        })
    }
}

/// Catálogo de cartas por nombre. `test_creature N/M` existe siempre (escenarios).
#[derive(Clone, Debug, Default)]
pub struct CardDb {
    cards: BTreeMap<String, CardInfo>,
}

impl CardDb {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn insert(&mut self, name: &str, info: CardInfo) {
        self.cards.insert(name.to_string(), info);
    }

    /// Carga todos los `*.json` de una carpeta de cartas v2.
    pub fn from_dir(dir: &Path) -> Result<Self, String> {
        let mut db = CardDb::new();
        let entradas = std::fs::read_dir(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        let mut rutas: Vec<_> = entradas
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.extension().is_some_and(|x| x == "json"))
            .collect();
        rutas.sort();
        for ruta in rutas {
            let texto =
                std::fs::read_to_string(&ruta).map_err(|e| format!("{}: {e}", ruta.display()))?;
            let (nombre, info) =
                parse_card(&texto).map_err(|e| format!("{}: {e}", ruta.display()))?;
            db.cards.insert(nombre, info);
        }
        Ok(db)
    }

    pub fn info(&self, name: &str) -> Option<CardInfo> {
        if let Some(pt) = name.strip_prefix("test_creature ") {
            let (p, t) = pt.split_once('/')?;
            return Some(CardInfo {
                types: vec![CardType::Creature],
                power: p.parse().ok(),
                toughness: t.parse().ok(),
                ..Default::default()
            });
        }
        self.cards.get(name).cloned()
    }
}

/// Nombre y datos de juego de una carta v2 (primera cara).
pub fn parse_card(texto: &str) -> Result<(String, CardInfo), String> {
    let carta = crate::schema::parse_card(texto).map_err(|e| e.to_string())?;
    let cara = carta.faces.first().ok_or("la carta no tiene caras")?;
    Ok((
        carta.name.clone(),
        CardInfo {
            types: cara.types.clone(),
            power: cara.power,
            toughness: cara.toughness,
            mana_cost: cara.mana_cost.clone(),
            mana_ability: mana_ability(&cara.abilities),
        },
    ))
}

/// Colores de la habilidad de maná: activada con coste solo `{T}` y un `AddMana`.
fn mana_ability(abilities: &[Ability]) -> Vec<Color> {
    for a in abilities {
        if let Ability::Activated { cost, effects, .. } = a {
            if matches!(cost.as_slice(), [CostPart::Tap]) {
                for e in effects {
                    if let Effect::AddMana { colors, .. } = e {
                        return colors.clone();
                    }
                }
            }
        }
    }
    Vec::new()
}
