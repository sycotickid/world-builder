//! Deterministic math. Every transcendental used by the simulation goes through here.
//!
//! Backed by the `libm` crate (pure-Rust software implementations) so results are
//! bit-identical across operating systems, CPUs and wasm32.

pub use core::f64::consts::{FRAC_PI_2, PI, TAU};

#[inline]
pub fn sin(x: f64) -> f64 {
    libm::sin(x)
}
#[inline]
pub fn cos(x: f64) -> f64 {
    libm::cos(x)
}
#[inline]
pub fn tan(x: f64) -> f64 {
    libm::tan(x)
}
#[inline]
pub fn asin(x: f64) -> f64 {
    libm::asin(x)
}
#[inline]
pub fn acos(x: f64) -> f64 {
    libm::acos(x)
}
#[inline]
pub fn atan(x: f64) -> f64 {
    libm::atan(x)
}
#[inline]
pub fn atan2(y: f64, x: f64) -> f64 {
    libm::atan2(y, x)
}
#[inline]
pub fn sinh(x: f64) -> f64 {
    libm::sinh(x)
}
#[inline]
pub fn cosh(x: f64) -> f64 {
    libm::cosh(x)
}
#[inline]
pub fn tanh(x: f64) -> f64 {
    libm::tanh(x)
}
#[inline]
pub fn exp(x: f64) -> f64 {
    libm::exp(x)
}
#[inline]
pub fn exp2(x: f64) -> f64 {
    libm::exp2(x)
}
#[inline]
pub fn ln(x: f64) -> f64 {
    libm::log(x)
}
#[inline]
pub fn log2(x: f64) -> f64 {
    libm::log2(x)
}
#[inline]
pub fn log10(x: f64) -> f64 {
    libm::log10(x)
}
#[inline]
pub fn pow(x: f64, y: f64) -> f64 {
    libm::pow(x, y)
}
#[inline]
pub fn cbrt(x: f64) -> f64 {
    libm::cbrt(x)
}
#[inline]
pub fn hypot(x: f64, y: f64) -> f64 {
    libm::hypot(x, y)
}

#[inline]
pub fn sinf(x: f32) -> f32 {
    libm::sinf(x)
}
#[inline]
pub fn cosf(x: f32) -> f32 {
    libm::cosf(x)
}
#[inline]
pub fn atan2f(y: f32, x: f32) -> f32 {
    libm::atan2f(y, x)
}
#[inline]
pub fn expf(x: f32) -> f32 {
    libm::expf(x)
}
#[inline]
pub fn lnf(x: f32) -> f32 {
    libm::logf(x)
}
#[inline]
pub fn powf(x: f32, y: f32) -> f32 {
    libm::powf(x, y)
}

// sqrt, abs, floor, ceil, round, min, max are IEEE-exact in std and safe to use directly.
#[inline]
pub fn sqrt(x: f64) -> f64 {
    x.sqrt()
}

pub type Vec3 = [f64; 3];

#[inline]
pub fn dot(a: Vec3, b: Vec3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
#[inline]
pub fn cross(a: Vec3, b: Vec3) -> Vec3 {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}
#[inline]
pub fn add(a: Vec3, b: Vec3) -> Vec3 {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}
#[inline]
pub fn sub(a: Vec3, b: Vec3) -> Vec3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
#[inline]
pub fn scale(a: Vec3, s: f64) -> Vec3 {
    [a[0] * s, a[1] * s, a[2] * s]
}
#[inline]
pub fn len(a: Vec3) -> f64 {
    dot(a, a).sqrt()
}
#[inline]
pub fn normalize(a: Vec3) -> Vec3 {
    let l = len(a);
    if l > 0.0 {
        scale(a, 1.0 / l)
    } else {
        [0.0, 0.0, 1.0]
    }
}

/// Great-circle angle between unit vectors (radians).
#[inline]
pub fn angle(a: Vec3, b: Vec3) -> f64 {
    atan2(len(cross(a, b)), dot(a, b))
}

/// Unit vector from latitude/longitude in degrees (z = north pole, x = lon 0).
#[inline]
pub fn from_lat_lon(lat_deg: f64, lon_deg: f64) -> Vec3 {
    let (la, lo) = (lat_deg.to_radians(), lon_deg.to_radians());
    let c = cos(la);
    [c * cos(lo), c * sin(lo), sin(la)]
}

/// (latitude, longitude) in degrees of a unit vector.
#[inline]
pub fn to_lat_lon(p: Vec3) -> (f64, f64) {
    (
        asin(p[2].clamp(-1.0, 1.0)).to_degrees(),
        atan2(p[1], p[0]).to_degrees(),
    )
}

/// Local east/north unit vectors at `p` (tangent basis). Degenerate exactly at the poles,
/// where an arbitrary but deterministic basis is returned.
#[inline]
pub fn tangent_basis(p: Vec3) -> (Vec3, Vec3) {
    let east = cross([0.0, 0.0, 1.0], p);
    let east = if len(east) < 1e-12 {
        [0.0, 1.0, 0.0]
    } else {
        normalize(east)
    };
    (east, cross(p, east))
}

/// Rotates `v` about unit `axis` by `angle` radians (Rodrigues).
#[inline]
pub fn rotate(v: Vec3, axis: Vec3, ang: f64) -> Vec3 {
    let (s, c) = (sin(ang), cos(ang));
    let kxv = cross(axis, v);
    let kdv = dot(axis, v);
    [
        v[0] * c + kxv[0] * s + axis[0] * kdv * (1.0 - c),
        v[1] * c + kxv[1] * s + axis[1] * kdv * (1.0 - c),
        v[2] * c + kxv[2] * s + axis[2] * kdv * (1.0 - c),
    ]
}

#[inline]
pub fn lerp(a: f64, b: f64, t: f64) -> f64 {
    a + (b - a) * t
}
#[inline]
pub fn smoothstep(e0: f64, e1: f64, x: f64) -> f64 {
    let t = ((x - e0) / (e1 - e0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// `x²` as a plain multiplication (`powi` is an LLVM intrinsic with unspecified precision
/// and is banned by `clippy.toml`).
#[inline]
pub fn sq<T: core::ops::Mul<Output = T> + Copy>(x: T) -> T {
    x * x
}
