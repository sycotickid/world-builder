//! Biomes, Köppen, soils, NPP (SPEC §6.9). Implemented in M6.

use crate::math::Vec3;
use crate::palette::{self, Rgb};
use crate::world::World;

#[derive(Clone, Debug, Default)]
pub struct Life {
    pub biome: Vec<u8>,
    pub koppen: Vec<u8>,
    /// gC/m²/yr.
    pub npp: Vec<f32>,
    /// 0–1 soil fertility index.
    pub soil: Vec<f32>,
}

pub fn biome_color(_b: u8) -> Rgb {
    [128, 128, 128]
}

pub fn koppen_color(_k: u8) -> Rgb {
    [128, 128, 128]
}

pub fn satellite_color(_w: &World, _p: Vec3, _c: usize, e: f32) -> Rgb {
    palette::elevation(e)
}
