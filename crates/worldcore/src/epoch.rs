//! Recent epoch: ice ages, floods, desertification (SPEC §6.8). Implemented in M9.

#[derive(Clone, Debug, Default)]
pub struct RecentEpoch {
    /// 1 = floodplain / wetland.
    pub floodplain: Vec<u8>,
    /// Aridity index P/PET (annual).
    pub aridity: Vec<f32>,
    /// Ice cover fraction 0–1 (glaciers, ice sheets).
    pub ice: Vec<f32>,
    /// Sea ice fraction 0–1 (ocean cells, annual mean).
    pub sea_ice: Vec<f32>,
    /// 1 = permafrost.
    pub permafrost: Vec<u8>,
}
