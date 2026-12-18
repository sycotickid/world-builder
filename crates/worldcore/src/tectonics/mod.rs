//! Plate tectonics (SPEC §6.2). Implemented in M2/M3.

use crate::math::Vec3;

#[repr(u8)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CrustType {
    Oceanic = 0,
    Continental = 1,
    Orogen = 2,
    VolcanicArc = 3,
    Rift = 4,
    Craton = 5,
}

impl CrustType {
    pub fn from_u8(v: u8) -> Self {
        match v {
            1 => Self::Continental,
            2 => Self::Orogen,
            3 => Self::VolcanicArc,
            4 => Self::Rift,
            5 => Self::Craton,
            _ => Self::Oceanic,
        }
    }
    pub fn is_continental(self) -> bool {
        !matches!(self, Self::Oceanic)
    }
}

#[repr(u8)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Boundary {
    None = 0,
    Convergent = 1,
    Divergent = 2,
    Transform = 3,
}

#[derive(Clone, Debug)]
pub struct Plate {
    pub id: u16,
    /// Euler pole (unit vector).
    pub pole: Vec3,
    /// Angular speed, radians per Myr.
    pub omega: f64,
    pub continental: bool,
}

#[derive(Clone, Debug, Default)]
pub struct Geology {
    pub plate: Vec<u16>,
    pub crust: Vec<u8>,
    /// Myr.
    pub crust_age: Vec<f32>,
    /// km.
    pub thickness: Vec<f32>,
    /// Boundary type at the cell (`Boundary as u8`).
    pub boundary: Vec<u8>,
    /// Recent tectonic uplift rate, m/Myr (feeds erosion and terrain detail).
    pub uplift: Vec<f32>,
    /// Orogeny direction hint: unit tangent of convergence at the cell (zero if none).
    pub stress_dir: Vec<[f32; 3]>,
    pub plates: Vec<Plate>,
    pub hotspots: Vec<Vec3>,
}
