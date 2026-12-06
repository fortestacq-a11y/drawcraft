/// Lehmer RNG matching `roughjs/bin/math.js` `Random`.
///
/// When `seed == 0`, JS falls back to `Math.random()`; for deterministic pure
/// rendering we map `0 -> 1` so results remain reproducible.
#[derive(Clone, Debug)]
pub struct Random {
    seed: i32,
}

impl Random {
    pub fn new(seed: u32) -> Self {
        let s = if seed == 0 { 1 } else { seed as i32 };
        Self { seed: s }
    }

    #[inline]
    #[allow(clippy::should_implement_trait)]
    pub fn next(&mut self) -> f64 {
        // JS: ((2 ** 31 - 1) & (this.seed = Math.imul(48271, this.seed))) / 2 ** 31
        self.seed = self.seed.wrapping_mul(48271);
        let masked = self.seed & 0x7FFF_FFFF;
        (masked as f64) / 2_147_483_648.0
    }
}
