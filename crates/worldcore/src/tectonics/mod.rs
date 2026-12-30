//! Plate tectonics (SPEC §6.2).
//!
//! * [`init`]: plates and continents from user seeds (or procedurally).
//! * [`sim`]: time-stepped semi-Lagrangian plate motion with subduction, collision orogeny,
//!   ridges, rifting, suturing and hotspots.
//! * [`carbon`]: steady-state long-term carbon cycle (`co2Evolution: tectonic`).
//! * [`secular`]: planet age and secular mantle cooling.
//! * [`upsample`]: maps a coarse history state onto a finer Phase F mesh.

pub mod carbon;
pub mod init;
pub mod ledger;
mod seabed;
pub mod secular;
pub mod shape;
pub mod sim;
pub mod strata;
pub mod surface;
pub mod units;
pub mod upsample;
pub mod volcanism;

use crate::math::{self, Vec3};

/// Reference continental crust thickness (km).
pub const CONT_THICKNESS: f32 = 35.0;
/// Fresh oceanic crust thickness (km).
pub const OCEAN_THICKNESS: f32 = 7.0;
/// Gravity of the default planet relative to 9.81 m/s², at which the surface lifts below were
/// set.
pub const DEFAULT_GRAVITY: f32 = 1.000_425;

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

#[inline]
pub fn is_cont(c: u8) -> bool {
    c != CrustType::Oceanic as u8
}

#[repr(u8)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Boundary {
    None = 0,
    Convergent = 1,
    Divergent = 2,
    Transform = 3,
    /// Convergent, and this cell is on the subducting (down-going) side: trench.
    Subduction = 4,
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

/// Plate kinematics as a rotation vector `w = pole · ω` (rad/Myr). Surface velocity at
/// unit position `p` is `w × p` (unit-sphere units per Myr).
#[derive(Clone, Debug, PartialEq)]
pub struct PlateState {
    pub w: Vec3,
    pub alive: bool,
    /// Time of the plate's last birth, rift or assembly (drives rifting incubation).
    pub born_myr: f64,
    /// Rifting clock (`born_myr`) of the continent before its last rift, while the plate
    /// is one of that rift's halves.
    pub rift_prior_myr: Option<f64>,
    /// Mantle-convection drive (rad/Myr rotation vector), a slowly wandering random walk
    /// redrawn at plate reorganisations.
    pub drive: Vec3,
    /// Transient rotation added after rifting / plate birth; decays over tens of Myr.
    pub boost: Vec3,
}

impl PlateState {
    #[inline]
    pub fn velocity(&self, p: Vec3) -> Vec3 {
        math::cross(self.w, p)
    }
    #[inline]
    pub fn omega(&self) -> f64 {
        math::len(self.w)
    }
}

/// Geology of a world snapshot at Phase F resolution.
#[derive(Clone, Debug, Default)]
pub struct Geology {
    pub plate: Vec<u16>,
    pub crust: Vec<u8>,
    /// Myr.
    pub crust_age: Vec<f32>,
    /// Crust thickness (km), counted by load at the default gravity (`units`).
    pub thickness: Vec<f32>,
    /// `Boundary as u8`.
    pub boundary: Vec<u8>,
    /// Recent tectonic uplift rate, m/Myr.
    pub uplift: Vec<f32>,
    /// Unit tangent of convergence near orogens (zero elsewhere).
    pub stress_dir: Vec<[f32; 3]>,
    pub plates: Vec<Plate>,
    pub hotspots: Vec<Vec3>,
    // Deep-time surface evolution (SPEC §6.8b), at history end. Empty when unavailable
    // (e.g. history frames); consumers must check lengths and fall back.
    /// Eroded tectonic surface elevation relative to sea level (m): the broad form at
    /// the history mesh's scale (ranges, plateaus, basins, shelves).
    pub relief_m: Vec<f32>,
    /// Sediment / strata cover thickness (m): basin fill, margin wedges, platform cover.
    pub sediment_m: Vec<f32>,
    /// Rock erodibility, dimensionless: 0.2 hard basement … 0.6 volcanic … 1 soft sediment.
    pub erodibility: Vec<f32>,
    /// Cumulative surface uplift over the last ≈ 20 Myr (m; exponentially weighted,
    /// negative for subsidence).
    pub uplift_recent_m: Vec<f32>,
    /// Cumulative rock removed by erosion over the parcel's history (m).
    pub exhumation_m: Vec<f32>,

    // Stratigraphy of the cover at history end (SPEC §6.8b, `strata`). Empty when
    // unavailable (noise worlds, history frames); consumers must check lengths.
    /// Lithology of the uppermost unit (`strata::Lith as u8`; 255 = bare basement).
    pub lith_top: Vec<u8>,
    /// Thickness of the uppermost unit (m).
    pub lith_top_m: Vec<f32>,
    /// Weak strata (shale, evaporite) directly beneath the uppermost unit (m): with a
    /// resistant top unit, the soft rock a scarp retreats through.
    pub weak_below_m: Vec<f32>,
    /// Time the uppermost carbonate has been exposed to rain (Myr; 0 if not carbonate).
    pub karst_myr: Vec<f32>,
    // Magmatism over the history (SPEC §6.2 step 6, `volcanism`). Empty when unavailable.
    /// Volcanic pile left on the crust (m): edifices, flows, ignimbrite sheets, after erosion.
    pub volcanic_m: Vec<f32>,
    /// Silicic share of the pile (0 basalt … 1 rhyolite / tuff).
    pub volcanic_silicic: Vec<f32>,
    /// Recent eruption rate (m/Myr, ≈ 4 Myr memory).
    pub magma_flux: Vec<f32>,
    /// Silicic share of the recent eruption rate (0…1).
    pub magma_silicic: Vec<f32>,
    /// Time since the parcel last erupted (Myr; `volcanism::NEVER_MYR` = never).
    pub eruption_age_myr: Vec<f32>,
    /// Source that built most of the pile (`volcanism::Source as u8`).
    pub volcanic_source: Vec<u8>,
    /// Atmospheric CO₂ (ppm) the tectonic carbon cycle reached at this time; `None` when
    /// CO₂ is fixed (the config value applies).
    pub co2_ppm: Option<f64>,
}

impl Geology {
    /// Whether the magmatism fields are present for a mesh of `n` cells.
    pub fn has_volcanism(&self, n: usize) -> bool {
        self.volcanic_m.len() == n
    }

    /// Volcanic rock class at `c` (0 none, 1 basalt, 2 andesite, 3 rhyolite / tuff).
    pub fn volcanic_rock(&self, c: usize) -> u8 {
        match (self.volcanic_m.get(c), self.volcanic_silicic.get(c)) {
            (Some(&p), Some(&s)) => volcanism::rock_class(p, s),
            _ => 0,
        }
    }
}

/// Converts cm/yr at the surface to angular rad/Myr for a planet radius in km.
#[inline]
pub fn cm_per_yr_to_rad_per_myr(cm: f64, radius_km: f64) -> f64 {
    cm * 10.0 / radius_km
}

/// Inverse of [`cm_per_yr_to_rad_per_myr`].
#[inline]
pub fn rad_per_myr_to_cm_per_yr(r: f64, radius_km: f64) -> f64 {
    r * radius_km / 10.0
}
