//! Terraforge simulation core.
//!
//! Pure, deterministic and free of I/O: buffers in, buffers out. Both the native desktop
//! host and the future WASM host wrap this crate. See `docs/SPEC.md` §4 for the
//! determinism contract; `clippy.toml` bans platform-libm float methods.

#![deny(clippy::disallowed_methods)]

pub mod biome;
pub mod climate;
pub mod config;
pub mod consts;
pub mod detail;
pub mod detail_rivers;
pub mod detail_view;
pub mod epoch;
pub mod golden;
pub mod graph;
pub mod hashing;
pub mod history;
pub mod hydro;
pub mod inspect;
pub mod labels;
pub mod landforms;
pub mod math;
pub mod mesh;
pub mod noise;
pub mod palette;
pub mod pipeline;
pub mod population;
pub mod progress;
pub mod project;
pub mod render;
pub mod rng;
#[cfg(not(target_arch = "wasm32"))]
pub mod scorecard;
pub mod sealevel;
pub mod tectonics;
pub mod terrain;
pub mod tile;
pub mod vector;
pub mod world;

/// Bumped whenever an algorithm change alters generated output (SPEC §4.5).
pub const ENGINE_VERSION: &str = "0.16.17-extremes";
