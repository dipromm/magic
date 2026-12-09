//! Estructura de la partida: turnos, prioridad, pila, acciones basadas en estado y mulligan.
//! Una sola autoridad: `Game::apply` es la única entrada y una acción ilegal no cambia nada.

pub mod cards;
mod combat;
mod mulligan;
mod priority;
mod sba;
mod stack;
mod steps;

pub(crate) use stack::{zona, Item, Resolution};

pub use cards::{CardDb, CardInfo};

use crate::compile::{CardLib, CardProg};
use crate::events::{ObjectId, PlayerId, Step};
use crate::state::{GameState, Zone};
use crate::triggers::ContEffect;
use std::collections::BTreeMap;
use std::sync::Arc;

/// Acción rechazada; el estado queda intacto.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Illegal(pub String);

fn illegal<T>(m: impl Into<String>) -> Result<T, Illegal> {
    Err(Illegal(m.into()))
}

#[derive(Clone, Debug)]
pub enum Action {
    Keep,
    Mulligan,
    /// Sin `cards`, las últimas `count` cartas de la mano.
    PutOnBottom {
        count: usize,
        cards: Option<Vec<ObjectId>>,
    },
    PassPriority,
    CastSpell {
        spell: ObjectId,
        targets: Vec<ObjectId>,
        /// Valor de X (0 si el coste no tiene X).
        x: u32,
    },
    /// Juega una tierra de la mano (305.1): no usa la pila.
    PlayLand {
        card: ObjectId,
    },
    /// Habilidad de maná de un permanente (605). Sin `color`, el primero de la habilidad.
    ActivateMana {
        source: ObjectId,
        color: Option<crate::mana::Color>,
    },
    /// `(atacante, jugador atacado)`; sin atacado, el único rival vivo.
    DeclareAttackers {
        attackers: Vec<(ObjectId, Option<PlayerId>)>,
    },
    /// `(bloqueador, atacante)`.
    DeclareBlockers {
        blockers: Vec<(ObjectId, ObjectId)>,
    },
    Discard {
        cards: Vec<ObjectId>,
    },
    /// Respuesta a un «puedes» (`optional`).
    Choose {
        yes: bool,
    },
}

/// Qué se le pide a un jugador.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Decision {
    Mulligan,
    PutOnBottom { count: usize },
    Priority,
    Discard { count: usize },
    DeclareAttackers,
    DeclareBlockers,
    Choose,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Wait {
    Setup,
    Mulligan,
    Priority(PlayerId),
    Attackers,
    Blockers(Vec<PlayerId>),
    Discard(usize),
    Choose(PlayerId),
    Over,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Mull {
    Deciding(usize),
    Bottom(usize),
    Kept,
}

#[derive(Clone, Debug)]
pub struct Game {
    pub(crate) state: GameState,
    pub(crate) cards: CardDb,
    pub(crate) max_hand: usize,
    pub(crate) wait: Wait,
    pub(crate) mull: Vec<Mull>,
    pub(crate) active: PlayerId,
    pub(crate) step: Step,
    pub(crate) turn: u32,
    /// La partida arrancó desde 103 (si no, empieza en un paso dado).
    pub(crate) opening: bool,
    pub(crate) passes: usize,
    /// Alguna acción basada en estado se aplicó en la última pasada (514.3a).
    pub(crate) sba_acted: bool,
    /// `(atacante, jugador atacado)`.
    pub(crate) attackers: Vec<(ObjectId, PlayerId)>,
    /// `(bloqueador, atacante)`.
    pub(crate) blocks: Vec<(ObjectId, ObjectId)>,
    /// Turno en que entró cada permanente (mal de invocación, 302.6).
    pub(crate) entered: BTreeMap<ObjectId, u32>,
    pub(crate) start: Option<(PlayerId, Step)>,
    pub(crate) begun: bool,
    /// Pila: hechizos y habilidades, el tope al final.
    pub(crate) stack: Vec<Item>,
    pub(crate) effects: Vec<ContEffect>,
    pub(crate) next_effect: u64,
    /// Aura o equipo -> objeto al que está unido.
    pub(crate) attachments: BTreeMap<ObjectId, ObjectId>,
    /// Primer evento del registro que aún no se ha mirado en busca de disparos.
    pub(crate) log_cursor: usize,
    pub(crate) resolving: Option<Resolution>,
    /// Reemplazos aplicados, en orden (`replacement`).
    pub(crate) replacements_applied: Vec<crate::replacement::Applied>,
    /// Turno en que el jugador activo jugó su tierra (305.2).
    pub(crate) land_played: Option<u32>,
}

impl Game {
    fn build(seed: u64, libraries: Vec<Vec<String>>, cards: CardDb) -> Self {
        let n = libraries.len();
        let mut state = GameState::new(seed, libraries);
        state.set_static_cards(cards.lib().static_cards());
        Game {
            state,
            cards,
            max_hand: 7,
            wait: Wait::Setup,
            mull: vec![Mull::Deciding(0); n],
            active: 0,
            step: Step::Untap,
            turn: 1,
            opening: false,
            passes: 0,
            sba_acted: false,
            attackers: Vec::new(),
            blocks: Vec::new(),
            entered: BTreeMap::new(),
            start: None,
            begun: false,
            stack: Vec::new(),
            effects: Vec::new(),
            next_effect: 1_000_000_000,
            attachments: BTreeMap::new(),
            log_cursor: 0,
            resolving: None,
            replacements_applied: Vec::new(),
            land_played: None,
        }
    }

    /// Partida desde el principio (103): se baraja, se roban siete y se decide el mulligan.
    pub fn new(seed: u64, libraries: Vec<Vec<String>>, cards: CardDb) -> Self {
        let mut g = Self::build(seed, libraries, cards);
        g.opening = true;
        g
    }

    /// Partida que empieza en un paso, con ese jugador activo y sin robar la mano.
    pub fn at_step(
        seed: u64,
        libraries: Vec<Vec<String>>,
        cards: CardDb,
        active: PlayerId,
        step: Step,
    ) -> Self {
        let mut g = Self::build(seed, libraries, cards);
        g.start = Some((active, step));
        g.turn = 2;
        g
    }

    /// Solo para montar la partida antes de `begin` (sin evento; no es parte de la API de juego).
    #[doc(hidden)]
    pub fn place(&mut self, player: PlayerId, card: &str, zone: Zone) -> ObjectId {
        assert!(!self.begun, "place solo vale antes de begin");
        self.state.place(player, card, zone)
    }

    /// Solo para montar la partida antes de `begin` (sin evento; no es parte de la API de juego).
    #[doc(hidden)]
    pub fn set_life(&mut self, player: PlayerId, life: i32) {
        assert!(!self.begun, "set_life solo vale antes de begin");
        self.state.set_life(player, life);
    }

    /// Solo para tests: pone un permanente en el campo con la partida en marcha.
    #[cfg(test)]
    pub(crate) fn place_for_test(&mut self, player: PlayerId, card: &str) -> ObjectId {
        self.state.place(player, card, Zone::Battlefield)
    }

    pub fn set_max_hand(&mut self, n: usize) {
        self.max_hand = n;
    }

    /// Arranca la partida: 103 o el paso pedido.
    pub fn begin(&mut self) {
        assert!(!self.begun, "begin solo se llama una vez");
        self.begun = true;
        match self.start {
            Some((active, step)) => {
                self.active = active;
                self.enter(step, false);
            }
            None => self.open_game(),
        }
    }

    pub fn state(&self) -> &GameState {
        &self.state
    }

    pub fn active(&self) -> PlayerId {
        self.active
    }

    pub fn step(&self) -> Step {
        self.step
    }

    /// Resumen del estado y del flujo (quién decide, pila de combate, turno...).
    pub fn digest(&self) -> u64 {
        let flujo = format!(
            "{:?}",
            (
                &self.wait,
                &self.mull,
                self.active,
                self.step,
                self.turn,
                self.passes,
                &self.attackers,
                &self.blocks,
                &self.entered,
                self.stack.len(),
                (
                    self.effects.len(),
                    self.replacements_applied.len(),
                    self.land_played
                )
            )
        );
        self.state.digest_with(&flujo)
    }

    /// Quién decide y qué. Vacío si la partida terminó.
    pub fn pending(&self) -> Vec<(PlayerId, Decision)> {
        match &self.wait {
            Wait::Setup | Wait::Over => vec![],
            Wait::Mulligan => self.pending_mulligan(),
            Wait::Priority(p) => vec![(*p, Decision::Priority)],
            Wait::Attackers => vec![(self.active, Decision::DeclareAttackers)],
            Wait::Blockers(l) => l.iter().map(|p| (*p, Decision::DeclareBlockers)).collect(),
            Wait::Discard(n) => vec![(self.active, Decision::Discard { count: *n })],
            Wait::Choose(p) => vec![(*p, Decision::Choose)],
        }
    }

    pub fn apply(&mut self, player: PlayerId, action: Action) -> Result<(), Illegal> {
        if !self.begun {
            return illegal("la partida no ha empezado");
        }
        if self.wait == Wait::Over {
            return illegal("la partida ha terminado");
        }
        if player >= self.state.players() || self.state.has_lost(player) {
            return illegal(format!("el jugador {player} no está en la partida"));
        }
        match action {
            Action::Keep | Action::Mulligan | Action::PutOnBottom { .. } => {
                self.mulligan_action(player, action)
            }
            Action::PassPriority => self.pass_priority(player),
            Action::PlayLand { card } => self.play_land(player, card),
            Action::CastSpell { spell, targets, x } => self.cast(player, spell, targets, x),
            Action::ActivateMana { source, color } => self.activate_mana(player, source, color),
            Action::DeclareAttackers { attackers } => self.declare_attackers(player, attackers),
            Action::DeclareBlockers { blockers } => self.declare_blockers(player, blockers),
            Action::Discard { cards } => self.discard(player, cards),
            Action::Choose { yes } => self.choose(player, yes),
        }
    }

    /// Siguiente jugador vivo en orden de turno.
    fn next_alive(&self, p: PlayerId) -> PlayerId {
        let n = self.state.players();
        (1..=n)
            .map(|i| (p + i) % n)
            .find(|q| !self.state.has_lost(*q))
            .unwrap_or(p)
    }

    fn alive(&self) -> usize {
        (0..self.state.players())
            .filter(|p| !self.state.has_lost(*p))
            .count()
    }

    pub(crate) fn state_mut(&mut self) -> &mut GameState {
        &mut self.state
    }

    pub(crate) fn info(&self, id: ObjectId) -> Option<CardInfo> {
        self.cards.info(&self.state.object(id)?.card)
    }

    pub(crate) fn prog(&self, id: ObjectId) -> Option<Arc<CardProg>> {
        self.cards.lib().prog(&self.state.object(id)?.card)
    }

    /// La biblioteca de cartas compartida por las partidas.
    pub fn lib(&self) -> &Arc<CardLib> {
        self.cards.lib()
    }
}
