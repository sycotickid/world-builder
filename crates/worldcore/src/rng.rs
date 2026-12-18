//! Deterministic randomness (SPEC §4).
//!
//! * [`Key`]: a 64-bit stream key, derived hierarchically from the user seed
//!   (`root → stage → branch → …`).
//! * Counter-based draws: [`Key::hash`] / [`Key::unit`] are pure functions of
//!   `(key, a, b, c)`, so results do not depend on iteration order or thread scheduling.
//! * [`Rng`]: a small sequential stream for inherently ordered work.

use crate::math;

#[inline]
pub const fn splitmix64(mut x: u64) -> u64 {
    x = x.wrapping_add(0x9E37_79B9_7F4A_7C15);
    let mut z = x;
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

/// Fast avalanche mix of a 64-bit value (used by noise lattice hashing).
#[inline]
pub const fn mix64(mut h: u64) -> u64 {
    h ^= h >> 33;
    h = h.wrapping_mul(0xFF51_AFD7_ED55_8CCD);
    h ^= h >> 33;
    h = h.wrapping_mul(0xC4CE_B9FE_1A85_EC53);
    h ^ (h >> 33)
}

#[inline]
fn fnv1a(bytes: &[u8]) -> u64 {
    let mut h: u64 = 0xCBF2_9CE4_8422_2325;
    for &b in bytes {
        h ^= u64::from(b);
        h = h.wrapping_mul(0x0000_0100_0000_01B3);
    }
    h
}

/// Converts the top 53 bits of `h` to a float in `[0, 1)`.
#[inline]
pub fn to_unit(h: u64) -> f64 {
    (h >> 11) as f64 * (1.0 / (1u64 << 53) as f64)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Key(pub u64);

impl Key {
    /// Root key from a user seed string.
    pub fn from_seed(seed: &str) -> Self {
        Key(splitmix64(fnv1a(seed.as_bytes())))
    }

    /// Child key for a named purpose (stage id, field name, …).
    pub fn derive(self, label: &str) -> Self {
        Key(splitmix64(self.0 ^ splitmix64(fnv1a(label.as_bytes()))))
    }

    /// Child key for an indexed purpose (iteration, branch fork index, …).
    pub fn child(self, index: u64) -> Self {
        Key(splitmix64(
            self.0 ^ splitmix64(index.wrapping_add(0x632B_E59B_D9B4_E019)),
        ))
    }

    #[inline]
    pub fn hash(self, a: u64, b: u64, c: u64) -> u64 {
        let h = splitmix64(self.0 ^ a.wrapping_mul(0x9E37_79B9_7F4A_7C15));
        let h = splitmix64(h ^ b.wrapping_mul(0xC2B2_AE3D_27D4_EB4F));
        splitmix64(h ^ c.wrapping_mul(0x1656_67B1_9E37_79F9))
    }

    /// Uniform `[0, 1)` as a pure function of the counters.
    #[inline]
    pub fn unit(self, a: u64, b: u64, c: u64) -> f64 {
        to_unit(self.hash(a, b, c))
    }

    /// Uniform `[-1, 1)`.
    #[inline]
    pub fn signed(self, a: u64, b: u64, c: u64) -> f64 {
        self.unit(a, b, c) * 2.0 - 1.0
    }

    pub fn rng(self) -> Rng {
        Rng { state: self.0 }
    }
}

/// Sequential deterministic stream (SplitMix64).
#[derive(Clone, Debug)]
pub struct Rng {
    state: u64,
}

impl Rng {
    #[inline]
    pub fn next_u64(&mut self) -> u64 {
        self.state = self.state.wrapping_add(0x9E37_79B9_7F4A_7C15);
        splitmix64(self.state)
    }
    #[inline]
    pub fn next_f64(&mut self) -> f64 {
        to_unit(self.next_u64())
    }
    /// Uniform in `[lo, hi)`.
    #[inline]
    pub fn range(&mut self, lo: f64, hi: f64) -> f64 {
        lo + (hi - lo) * self.next_f64()
    }
    /// Uniform integer in `0..n` (n > 0).
    #[inline]
    pub fn below(&mut self, n: usize) -> usize {
        (((self.next_u64() >> 32) * n as u64) >> 32) as usize
    }
    /// Standard normal (Box–Muller, libm-backed).
    pub fn normal(&mut self) -> f64 {
        let u1 = self.next_f64().max(1e-300);
        let u2 = self.next_f64();
        math::sqrt(-2.0 * math::ln(u1)) * math::cos(math::TAU * u2)
    }
    /// Uniformly distributed unit vector.
    pub fn unit_vector(&mut self) -> [f64; 3] {
        let z = self.range(-1.0, 1.0);
        let t = self.range(0.0, math::TAU);
        let r = math::sqrt(1.0 - z * z);
        [r * math::cos(t), r * math::sin(t), z]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_are_stable() {
        let k = Key::from_seed("aurora-7");
        assert_eq!(k, Key::from_seed("aurora-7"));
        assert_ne!(k.derive("mesh"), k.derive("plates"));
        assert_ne!(k.child(0), k.child(1));
    }

    #[test]
    fn unit_in_range_and_roughly_uniform() {
        let k = Key::from_seed("x");
        let n = 100_000;
        let mean: f64 = (0..n).map(|i| k.unit(i, 0, 0)).sum::<f64>() / n as f64;
        assert!((mean - 0.5).abs() < 0.01);
        assert!((0..n).all(|i| (0.0..1.0).contains(&k.unit(i, 7, 3))));
    }
}
