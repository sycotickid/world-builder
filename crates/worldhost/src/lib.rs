//! Host glue shared by the Terracana World Builder desktop shell (`apps/desktop/src-tauri`) and the web
//! engine (`crates/worldwasm`): the in-memory project/world registry, `EngineAPI` DTOs and
//! operations, GeoJSON overlays, export translation and map tiles. Pure Rust; no Tauri,
//! browser or (outside explicit disk exports) file-system dependencies.

#![deny(clippy::disallowed_methods)]

pub mod api;
pub mod areafiles;
pub mod chronicle;
pub(crate) mod chronicle_keys;
pub mod detail;
pub mod export;
pub mod grants;
pub mod mvt;
pub mod patchcache;
pub mod stagevec;
pub mod state;
pub mod store;
pub mod sync;
pub mod tiles;
pub mod validate;
pub mod vectors;
pub mod version;
