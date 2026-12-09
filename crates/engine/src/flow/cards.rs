//! Lo que el flujo necesita saber de una carta: tipos y fuerza/resistencia.
//! Los efectos llegan con el intérprete (F3-7, F3-8).

use crate::compile::CardLib;
use crate::schema::{Ability, CardType, Color, CostPart, Effect};
use std::path::Path;
use std::sync::Arc;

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

/// Catálogo de cartas por nombre: envuelve la biblioteca compilada, que se comparte con `Arc`.
/// `test_creature N/M` existe siempre (escenarios).
#[derive(Clone, Debug, Default)]
pub struct CardDb {
    lib: Arc<CardLib>,
}

impl From<Arc<CardLib>> for CardDb {
    fn from(lib: Arc<CardLib>) -> Self {
        CardDb { lib }
    }
}

impl CardDb {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn insert(&mut self, name: &str, info: CardInfo) {
        Arc::make_mut(&mut self.lib).insert_info(name, info);
    }

    /// Carga y compila todos los `*.json` de una carpeta de cartas v2.
    pub fn from_dir(dir: &Path) -> Result<Self, String> {
        Ok(CardDb {
            lib: Arc::new(CardLib::load(dir)?),
        })
    }

    /// Como `from_dir`, con varias carpetas.
    pub fn from_dirs(dirs: &[&Path]) -> Result<Self, String> {
        Ok(CardDb {
            lib: Arc::new(CardLib::load_dirs(dirs)?),
        })
    }

    pub fn lib(&self) -> &Arc<CardLib> {
        &self.lib
    }

    pub fn info(&self, name: &str) -> Option<CardInfo> {
        self.lib.prog(name).map(|p| p.info.clone())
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
pub(crate) fn mana_ability(abilities: &[Ability]) -> Vec<Color> {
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
