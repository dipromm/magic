//! Compilación de cartas v2 a programas internos (se hace una vez por proceso).
//! Durante la partida no se toca JSON: las referencias ya son índices o variantes.

use crate::flow::CardInfo;
use crate::refs::{CAmount, CCond, CRef};
use crate::schema::{
    self, Ability, Amount, CardType, Condition, Duration, Effect, Filter, Keyword, Position, Ref,
    Zone,
};
use std::collections::BTreeMap;
use std::path::Path;
use std::sync::Arc;

/// Quién decide un `optional`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Chooser {
    Controller,
    /// El primer oponente del controlador.
    Opponent,
}

/// Efecto con las referencias ya compiladas. Lo que el intérprete aún no ejecuta es `Unsupported`.
#[derive(Clone, Debug, PartialEq)]
#[allow(clippy::large_enum_variant)]
pub enum Eff {
    ModifyPT {
        target: Option<CRef>,
        affected: Option<Filter>,
        power: CAmount,
        toughness: CAmount,
        duration: Option<Duration>,
    },
    DealDamage {
        source: CRef,
        target: CRef,
        amount: CAmount,
    },
    LookAtTop {
        player: CRef,
        count: CAmount,
    },
    MoveZone {
        target: CRef,
        to: Zone,
        tapped: bool,
        position: Option<Position>,
    },
    GrantPlay {
        player: CRef,
        target: CRef,
        duration: Duration,
    },
    Destroy {
        target: CRef,
    },
    AddKeyword {
        target: Option<CRef>,
        affected: Option<Filter>,
        keyword: Keyword,
        duration: Option<Duration>,
    },
    Unsupported(String),
}

#[derive(Clone, Debug, PartialEq)]
pub enum OpKind {
    Eff(Eff),
    If {
        cond: CCond,
        then: Arc<Vec<Op>>,
        otherwise: Arc<Vec<Op>>,
    },
    /// Ejecuta el cuerpo una vez por cada objeto del campo que cumple el filtro (`each`).
    ForEach {
        filter: Filter,
        body: Arc<Vec<Op>>,
    },
}

#[derive(Clone, Debug, PartialEq)]
pub struct Op {
    pub optional: bool,
    pub chooser: Chooser,
    pub cond: Option<CCond>,
    pub kind: OpKind,
}

pub type Program = Arc<Vec<Op>>;

/// Objetivo de un hechizo o habilidad: filtro y cantidad.
#[derive(Clone, Debug, PartialEq)]
pub struct TargetSpec {
    pub filter: Filter,
    pub min: u32,
    pub max: u32,
}

#[derive(Clone, Debug)]
pub struct TriggerProg {
    pub trigger: schema::Trigger,
    pub cond: Option<CCond>,
    pub targets: Vec<TargetSpec>,
    pub program: Program,
    pub index: usize,
}

/// Estática `ModifyPT` con su condición `while`.
#[derive(Clone, Debug)]
pub struct StaticProg {
    /// Afecta al objeto al que está unida la fuente (Aura o Equipo), no a un filtro.
    pub attached: bool,
    pub cond: Option<CCond>,
    pub affected: Filter,
    pub power: CAmount,
    pub toughness: CAmount,
}

#[derive(Clone, Debug, Default)]
pub struct CardProg {
    pub info: CardInfo,
    pub keywords: Vec<Keyword>,
    /// Puntos de regla que decide cada palabra clave, expandidos desde `registry/keywords.yaml`.
    pub keyword_points: Vec<crate::registry::RulePoint>,
    pub spell_targets: Vec<TargetSpec>,
    pub spell: Option<Program>,
    pub triggers: Vec<TriggerProg>,
    pub statics: Vec<StaticProg>,
    /// Palabras clave que la fuente da al objeto al que está unida (`AddKeyword` con `attached`).
    pub attached_keywords: Vec<Keyword>,
    /// Aura: filtro de lo que puede encantar (702.5a).
    pub enchant: Option<Filter>,
    /// Coste de equipar (702.6a), como texto de maná.
    pub equip_cost: Option<String>,
    /// Coste adicional opcional de Offspring (702.175a).
    pub offspring_cost: Option<String>,
    /// Reemplazos de la propia carta (614, 615).
    pub replacements: Vec<ReplProg>,
}

/// Qué hace un reemplazo compilado.
#[derive(Clone, Debug, PartialEq)]
pub enum ReplKind {
    EnterTapped,
    EnterWithCounters {
        counter: String,
        amount: CAmount,
    },
    /// El evento pasa a mover el objeto a esta zona.
    InsteadMoveTo(Zone),
    Prevent,
    /// Aún sin soporte: el motor no lo aplica. Incluye `EnterAsCopy`, los reemplazos
    /// con `optional: true` (se compilan sin aviso) y los `instead` que no mueven `self`.
    Unsupported,
}

#[derive(Clone, Debug)]
pub struct ReplProg {
    pub event: schema::Event,
    pub kind: ReplKind,
    pub index: usize,
}

/// Cartas preparadas. Inmutable una vez cargada; las partidas la comparten con `Arc`.
#[derive(Clone, Debug)]
pub struct CardLib {
    cards: BTreeMap<String, Arc<CardProg>>,
    compilations: usize,
    /// Expansión de cada palabra clave (se lee una vez al crear la biblioteca).
    keyword_defs: Vec<crate::registry::KeywordDef>,
    static_cards: Arc<std::collections::BTreeSet<String>>,
}

impl Default for CardLib {
    fn default() -> Self {
        Self::new()
    }
}

impl CardLib {
    pub fn new() -> Self {
        let keyword_defs = serde_yaml::from_str(include_str!("../../../registry/keywords.yaml"))
            .expect("registry/keywords.yaml es válido (lo comprueba `registry check`)");
        CardLib {
            cards: BTreeMap::new(),
            compilations: 0,
            static_cards: Arc::default(),
            keyword_defs,
        }
    }

    /// Carga y compila todos los `*.json` de una carpeta de cartas v2.
    pub fn load(dir: &Path) -> Result<Self, String> {
        Self::load_dirs(&[dir])
    }

    /// Carga varias carpetas en una sola biblioteca (las cartas de prueba de los escenarios).
    pub fn load_dirs(dirs: &[&Path]) -> Result<Self, String> {
        let mut lib = CardLib::new();
        for dir in dirs {
            lib.load_into(dir)?;
        }
        Ok(lib)
    }

    fn load_into(&mut self, dir: &Path) -> Result<(), String> {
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
            self.add_text(&texto)
                .map_err(|e| format!("{}: {e}", ruta.display()))?;
        }
        Ok(())
    }

    /// Valida y compila una carta v2 desde su JSON.
    pub fn add_text(&mut self, texto: &str) -> Result<String, String> {
        let carta = schema::parse_card(texto).map_err(|e| e.to_string())?;
        let cara = carta.faces.first().ok_or("la carta no tiene caras")?;
        let mut prog = CardProg {
            info: CardInfo {
                types: cara.types.clone(),
                power: cara.power,
                toughness: cara.toughness,
                mana_cost: cara.mana_cost.clone(),
                mana_ability: crate::flow::cards::mana_ability(&cara.abilities),
            },
            ..Default::default()
        };
        for (index, a) in cara.abilities.iter().enumerate() {
            compile_ability(&mut prog, a, index)?;
        }
        for k in &prog.keywords {
            if let Some(def) = self.keyword_defs.iter().find(|d| d.keyword == *k) {
                prog.keyword_points
                    .extend(def.expansion.iter().map(|e| e.point));
            }
        }
        self.compilations += 1;
        if !prog.statics.is_empty() {
            Arc::make_mut(&mut self.static_cards).insert(carta.name.clone());
        }
        self.cards.insert(carta.name.clone(), Arc::new(prog));
        Ok(carta.name)
    }

    /// Carta solo con datos de juego (tests y mazos sin habilidades).
    pub fn insert_info(&mut self, name: &str, info: CardInfo) {
        let prog = CardProg {
            info,
            ..Default::default()
        };
        self.cards.insert(name.to_string(), Arc::new(prog));
    }

    /// Cuántas cartas se han compilado desde que existe la biblioteca.
    pub fn compilations(&self) -> usize {
        self.compilations
    }

    /// Puntos de regla que deciden las palabras clave dadas, según `registry/keywords.yaml`.
    pub fn expand(&self, keywords: &[Keyword]) -> Vec<(Keyword, crate::registry::RulePoint)> {
        keywords
            .iter()
            .flat_map(|k| {
                self.keyword_defs
                    .iter()
                    .filter(move |d| d.keyword == *k)
                    .flat_map(move |d| d.expansion.iter().map(move |e| (*k, e.point)))
            })
            .collect()
    }

    /// Nombres de las cartas con estáticas de efecto continuo (índice de fuentes).
    pub fn static_cards(&self) -> Arc<std::collections::BTreeSet<String>> {
        self.static_cards.clone()
    }

    pub fn prog(&self, name: &str) -> Option<Arc<CardProg>> {
        if let Some(pt) = name.strip_prefix("test_creature ") {
            let (p, t) = pt.split_once('/')?;
            return Some(Arc::new(CardProg {
                info: CardInfo {
                    types: vec![CardType::Creature],
                    power: p.parse().ok(),
                    toughness: t.parse().ok(),
                    ..Default::default()
                },
                ..Default::default()
            }));
        }
        self.cards.get(name).cloned()
    }
}

fn compile_ability(prog: &mut CardProg, a: &Ability, index: usize) -> Result<(), String> {
    let specs = |ts: &[schema::Target]| -> Vec<TargetSpec> {
        ts.iter()
            .map(|t| TargetSpec {
                filter: t.filter.clone(),
                min: t.min.unwrap_or(1),
                max: t.max.unwrap_or(1),
            })
            .collect()
    };
    match a {
        Ability::Spell { targets, effects } => {
            prog.spell_targets = specs(targets);
            prog.spell = Some(compile_ops(effects, None, 0)?);
        }
        Ability::Triggered {
            triggers,
            targets,
            effects,
        } => {
            for t in triggers {
                let cond = t
                    .condition
                    .as_ref()
                    .map(|c| compile_cond(c, None))
                    .transpose()?;
                prog.triggers.push(TriggerProg {
                    trigger: t.clone(),
                    cond,
                    targets: specs(targets),
                    program: compile_ops(effects, None, 0)?,
                    index,
                });
            }
        }
        Ability::Static { effects, replace } => {
            if let Some(r) = replace {
                let kind = match (&r.modify, r.prevent, r.instead.as_slice()) {
                    _ if r.optional => ReplKind::Unsupported,
                    (Some(schema::ReplaceModify::EnterTapped), false, []) => ReplKind::EnterTapped,
                    (Some(schema::ReplaceModify::EnterWithCounters), false, []) => {
                        match (&r.counter, &r.amount) {
                            (Some(c), Some(a)) => ReplKind::EnterWithCounters {
                                counter: c.clone(),
                                amount: compile_amount(a, None)?,
                            },
                            _ => ReplKind::Unsupported,
                        }
                    }
                    (None, true, []) => ReplKind::Prevent,
                    (None, false, [Effect::MoveZone { target, to, .. }]) if target.0 == "self" => {
                        ReplKind::InsteadMoveTo(*to)
                    }
                    _ => ReplKind::Unsupported,
                };
                prog.replacements.push(ReplProg {
                    event: r.event,
                    kind,
                    index,
                });
            }
            for e in effects {
                if let Effect::AddKeyword {
                    target: Some(t),
                    keyword,
                    ..
                } = e
                {
                    if t.0 == "attached" {
                        prog.attached_keywords.push(*keyword);
                    }
                }
                if let Effect::ModifyPT {
                    condition,
                    target: Some(t),
                    affected: None,
                    power,
                    toughness,
                    ..
                } = e
                {
                    if t.0 == "attached" {
                        prog.statics.push(StaticProg {
                            attached: true,
                            cond: condition
                                .as_ref()
                                .map(|c| compile_cond(c, None))
                                .transpose()?,
                            affected: Filter::default(),
                            power: compile_amount(power, None)?,
                            toughness: compile_amount(toughness, None)?,
                        });
                    }
                }
                if let Effect::ModifyPT {
                    condition,
                    affected: Some(f),
                    power,
                    toughness,
                    ..
                } = e
                {
                    prog.statics.push(StaticProg {
                        attached: false,
                        cond: condition
                            .as_ref()
                            .map(|c| compile_cond(c, None))
                            .transpose()?,
                        affected: f.clone(),
                        power: compile_amount(power, None)?,
                        toughness: compile_amount(toughness, None)?,
                    });
                }
            }
        }
        Ability::Keyword { keyword, value } => {
            prog.keywords.push(*keyword);
            match (keyword, value) {
                (Keyword::Equip, Some(v)) => prog.equip_cost = Some(v.clone()),
                (Keyword::Offspring, Some(v)) => prog.offspring_cost = Some(v.clone()),
                (Keyword::Enchant, Some(v)) => {
                    prog.enchant = Some(enchant_filter(v)?);
                    prog.spell_targets = vec![TargetSpec {
                        filter: enchant_filter(v)?,
                        min: 1,
                        max: 1,
                    }];
                }
                (Keyword::Prowess, _) => prog.triggers.push(prowess_trigger(index)?),
                _ => {}
            }
        }
        Ability::Activated { .. } => {}
    }
    Ok(())
}

/// «Enchant creature»: el valor es un tipo de carta en minúscula.
fn enchant_filter(v: &str) -> Result<Filter, String> {
    let tipo = format!("{}{}", v[..1].to_uppercase(), &v[1..]);
    serde_json::from_value(serde_json::json!({ "types": [tipo] }))
        .map_err(|e| format!("Enchant {v}: {e}"))
}

/// Prowess (702.108a) como datos: al lanzar un hechizo que no es criatura, +1/+1 hasta el final del turno.
fn prowess_trigger(index: usize) -> Result<TriggerProg, String> {
    let trigger: schema::Trigger = serde_json::from_value(serde_json::json!({
        "event": "Cast",
        "filter": {"not_types": ["Creature"], "controller": "You"}
    }))
    .map_err(|e| e.to_string())?;
    let efecto: Effect = serde_json::from_value(serde_json::json!({
        "do": "ModifyPT", "target": "self", "power": 1, "toughness": 1, "duration": "EndOfTurn"
    }))
    .map_err(|e| e.to_string())?;
    Ok(TriggerProg {
        trigger,
        cond: None,
        targets: vec![],
        program: compile_ops(&[efecto], None, 0)?,
        index,
    })
}

/// `prev`: índice del efecto previo (a lo que apunta `it`). `base`: índice del primero de la lista.
fn compile_ops(effects: &[Effect], prev: Option<usize>, base: usize) -> Result<Program, String> {
    let mut ops = Vec::new();
    let mut prev = prev;
    for (i, e) in effects.iter().enumerate() {
        ops.push(compile_effect(e, prev)?);
        // Solo los efectos de la lista de nivel superior guardan resultado (`base` = 0).
        if base == 0 {
            prev = Some(i);
        }
    }
    Ok(Arc::new(ops))
}

fn r(s: &Ref, prev: Option<usize>) -> Result<CRef, String> {
    CRef::parse(&s.0, prev)
}

fn compile_effect(e: &Effect, prev: Option<usize>) -> Result<Op, String> {
    let mut e = e.clone();
    let optional = effect_optional(&e);
    let cond = e
        .condition_mut()
        .take()
        .map(|c| compile_cond(&c, prev))
        .transpose()?;
    let kind = match e {
        Effect::If {
            test,
            then,
            otherwise,
            ..
        } => OpKind::If {
            cond: compile_cond(&test, prev)?,
            then: compile_ops(&then, prev, 1)?,
            otherwise: compile_ops(&otherwise, prev, 1)?,
        },
        Effect::ModifyPT {
            target,
            affected,
            power,
            toughness,
            duration,
            ..
        } => OpKind::Eff(Eff::ModifyPT {
            target: target.as_ref().map(|t| r(t, prev)).transpose()?,
            affected,
            power: compile_amount(&power, prev)?,
            toughness: compile_amount(&toughness, prev)?,
            duration,
        }),
        Effect::Destroy { target, .. } => OpKind::Eff(Eff::Destroy {
            target: r(&target, prev)?,
        }),
        Effect::AddKeyword {
            target,
            affected,
            keyword,
            duration,
            ..
        } => OpKind::Eff(Eff::AddKeyword {
            target: target.as_ref().map(|t| r(t, prev)).transpose()?,
            affected,
            keyword,
            duration,
        }),
        Effect::DealDamage {
            source,
            target,
            amount,
            ..
        } => OpKind::Eff(Eff::DealDamage {
            source: source
                .as_ref()
                .map(|s| r(s, prev))
                .transpose()?
                .unwrap_or(CRef::SelfRef),
            target: r(&target, prev)?,
            amount: compile_amount(&amount, prev)?,
        }),
        Effect::LookAtTop { player, count, .. } => OpKind::Eff(Eff::LookAtTop {
            player: r(&player, prev)?,
            count: compile_amount(&count, prev)?,
        }),
        Effect::MoveZone {
            target,
            to,
            tapped,
            position,
            ..
        } => OpKind::Eff(Eff::MoveZone {
            target: r(&target, prev)?,
            to,
            tapped,
            position,
        }),
        Effect::GrantPlay {
            player,
            target,
            duration,
            ..
        } => OpKind::Eff(Eff::GrantPlay {
            player: r(&player, prev)?,
            target: r(&target, prev)?,
            duration,
        }),
        otro => OpKind::Eff(Eff::Unsupported(
            format!("{otro:?}")
                .split(' ')
                .next()
                .unwrap_or("")
                .to_string(),
        )),
    };
    Ok(Op {
        optional,
        chooser: Chooser::Controller,
        cond,
        kind,
    })
}

fn effect_optional(e: &Effect) -> bool {
    // El campo `optional` está en todas las variantes; se lee por serialización.
    serde_json::to_value(e)
        .ok()
        .and_then(|v| v.get("optional").and_then(|o| o.as_bool()))
        .unwrap_or(false)
}

pub fn compile_amount(a: &Amount, prev: Option<usize>) -> Result<CAmount, String> {
    use schema::AmountExpr as E;
    Ok(match a {
        Amount::Fixed(n) => CAmount::Fixed(*n),
        Amount::Expr(E::Attribute { attribute, of }) => {
            CAmount::Attribute(*attribute, CRef::parse(&of.0, prev)?)
        }
        Amount::Expr(E::Count { filter }) => CAmount::Count(filter.clone()),
        Amount::Expr(E::Sum { attribute, filter }) => CAmount::Sum(*attribute, filter.clone()),
        Amount::Expr(_) => CAmount::Fixed(0),
    })
}

pub fn compile_cond(c: &Condition, prev: Option<usize>) -> Result<CCond, String> {
    Ok(match c {
        Condition::Compare { left, op, right } => CCond::Compare(
            compile_amount(left, prev)?,
            *op,
            compile_amount(right, prev)?,
        ),
        Condition::Matches { target, filter } => {
            CCond::Matches(CRef::parse(&target.0, prev)?, filter.clone())
        }
        Condition::Done => CCond::Done,
        Condition::Any { conditions } => CCond::Any(
            conditions
                .iter()
                .map(|c| compile_cond(c, prev))
                .collect::<Result<_, _>>()?,
        ),
        Condition::All { conditions } => CCond::All(
            conditions
                .iter()
                .map(|c| compile_cond(c, prev))
                .collect::<Result<_, _>>()?,
        ),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::events::Step;
    use crate::flow::{CardDb, Game};
    use crate::refs::CRef;

    fn cartas() -> std::path::PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../cards")
    }

    #[test]
    fn prepara_una_vez() {
        let lib = Arc::new(CardLib::load(&cartas()).unwrap());
        let antes = lib.compilations();
        assert_eq!(antes, 39);
        let partidas: Vec<Game> = (0..100)
            .map(|i| {
                Game::new(
                    i,
                    vec![vec!["Forest".into(); 3]; 2],
                    CardDb::from(lib.clone()),
                )
            })
            .collect();
        assert_eq!(lib.compilations(), antes, "crear partidas no compila");
        assert!(partidas.iter().all(|g| Arc::ptr_eq(g.lib(), &lib)));
        let _ = Step::Untap;
    }

    #[test]
    fn palabras_clave_expandidas() {
        let lib = CardLib::load(&cartas()).unwrap();
        let con_flying = lib
            .cards
            .values()
            .find(|c| c.keywords.contains(&Keyword::Flying))
            .expect("alguna carta vuela");
        assert!(con_flying
            .keyword_points
            .contains(&crate::registry::RulePoint::CanBlock));
    }

    #[test]
    fn it_a_indice() {
        assert_eq!(CRef::parse("it", Some(2)), Ok(CRef::Result(2)));
        assert_eq!(CRef::parse("it.rest", Some(0)), Ok(CRef::ResultRest(0)));
        assert_eq!(CRef::parse("target.1", None), Ok(CRef::Target(1)));
        assert_eq!(CRef::parse("e2.result", None), Ok(CRef::Result(1)));
        assert!(CRef::parse("it", None).is_err());
        let lib = CardLib::load(&cartas()).unwrap();
        let p = lib.prog("Alania's Pathmaker").unwrap();
        let prog = &p.triggers[0].program;
        assert!(matches!(
            &prog[1].kind,
            OpKind::Eff(Eff::GrantPlay {
                target: CRef::Result(0),
                ..
            })
        ));
        assert!(matches!(
            &prog[0].kind,
            OpKind::Eff(Eff::MoveZone {
                target: CRef::LibraryTop(_),
                ..
            })
        ));
    }
}
