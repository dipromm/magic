//! Núcleo del motor (sin dependencias de Python).

pub mod block_api;
pub mod blocks;
pub mod combat;
pub mod compile;
pub mod costs;
pub mod events;
pub mod flow;
pub mod layers;
pub mod mana;
pub mod refs;
pub mod registry;
pub mod replacement;
pub mod rule_points;
pub mod schema;
pub mod state;
pub mod triggers;

/// Versión del motor, la del workspace.
pub fn version() -> &'static str {
    env!("CARGO_PKG_VERSION")
}

#[cfg(test)]
mod tests {
    #[test]
    fn version_coincide() {
        assert_eq!(super::version(), env!("CARGO_PKG_VERSION"));
    }
}
