//! Population, settlements, routes, regions, eras (SPEC §6.10). Implemented in M10.

#[derive(Clone, Debug, Default)]
pub struct People {
    /// People per km².
    pub density: Vec<f32>,
    /// Region / culture id per cell (u16::MAX = none).
    pub region: Vec<u16>,
}
