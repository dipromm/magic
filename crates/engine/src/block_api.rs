//! API de los bloques: leer el estado y proponer eventos, nunca escribir.
//!
//! El bloque recibe `&GameState` (sin mutabilidad interior) y una cola de eventos
//! propuestos. Solo el motor aplica los eventos.
//!
//! Un bloque no puede llamar a un método que muta el estado:
//!
//! ```compile_fail
//! use engine::block_api::BlockCtx;
//! fn run(ctx: &mut BlockCtx) {
//!     ctx.state().shuffle_library(0);
//! }
//! ```
//!
//! El mismo bloque, proponiendo un evento, sí compila (así el fallo de arriba
//! es solo por la escritura):
//!
//! ```
//! use engine::block_api::BlockCtx;
//! use engine::events::Event;
//! fn run(ctx: &mut BlockCtx) {
//!     let _ = ctx.state().life(0);
//!     ctx.propose(Event::Tapped { object: 1 });
//! }
//! ```

use crate::events::{Event, ObjectId};
use crate::state::GameState;

/// Capa de un efecto continuo (613.1).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Layer {
    /// 613.1f: cambios de habilidades.
    L6,
    /// 613.4b: fija fuerza/resistencia.
    L7b,
    /// 613.4c: modifica fuerza/resistencia.
    L7c,
}

/// Lo que un bloque ve y puede hacer al ejecutarse.
pub struct BlockCtx<'a> {
    state: &'a GameState,
    source: Option<ObjectId>,
    proposed: Vec<Event>,
    ids_used: u64,
}

impl<'a> BlockCtx<'a> {
    pub fn new(state: &'a GameState, source: Option<ObjectId>) -> Self {
        BlockCtx {
            state,
            source,
            proposed: Vec::new(),
            ids_used: 0,
        }
    }

    /// Estado, solo lectura.
    pub fn state(&self) -> &GameState {
        self.state
    }

    /// Objeto que origina el efecto, si lo hay.
    pub fn source(&self) -> Option<ObjectId> {
        self.source
    }

    /// Propone un evento; el motor decide si lo aplica.
    pub fn propose(&mut self, e: Event) {
        self.proposed.push(e);
    }

    /// Id que tendrá un objeto nuevo creado por este bloque (el siguiente libre).
    pub fn fresh_id(&mut self) -> ObjectId {
        let id = self.state.next_object_id() + self.ids_used;
        self.ids_used += 1;
        id
    }

    /// Eventos propuestos, en orden. Lo consume el motor.
    pub fn into_events(self) -> Vec<Event> {
        self.proposed
    }
}

/// Un bloque: nombre, versión, parámetros, eventos que emite y capa.
pub trait Block {
    /// Nombre PascalCase, igual que la variante de `schema::Effect`.
    const NAME: &'static str;
    const VERSION: u32;
    /// Parámetros ya resueltos (ids y números); resolver referencias es del intérprete.
    type Params;
    /// Nombres de evento de `spec/events.yaml` que puede proponer.
    const EMITS: &'static [&'static str];
    /// Es un efecto continuo (611).
    const CONTINUOUS: bool = false;
    /// Capa de la regla 613, si la tiene.
    const LAYER: Option<Layer> = None;

    fn run(params: &Self::Params, ctx: &mut BlockCtx);
}

/// Descripción de un bloque registrado.
#[derive(Clone, Debug)]
pub struct BlockMeta {
    pub name: &'static str,
    pub version: u32,
    pub params: &'static str,
    pub emits: &'static [&'static str],
    pub continuous: bool,
    pub layer: Option<Layer>,
}

pub fn meta<B: Block>() -> BlockMeta {
    BlockMeta {
        name: B::NAME,
        version: B::VERSION,
        params: std::any::type_name::<B::Params>(),
        emits: B::EMITS,
        continuous: B::CONTINUOUS,
        layer: B::LAYER,
    }
}

/// Parámetros comunes de los efectos continuos, ya resueltos.
#[derive(Clone, Debug, Default)]
pub struct Continuous {
    /// Id del efecto (lo asigna el motor).
    pub effect: ObjectId,
    pub affected: Vec<ObjectId>,
    pub duration: Option<String>,
}

/// Propone `ContinuousEffectStarted` con los datos comunes.
pub fn start_continuous(ctx: &mut BlockCtx, c: &Continuous) {
    let source = ctx.source();
    ctx.propose(Event::ContinuousEffectStarted {
        effect: c.effect,
        source,
        affected: c.affected.clone(),
        duration: c.duration.clone(),
    });
}

/// Ayudas para los tests de cada bloque.
#[cfg(test)]
pub(crate) mod testing {
    use super::*;

    /// Dos jugadores con 5 cartas cada uno (ids 1..=5 y 6..=10), semilla fija.
    pub fn estado() -> GameState {
        let lib = |j: usize| (0..5).map(|i| format!("C{j}-{i}")).collect();
        GameState::new(42, vec![lib(0), lib(1)])
    }

    /// Ejecuta el bloque y comprueba que el estado no cambia (solo propone).
    pub fn ejecutar<B: Block>(g: &GameState, p: &B::Params) -> Vec<Event> {
        let antes = g.digest();
        let mut ctx = BlockCtx::new(g, Some(1));
        B::run(p, &mut ctx);
        let ev = ctx.into_events();
        assert_eq!(g.digest(), antes, "el bloque modificó el estado");
        ev
    }
}
