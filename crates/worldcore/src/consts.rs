//! Physical depths shared by every stage, so the history, the Phase F passes and the
//! renderers agree on what "shelf" means (audit L3; docs/research LE-7 / R16).

/// Depth of the continental shelf break below sea level (m). Earth's shelf break sits at
/// about 120–140 m (Harris et al. 2014), close to the last glacial lowstand: shelves are
/// shallower than this, the continental slope starts below it.
pub const SHELF_BREAK_M: f64 = 130.0;

/// Wave base (m below sea level): the depth to which rivers and waves fill and plane the
/// inner shelf, and below which river mouths only shoal instead of building subaerial
/// deltas.
pub const WAVE_BASE_M: f64 = 80.0;
