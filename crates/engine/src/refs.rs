//! Referencias, cantidades y condiciones compiladas, y su resolución contra el estado.
//! Una referencia a un objeto que ya no existe se resuelve a nada (400.7).

use crate::events::{ObjectId, PlayerId};
use crate::flow::Game;
use crate::schema::{Attribute, CardType, Controller, Filter, Op, Zone as SZone};
use crate::state::Zone;

/// Referencia con nombre ya compilada.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CRef {
    SelfRef,
    You,
    Opponent,
    EachOpponent,
    /// `target.N` (también `tN`).
    Target(usize),
    /// Resultado del efecto de índice N (`it`, `eN.result`).
    Result(usize),
    /// Resultado menos su primer objeto (`it.rest`).
    ResultRest(usize),
    EventObject,
    Attached,
    /// El objeto actual de un `for_each`.
    Each,
    /// Tope de la biblioteca del jugador referido (`you.library.top`).
    LibraryTop(Box<CRef>),
}

impl CRef {
    /// `prev`: índice del efecto previo, al que apunta `it`.
    pub fn parse(s: &str, prev: Option<usize>) -> Result<CRef, String> {
        let it = || prev.ok_or_else(|| format!("`{s}` sin efecto previo"));
        let num = |x: &str| {
            x.parse::<usize>()
                .map_err(|_| format!("referencia inválida: {s}"))
        };
        Ok(match s {
            "self" => CRef::SelfRef,
            "you" => CRef::You,
            "opponent" => CRef::Opponent,
            "each_opponent" => CRef::EachOpponent,
            "it" => CRef::Result(it()?),
            "it.rest" => CRef::ResultRest(it()?),
            "event.object" => CRef::EventObject,
            "attached" => CRef::Attached,
            "each" => CRef::Each,
            _ => {
                if let Some(n) = s.strip_prefix("target.") {
                    CRef::Target(num(n)?)
                } else if let Some(n) = s.strip_prefix('t').filter(|n| n.parse::<usize>().is_ok()) {
                    CRef::Target(num(n)?.saturating_sub(1))
                } else if let Some(n) = s.strip_prefix('e').and_then(|n| n.strip_suffix(".result"))
                {
                    CRef::Result(num(n)?.saturating_sub(1))
                } else if let Some(p) = s.strip_suffix(".library.top") {
                    CRef::LibraryTop(Box::new(CRef::parse(p, prev)?))
                } else {
                    return Err(format!("referencia desconocida: {s}"));
                }
            }
        })
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum CAmount {
    Fixed(i64),
    Attribute(Attribute, CRef),
    Count(Filter),
    Sum(Attribute, Filter),
}

#[derive(Clone, Debug, PartialEq)]
pub enum CCond {
    Compare(CAmount, Op, CAmount),
    Matches(CRef, Filter),
    Done,
    Any(Vec<CCond>),
    All(Vec<CCond>),
}

/// Valor al que apunta una referencia.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Val {
    Obj(ObjectId),
    Player(PlayerId),
}

/// Contexto de una habilidad al resolverse o dispararse.
#[derive(Clone, Copy, Debug)]
pub struct Ctx<'a> {
    pub controller: PlayerId,
    pub source: ObjectId,
    pub targets: &'a [ObjectId],
    pub results: &'a [Vec<ObjectId>],
    pub event_object: Option<ObjectId>,
    pub each: Option<ObjectId>,
    /// El último efecto optativo se llevó a cabo.
    pub done: bool,
}

fn zona(z: SZone) -> Option<Zone> {
    Some(match z {
        SZone::Battlefield => Zone::Battlefield,
        SZone::Exile => Zone::Exile,
        SZone::Graveyard => Zone::Graveyard,
        SZone::Hand => Zone::Hand,
        SZone::Library => Zone::Library,
        SZone::Stack => Zone::Stack,
        SZone::Command => return None,
    })
}

impl Game {
    pub(crate) fn opponents(&self, p: PlayerId) -> Vec<PlayerId> {
        (0..self.state.players())
            .filter(|q| *q != p && !self.state.has_lost(*q))
            .collect()
    }

    pub fn resolve_ref(&self, r: &CRef, c: &Ctx) -> Vec<Val> {
        let objs = |v: Vec<ObjectId>| -> Vec<Val> {
            v.into_iter()
                .filter(|o| self.state.exists(*o))
                .map(Val::Obj)
                .collect()
        };
        match r {
            CRef::SelfRef => objs(vec![c.source]),
            CRef::You => vec![Val::Player(c.controller)],
            CRef::Opponent => self
                .opponents(c.controller)
                .first()
                .map(|p| vec![Val::Player(*p)])
                .unwrap_or_default(),
            CRef::EachOpponent => self
                .opponents(c.controller)
                .into_iter()
                .map(Val::Player)
                .collect(),
            CRef::Target(n) => objs(c.targets.get(*n).copied().into_iter().collect()),
            CRef::Result(i) => objs(c.results.get(*i).cloned().unwrap_or_default()),
            CRef::ResultRest(i) => objs(
                c.results
                    .get(*i)
                    .map(|v| v.iter().skip(1).copied().collect())
                    .unwrap_or_default(),
            ),
            CRef::EventObject => objs(c.event_object.into_iter().collect()),
            CRef::Attached => objs(
                self.attachments
                    .get(&c.source)
                    .copied()
                    .into_iter()
                    .collect(),
            ),
            CRef::Each => objs(c.each.into_iter().collect()),
            CRef::LibraryTop(inner) => self
                .resolve_ref(inner, c)
                .into_iter()
                .filter_map(|v| match v {
                    Val::Player(p) => self.state.library(p).first().copied().map(Val::Obj),
                    Val::Obj(_) => None,
                })
                .collect(),
        }
    }

    pub fn ref_obj(&self, r: &CRef, c: &Ctx) -> Option<ObjectId> {
        self.resolve_ref(r, c).into_iter().find_map(|v| match v {
            Val::Obj(o) => Some(o),
            Val::Player(_) => None,
        })
    }

    pub fn ref_player(&self, r: &CRef, c: &Ctx) -> Option<PlayerId> {
        self.resolve_ref(r, c).into_iter().find_map(|v| match v {
            Val::Player(p) => Some(p),
            Val::Obj(_) => None,
        })
    }

    /// ¿Cumple el objeto el filtro, visto desde `controller` y con `source` como «self»?
    pub fn matches_filter(
        &self,
        id: ObjectId,
        f: &Filter,
        controller: PlayerId,
        source: ObjectId,
    ) -> bool {
        let Some(o) = self.state.object(id) else {
            return false;
        };
        let want = f.zone.map_or(Some(Zone::Battlefield), zona);
        if want != Some(o.zone) {
            return false;
        }
        let Some(info) = self.info(id) else {
            return false;
        };
        let mut ok = (f.types.is_empty() || f.types.iter().any(|t| info.types.contains(t)))
            && !f
                .not_types
                .iter()
                .any(|t: &CardType| info.types.contains(t))
            && match f.controller {
                None => true,
                Some(Controller::You) => o.owner == controller,
                Some(Controller::Opponent) => o.owner != controller,
            }
            && !(f.other && id == source)
            && f.power_min
                .is_none_or(|m| self.power(id).is_some_and(|p| p >= m))
            && f.toughness_min
                .is_none_or(|m| self.toughness(id).is_some_and(|t| t >= m))
            && (!f.entered_this_turn || self.entered.get(&id) == Some(&self.turn))
            && f.counter
                .as_ref()
                .is_none_or(|c| self.state.counter_count(id, c) > 0)
            && (f.without_keywords.is_empty()
                || self
                    .characteristics(id)
                    .is_some_and(|c| !f.without_keywords.iter().any(|k| c.keywords.contains(k))));
        if ok && !f.any_of.is_empty() {
            ok = f
                .any_of
                .iter()
                .any(|g| self.matches_filter(id, g, controller, source));
        }
        ok
    }

    /// Objetos de todas las zonas posibles que cumplen el filtro (por orden de id).
    pub fn filter_objects(
        &self,
        f: &Filter,
        controller: PlayerId,
        source: ObjectId,
    ) -> Vec<ObjectId> {
        let z = f.zone.map_or(Some(Zone::Battlefield), zona);
        let Some(z) = z else { return vec![] };
        let mut v: Vec<ObjectId> = (0..self.state.players())
            .flat_map(|p| self.state.zone(z, Some(p)).to_vec())
            .collect();
        v.sort_unstable();
        v.dedup();
        v.into_iter()
            .filter(|id| self.matches_filter(*id, f, controller, source))
            .collect()
    }

    fn attribute(&self, a: Attribute, id: ObjectId) -> Option<i64> {
        match a {
            Attribute::Power => self.power(id).map(i64::from),
            Attribute::Toughness => self.toughness(id).map(i64::from),
            Attribute::ManaValue => None,
        }
    }

    pub fn amount(&self, a: &CAmount, c: &Ctx) -> Option<i64> {
        match a {
            CAmount::Fixed(n) => Some(*n),
            CAmount::Attribute(at, r) => self.attribute(*at, self.ref_obj(r, c)?),
            CAmount::Count(f) => Some(self.filter_objects(f, c.controller, c.source).len() as i64),
            CAmount::Sum(at, f) => Some(
                self.filter_objects(f, c.controller, c.source)
                    .into_iter()
                    .filter_map(|o| self.attribute(*at, o))
                    .sum(),
            ),
        }
    }

    pub fn cond(&self, k: &CCond, c: &Ctx) -> bool {
        match k {
            CCond::Compare(l, op, r) => match (self.amount(l, c), self.amount(r, c)) {
                (Some(l), Some(r)) => match op {
                    Op::Eq => l == r,
                    Op::Ne => l != r,
                    Op::Gt => l > r,
                    Op::Ge => l >= r,
                    Op::Lt => l < r,
                    Op::Le => l <= r,
                },
                _ => false,
            },
            CCond::Matches(r, f) => self.ref_obj(r, c).is_some_and(|o| {
                self.matches_filter(
                    o,
                    &Filter {
                        zone: f.zone.or(self.zone_of(o)),
                        ..f.clone()
                    },
                    c.controller,
                    c.source,
                )
            }),
            CCond::Done => c.done,
            CCond::Any(v) => v.iter().any(|k| self.cond(k, c)),
            CCond::All(v) => v.iter().all(|k| self.cond(k, c)),
        }
    }

    /// Zona actual de un objeto en el vocabulario del esquema (para `Matches` sin zona).
    fn zone_of(&self, o: ObjectId) -> Option<SZone> {
        Some(match self.state.object(o)?.zone {
            Zone::Battlefield => SZone::Battlefield,
            Zone::Exile => SZone::Exile,
            Zone::Graveyard => SZone::Graveyard,
            Zone::Hand => SZone::Hand,
            Zone::Library => SZone::Library,
            Zone::Stack => SZone::Stack,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::events::Step;
    use crate::flow::CardDb;

    fn ctx<'a>(src: ObjectId, targets: &'a [ObjectId], results: &'a [Vec<ObjectId>]) -> Ctx<'a> {
        Ctx {
            controller: 0,
            source: src,
            targets,
            results,
            event_object: Some(src),
            each: Some(src),
            done: false,
        }
    }

    #[test]
    fn resuelve_cada_referencia() {
        let mut g = Game::at_step(
            1,
            vec![vec![], vec![], vec![]],
            CardDb::new(),
            0,
            Step::PrecombatMain,
        );
        let a = g.place(0, "x", Zone::Battlefield);
        let b = g.place(1, "x", Zone::Battlefield);
        let top = g.place(0, "x", Zone::Library);
        g.begin();
        let res = vec![vec![a, b]];
        let tg = [b];
        let c = ctx(a, &tg, &res);
        let p = |s: &str| CRef::parse(s, Some(0)).unwrap();
        assert_eq!(g.resolve_ref(&p("self"), &c), vec![Val::Obj(a)]);
        assert_eq!(g.resolve_ref(&p("you"), &c), vec![Val::Player(0)]);
        assert_eq!(g.resolve_ref(&p("opponent"), &c), vec![Val::Player(1)]);
        assert_eq!(
            g.resolve_ref(&p("each_opponent"), &c),
            vec![Val::Player(1), Val::Player(2)]
        );
        assert_eq!(g.resolve_ref(&p("target.0"), &c), vec![Val::Obj(b)]);
        assert_eq!(g.resolve_ref(&p("target.3"), &c), vec![]);
        assert_eq!(g.resolve_ref(&p("it"), &c), vec![Val::Obj(a), Val::Obj(b)]);
        assert_eq!(g.resolve_ref(&p("it.rest"), &c), vec![Val::Obj(b)]);
        assert_eq!(g.resolve_ref(&p("event.object"), &c), vec![Val::Obj(a)]);
        assert_eq!(g.resolve_ref(&p("each"), &c), vec![Val::Obj(a)]);
        assert_eq!(
            g.resolve_ref(&p("you.library.top"), &c),
            vec![Val::Obj(top)]
        );
        assert_eq!(g.resolve_ref(&p("attached"), &c), vec![]);
        g.attachments.insert(a, b);
        assert_eq!(g.resolve_ref(&p("attached"), &c), vec![Val::Obj(b)]);
        // Referencia muerta (400.7): el objeto ya no existe con ese id.
        let tm = [999];
        let muerto = ctx(999, &tm, &[]);
        assert_eq!(g.resolve_ref(&p("self"), &muerto), vec![]);
        assert_eq!(g.resolve_ref(&p("target.0"), &muerto), vec![]);
    }
}
