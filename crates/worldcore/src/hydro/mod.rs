//! Hydrology & erosion (SPEC §6.7). Implemented in M5.

pub const NO_FLOW: u32 = u32::MAX;

#[derive(Clone, Debug, Default)]
pub struct Hydrology {
    /// Downstream cell, or `NO_FLOW` for ocean / endorheic sinks.
    pub flow_to: Vec<u32>,
    /// Mean annual discharge m³/s.
    pub discharge: Vec<f32>,
    /// Strahler order of river cells (0 = not a river).
    pub order: Vec<u8>,
    /// Lake id per cell (0 = none).
    pub lake: Vec<u32>,
    /// Water surface elevation of lake cells (m).
    pub lake_level: Vec<f32>,
    pub lakes: Vec<Lake>,
    /// Sediment thickness (m).
    pub sediment: Vec<f32>,
    /// Drainage basin id (outlet cell).
    pub basin: Vec<u32>,
}

#[derive(Clone, Debug)]
pub struct Lake {
    pub id: u32,
    pub level: f32,
    pub endorheic: bool,
    pub salt: bool,
    pub outlet: u32,
    pub area_km2: f64,
}
