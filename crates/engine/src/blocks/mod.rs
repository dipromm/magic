//! Registro de bloques. `build.rs` genera los `mod` y la lista a partir de los
//! ficheros de esta carpeta: añadir un bloque es añadir un fichero.

use crate::block_api::{meta, BlockMeta};
use std::sync::OnceLock;

include!(concat!(env!("OUT_DIR"), "/blocks_registry.rs"));

/// Todos los bloques registrados, ordenados por fichero.
pub fn all() -> &'static [BlockMeta] {
    static ALL: OnceLock<Vec<BlockMeta>> = OnceLock::new();
    ALL.get_or_init(build_all)
}
