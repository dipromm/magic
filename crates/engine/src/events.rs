//! Eventos del motor. Nombres y campos según `spec/events.yaml`.

use crate::state::Zone;
use serde::Serialize;

/// Identidad de un objeto (por encarnación, 400.7).
pub type ObjectId = u64;
/// Índice de jugador.
pub type PlayerId = usize;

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
    },
    /// Una biblioteca se reordena (701.22).
    LibraryReordered { player: PlayerId, reason: String },
}
