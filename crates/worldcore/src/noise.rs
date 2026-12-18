//! Deterministic 3D noise, always sampled at positions on (or scaled from) the unit sphere,
//! so there are no seams or polar pinching (SPEC §6.4).
//!
//! * [`simplex3`]: 3D simplex gradient noise, range ≈ [-1, 1].
//! * [`worley3`]: cellular (Voronoi) noise, F1/F2 distances and the F1 cell id.
//! * [`fbm`], [`ridged`], [`warp`]: fractal composition helpers.

use crate::math::Vec3;
use crate::rng::mix64;

const GRAD3: [[f64; 3]; 12] = [
    [1.0, 1.0, 0.0],
    [-1.0, 1.0, 0.0],
    [1.0, -1.0, 0.0],
    [-1.0, -1.0, 0.0],
    [1.0, 0.0, 1.0],
    [-1.0, 0.0, 1.0],
    [1.0, 0.0, -1.0],
    [-1.0, 0.0, -1.0],
    [0.0, 1.0, 1.0],
    [0.0, -1.0, 1.0],
    [0.0, 1.0, -1.0],
    [0.0, -1.0, -1.0],
];

#[inline]
fn lattice_hash(seed: u64, i: i64, j: i64, k: i64) -> u64 {
    mix64(
        seed ^ (i as u64).wrapping_mul(0x8CB9_2BA7_2F3D_8DD7)
            ^ (j as u64).wrapping_mul(0xD6E8_FEB8_6659_FD93)
            ^ (k as u64).wrapping_mul(0xA076_1D64_78BD_642F),
    )
}

#[inline]
fn fast_floor(x: f64) -> i64 {
    let i = x as i64;
    if (i as f64) > x { i - 1 } else { i }
}

/// 3D simplex noise (Gustavson's formulation, hashed gradients). Output ≈ [-1, 1].
pub fn simplex3(seed: u64, p: Vec3) -> f64 {
    const F3: f64 = 1.0 / 3.0;
    const G3: f64 = 1.0 / 6.0;
    let [x, y, z] = p;
    let s = (x + y + z) * F3;
    let (i, j, k) = (fast_floor(x + s), fast_floor(y + s), fast_floor(z + s));
    let t = (i + j + k) as f64 * G3;
    let (x0, y0, z0) = (x - (i as f64 - t), y - (j as f64 - t), z - (k as f64 - t));

    let (i1, j1, k1, i2, j2, k2) = if x0 >= y0 {
        if y0 >= z0 {
            (1, 0, 0, 1, 1, 0)
        } else if x0 >= z0 {
            (1, 0, 0, 1, 0, 1)
        } else {
            (0, 0, 1, 1, 0, 1)
        }
    } else if y0 < z0 {
        (0, 0, 1, 0, 1, 1)
    } else if x0 < z0 {
        (0, 1, 0, 0, 1, 1)
    } else {
        (0, 1, 0, 1, 1, 0)
    };

    let corners = [
        (0i64, 0i64, 0i64, x0, y0, z0),
        (
            i1,
            j1,
            k1,
            x0 - i1 as f64 + G3,
            y0 - j1 as f64 + G3,
            z0 - k1 as f64 + G3,
        ),
        (
            i2,
            j2,
            k2,
            x0 - i2 as f64 + 2.0 * G3,
            y0 - j2 as f64 + 2.0 * G3,
            z0 - k2 as f64 + 2.0 * G3,
        ),
        (
            1,
            1,
            1,
            x0 - 1.0 + 3.0 * G3,
            y0 - 1.0 + 3.0 * G3,
            z0 - 1.0 + 3.0 * G3,
        ),
    ];
    let mut n = 0.0;
    for (di, dj, dk, dx, dy, dz) in corners {
        let t = 0.6 - dx * dx - dy * dy - dz * dz;
        if t > 0.0 {
            let g = GRAD3[(lattice_hash(seed, i + di, j + dj, k + dk) % 12) as usize];
            let t2 = t * t;
            n += t2 * t2 * (g[0] * dx + g[1] * dy + g[2] * dz);
        }
    }
    32.0 * n
}

#[derive(Clone, Copy, Debug)]
pub struct Worley {
    /// Distance to the nearest feature point.
    pub f1: f64,
    /// Distance to the second-nearest feature point.
    pub f2: f64,
    /// Stable id of the nearest feature's cell (useful for per-cell random values).
    pub id: u64,
    /// Position of the nearest feature point.
    pub point: Vec3,
}

/// 3D cellular noise with one jittered feature point per unit cell.
pub fn worley3(seed: u64, p: Vec3, jitter: f64) -> Worley {
    let (ci, cj, ck) = (fast_floor(p[0]), fast_floor(p[1]), fast_floor(p[2]));
    let mut best = Worley {
        f1: f64::INFINITY,
        f2: f64::INFINITY,
        id: 0,
        point: p,
    };
    for di in -1..=1 {
        for dj in -1..=1 {
            for dk in -1..=1 {
                let (i, j, k) = (ci + di, cj + dj, ck + dk);
                let h = lattice_hash(seed, i, j, k);
                let r = |s: u32| {
                    ((mix64(h ^ u64::from(s)) >> 11) as f64 / (1u64 << 53) as f64 - 0.5) * jitter
                        + 0.5
                };
                let fp = [i as f64 + r(1), j as f64 + r(2), k as f64 + r(3)];
                let d = [fp[0] - p[0], fp[1] - p[1], fp[2] - p[2]];
                let dist = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt();
                if dist < best.f1 {
                    best.f2 = best.f1;
                    best.f1 = dist;
                    best.id = h;
                    best.point = fp;
                } else if dist < best.f2 {
                    best.f2 = dist;
                }
            }
        }
    }
    best
}

#[inline]
fn octave_seed(seed: u64, o: u32) -> u64 {
    mix64(seed.wrapping_add(u64::from(o).wrapping_mul(0x9E37_79B9_7F4A_7C15)))
}

/// Fractal Brownian motion. `p` is typically a unit-sphere position times a frequency.
pub fn fbm(seed: u64, p: Vec3, octaves: u32, lacunarity: f64, gain: f64) -> f64 {
    let (mut sum, mut amp, mut norm, mut f) = (0.0, 1.0, 0.0, 1.0);
    for o in 0..octaves {
        sum += amp * simplex3(octave_seed(seed, o), [p[0] * f, p[1] * f, p[2] * f]);
        norm += amp;
        amp *= gain;
        f *= lacunarity;
    }
    sum / norm
}

/// Ridged multifractal in [0, 1]: sharp crests where the base noise crosses zero.
pub fn ridged(seed: u64, p: Vec3, octaves: u32, lacunarity: f64, gain: f64) -> f64 {
    let (mut sum, mut amp, mut norm, mut f, mut weight) = (0.0, 1.0, 0.0, 1.0, 1.0);
    for o in 0..octaves {
        let n = 1.0 - simplex3(octave_seed(seed, o), [p[0] * f, p[1] * f, p[2] * f]).abs();
        let n = n * n * weight;
        weight = (n * 2.0).clamp(0.0, 1.0);
        sum += amp * n;
        norm += amp;
        amp *= gain;
        f *= lacunarity;
    }
    sum / norm
}

/// Domain warp: displaces `p` by a vector fBm field of the given strength.
pub fn warp(seed: u64, p: Vec3, strength: f64, octaves: u32) -> Vec3 {
    let s1 = mix64(seed ^ 0x1);
    let s2 = mix64(seed ^ 0x2);
    let s3 = mix64(seed ^ 0x3);
    [
        p[0] + strength * fbm(s1, p, octaves, 2.0, 0.5),
        p[1] + strength * fbm(s2, p, octaves, 2.0, 0.5),
        p[2] + strength * fbm(s3, p, octaves, 2.0, 0.5),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn simplex_range_and_determinism() {
        let mut lo: f64 = 0.0;
        let mut hi: f64 = 0.0;
        for i in 0..20_000 {
            let p = [
                i as f64 * 0.137,
                i as f64 * 0.071 - 3.0,
                (i % 97) as f64 * 0.29,
            ];
            let v = simplex3(42, p);
            assert_eq!(v, simplex3(42, p));
            lo = lo.min(v);
            hi = hi.max(v);
        }
        assert!(
            lo > -1.05 && hi < 1.05 && lo < -0.5 && hi > 0.5,
            "range {lo}..{hi}"
        );
    }

    #[test]
    fn worley_f1_le_f2() {
        for i in 0..1000 {
            let w = worley3(7, [i as f64 * 0.31, 1.7, -i as f64 * 0.11], 1.0);
            assert!(w.f1 <= w.f2);
        }
    }
}
