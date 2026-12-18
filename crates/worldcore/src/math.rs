//! Deterministic math. Every transcendental used by the simulation goes through here.
//!
//! Backed by the `libm` crate (pure-Rust software implementations) so results are
//! bit-identical across operating systems, CPUs and wasm32.

pub use core::f64::consts::{FRAC_PI_2, PI, TAU};

#[inline] pub fn sin(x: f64) -> f64 { libm::sin(x) }
#[inline] pub fn cos(x: f64) -> f64 { libm::cos(x) }
#[inline] pub fn tan(x: f64) -> f64 { libm::tan(x) }
#[inline] pub fn asin(x: f64) -> f64 { libm::asin(x) }
#[inline] pub fn acos(x: f64) -> f64 { libm::acos(x) }
#[inline] pub fn atan(x: f64) -> f64 { libm::atan(x) }
#[inline] pub fn atan2(y: f64, x: f64) -> f64 { libm::atan2(y, x) }
#[inline] pub fn sinh(x: f64) -> f64 { libm::sinh(x) }
#[inline] pub fn cosh(x: f64) -> f64 { libm::cosh(x) }
#[inline] pub fn tanh(x: f64) -> f64 { libm::tanh(x) }
#[inline] pub fn exp(x: f64) -> f64 { libm::exp(x) }
#[inline] pub fn exp2(x: f64) -> f64 { libm::exp2(x) }
#[inline] pub fn ln(x: f64) -> f64 { libm::log(x) }
#[inline] pub fn log2(x: f64) -> f64 { libm::log2(x) }
#[inline] pub fn log10(x: f64) -> f64 { libm::log10(x) }
#[inline] pub fn pow(x: f64, y: f64) -> f64 { libm::pow(x, y) }
#[inline] pub fn cbrt(x: f64) -> f64 { libm::cbrt(x) }
#[inline] pub fn hypot(x: f64, y: f64) -> f64 { libm::hypot(x, y) }

#[inline] pub fn sinf(x: f32) -> f32 { libm::sinf(x) }
#[inline] pub fn cosf(x: f32) -> f32 { libm::cosf(x) }
#[inline] pub fn atan2f(y: f32, x: f32) -> f32 { libm::atan2f(y, x) }
#[inline] pub fn expf(x: f32) -> f32 { libm::expf(x) }
#[inline] pub fn lnf(x: f32) -> f32 { libm::logf(x) }
#[inline] pub fn powf(x: f32, y: f32) -> f32 { libm::powf(x, y) }

// sqrt, abs, floor, ceil, round, min, max are IEEE-exact in std and safe to use directly.
