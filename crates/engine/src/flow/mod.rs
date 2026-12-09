//! Estructura de la partida: turnos, prioridad, pila, acciones basadas en estado y mulligan.
//! Una sola autoridad: `Game::apply` es la única entrada y una acción ilegal no cambia nada.

pub mod cards;
mod combat;
mod mulligan;
mod priority;
mod sba;
mod stack;
mod steps;

pub use cards::{CardDb, CardInfo};

use crate::events::{ObjectId, PlayerId, Step};
use crate::state::{GameState, Zone};
use std::collections::BTreeMap;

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
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Wait {
    Setup,
    Mulligan,
    Priority(PlayerId),
    Attackers,
    Blockers(Vec<PlayerId>),
    Discard(usize),
    Over,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Mull {
    Deciding(usize),
    Bottom(usize),
    Kept,
}

#[derive(Clone, Debug)]
pub struct Game {
    state: GameState,
    cards: CardDb,
    max_hand: usize,
    wait: Wait,
    mull: Vec<Mull>,
    active: PlayerId,
    step: Step,
    turn: u32,
    /// La partida arrancó desde 103 (si no, empieza en un paso dado).
    opening: bool,
    passes: usize,
    /// Alguna acción basada en estado se aplicó en la última pasada (514.3a).
    sba_acted: bool,
    /// `(atacante, jugador atacado)`.
    attackers: Vec<(ObjectId, PlayerId)>,
    /// `(bloqueador, atacante)`.
    blocks: Vec<(ObjectId, ObjectId)>,
    /// Turno en que entró cada permanente (mal de invocación, 302.6).
    entered: BTreeMap<ObjectId, u32>,
    start: Option<(PlayerId, Step)>,
    begun: bool,
}

impl Game {
    fn build(seed: u64, libraries: Vec<Vec<String>>, cards: CardDb) -> Self {
        let n = libraries.len();
        Game {
            state: GameState::new(seed, libraries),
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
                &self.entered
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
            Action::CastSpell { spell, targets, x } => self.cast(player, spell, targets, x),
            Action::ActivateMana { source, color } => self.activate_mana(player, source, color),
            Action::DeclareAttackers { attackers } => self.declare_attackers(player, attackers),
            Action::DeclareBlockers { blockers } => self.declare_blockers(player, blockers),
            Action::Discard { cards } => self.discard(player, cards),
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
}
