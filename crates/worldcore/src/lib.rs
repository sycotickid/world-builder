//! Terraforge simulation core.
//!
//! Pure, deterministic and free of I/O: buffers in, buffers out. Both the native desktop
//! host and the future WASM host wrap this crate. See `docs/SPEC.md` §4 for the
//! determinism contract; `clippy.toml` bans platform-libm float methods.

#![deny(clippy::disallowed_methods)]

pub mod math;
pub mod tile;

/// Bumped whenever an algorithm change alters generated output (SPEC §4.5).
pub const ENGINE_VERSION: &str = "0.1.0";
