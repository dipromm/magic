//! Eventos del motor. Nombres y campos según `spec/events.yaml`.

use crate::state::Zone;
use serde::Serialize;

/// Identidad de un objeto (por encarnación, 400.7).
pub type ObjectId = u64;
/// Índice de jugador.
pub type PlayerId = usize;

/// Pasos del turno (500.1), en orden.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub enum Step {
    Untap,
    Upkeep,
    Draw,
    PrecombatMain,
    BeginCombat,
    DeclareAttackers,
    DeclareBlockers,
    CombatDamage,
    EndCombat,
    PostcombatMain,
    End,
    Cleanup,
}

/// Destino de un daño: un jugador o un objeto. Se serializa como número.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(untagged)]
pub enum DamageTarget {
    Player(PlayerId),
    Object(ObjectId),
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub enum Event {
    /// Un objeto cambia de zona; llega como objeto nuevo (400.7).
    ZoneChange {
        object: ObjectId,
        new_object: ObjectId,
        owner: PlayerId,
        #[serde(skip_serializing_if = "Option::is_none")]
        from: Option<Zone>,
        to: Zone,
        /// Entra girado (un reemplazo, 614.1c).
        #[serde(skip_serializing_if = "std::ops::Not::not")]
        tapped: bool,
    },
    /// Una biblioteca se reordena (701.22).
    LibraryReordered { player: PlayerId, reason: String },
    /// Empieza un paso del turno.
    StepBegins { step: Step, active_player: PlayerId },
    /// Un jugador pasa la prioridad (117.3d).
    PriorityPassed { player: PlayerId },
    /// Un jugador lanza un hechizo; `spell` es el objeto en la pila.
    SpellCast {
        player: PlayerId,
        spell: ObjectId,
        #[serde(skip_serializing_if = "Vec::is_empty")]
        targets: Vec<ObjectId>,
    },
    /// Una habilidad disparada se pone en la pila (603.3).
    TriggerPut {
        controller: PlayerId,
        source: ObjectId,
        ability: String,
        #[serde(skip_serializing_if = "Vec::is_empty")]
        targets: Vec<ObjectId>,
    },
    /// El objeto del tope de la pila se resuelve (608.2).
    Resolved { object: ObjectId, countered: bool },
    /// Un jugador roba una carta (121.1).
    CardDrawn {
        player: PlayerId,
        #[serde(skip_serializing_if = "Option::is_none")]
        card: Option<ObjectId>,
    },
    /// Se hace daño a una criatura o a un jugador (120.3).
    DamageDealt {
        source: ObjectId,
        target: DamageTarget,
        amount: i32,
        combat: bool,
    },
    /// Se quita el daño marcado en la fase de limpieza (514.2).
    DamageRemoved { object: ObjectId },
    /// Una criatura es declarada atacante (508.1).
    AttackerDeclared {
        attacker: ObjectId,
        controller: PlayerId,
        attacked: PlayerId,
    },
    /// Una criatura es declarada bloqueadora (509.1).
    BlockerDeclared {
        blocker: ObjectId,
        attacker: ObjectId,
        controller: PlayerId,
    },
    /// Cambia el total de vida de un jugador (119.3).
    LifeChanged {
        player: PlayerId,
        delta: i32,
        new_total: i32,
    },
    /// Un jugador gira un permanente (701.26).
    Tapped { object: ObjectId },
    /// Un permanente se endereza (502.3).
    Untapped { object: ObjectId },
    /// Se añade maná a la reserva (106.4); `mana` como `{G}`.
    ManaAdded {
        player: PlayerId,
        mana: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        source: Option<ObjectId>,
    },
    /// Se gasta maná para pagar un coste (601.2h).
    ManaSpent { player: PlayerId, mana: String },
    /// La reserva se vacía al acabar un paso (106.4).
    ManaEmptied { player: PlayerId, mana: String },
    /// Se ponen contadores en un objeto o jugador (122.1).
    CounterAdded {
        target: DamageTarget,
        counter: String,
        amount: i32,
    },
    /// Se crea una ficha (111.1).
    TokenCreated {
        object: ObjectId,
        controller: PlayerId,
        #[serde(skip_serializing_if = "Option::is_none")]
        copy_of: Option<ObjectId>,
    },
    /// Un jugador activa una habilidad (602.2).
    AbilityActivated {
        player: PlayerId,
        source: ObjectId,
        ability: String,
        #[serde(skip_serializing_if = "Vec::is_empty")]
        targets: Vec<ObjectId>,
    },
    /// Un Aura o Equipo se une a un objeto (701.3).
    Attached { attachment: ObjectId, to: ObjectId },
    /// Se revelan o miran cartas; `to_players` dice quién las ve (701.20).
    Revealed {
        player: PlayerId,
        cards: Vec<ObjectId>,
        to_players: Vec<PlayerId>,
    },
    /// Empieza un efecto continuo o con duración (611.1).
    ContinuousEffectStarted {
        effect: ObjectId,
        #[serde(skip_serializing_if = "Option::is_none")]
        source: Option<ObjectId>,
        #[serde(skip_serializing_if = "Vec::is_empty")]
        affected: Vec<ObjectId>,
        #[serde(skip_serializing_if = "Option::is_none")]
        duration: Option<String>,
    },
    /// Un jugador pierde la partida; sus objetos salen de ella (800.4a).
    PlayerLost { player: PlayerId, reason: String },
    /// La partida termina (104.1).
    GameOver {
        #[serde(skip_serializing_if = "Option::is_none")]
        winner: Option<PlayerId>,
    },
}
