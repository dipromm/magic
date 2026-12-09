//! RNG propio de la partida: SplitMix64, copiable y de salida estable.

use serde::Serialize;

#[derive(Clone, Debug, Serialize)]
pub struct Rng {
    state: u64,
}

impl Rng {
    pub(crate) fn new(seed: u64) -> Self {
        Rng { state: seed }
    }

    pub(crate) fn next_u64(&mut self) -> u64 {
        self.state = self.state.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.state;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    /// Entero uniforme en `0..n` por rechazo (sin sesgo de módulo).
    pub(crate) fn below(&mut self, n: u64) -> u64 {
        assert!(n > 0);
        let zona = u64::MAX - (u64::MAX % n);
        loop {
            let x = self.next_u64();
            if x < zona {
                return x % n;
            }
        }
    }
}
