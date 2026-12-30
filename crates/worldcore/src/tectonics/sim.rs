//! Time-stepped plate simulation (SPEC §6.2 "Per step").
//!
//! Crust lives on the fixed mesh. Each sub-step, every cell traces each nearby plate's
//! rotation backwards to find where that plate's crust came from:
//! * exactly one plate claims the cell → crust is copied;
//! * several claim it → overlap: subduction (denser crust consumed) or, for two
//!   continents, collision orogeny (crust stacks, plates eventually suture);
//! * none claims it → gap: new oceanic crust at a ridge, or a thinning continental rift.
//!
//! Boundary interactions (arcs, orogeny, trenches), hotspots, erosion of thick crust and
//! passive-margin relaxation, coastline regularisation, ageing and an optional carbon cycle
//! follow each step. Plate kinematics come from a force balance (slab pull, ridge push,
//! collision resistance, basal and continental-keel drag, a wandering mantle drive), and
//! plate events reshape the plate map: suturing, rifting (two- and three-armed), subduction
//! initiation where old ocean floor meets a weak zone, microplates at triple junctions and
//! capture of tiny plates.

use std::collections::{BTreeMap, BTreeSet};

use rayon::prelude::*;

use crate::config::EARTH_RADIUS_KM;
use crate::graph;
use crate::math::{self, Vec3};
use crate::mesh::SphereMesh;
use crate::noise;
use crate::rng::Key;

use super::shape;
use super::units::Units;
use super::volcanism::{self, Volc};
use super::{
    Boundary, CONT_THICKNESS, CrustType, OCEAN_THICKNESS, PlateState, cm_per_yr_to_rad_per_myr,
    is_cont, rad_per_myr_to_cm_per_yr,
};

/// Continental collision between two plates.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Contact {
    /// How long the two continents have been pressed together (Myr, on the clock of
    /// `collision_time`); runs back while they part and stops at `COLLISION_MYR`.
    pub pressed_myr: f64,
    /// When the two plates' continents first met in this collision (Myr).
    pub since_myr: f64,
}

/// An active subduction zone between an overriding and a subducting plate.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SubductionZone {
    /// Slab length subducted since the trench started (km).
    pub slab_km: f64,
    /// When the plates last converged across it (Myr).
    pub seen_myr: f64,
    /// Whether it sets which plate sinks where ocean floor meets ocean floor. False for a
    /// trench confined to continental margins of a boundary that sinks the other way elsewhere.
    pub beneath_ocean: bool,
    /// When old floor last started to founder here and set that direction (Myr).
    pub turned_myr: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EventKind {
    Rift,
    Collision,
    Suture,
    /// Old ocean floor started to sink at a weak zone: at a passive margin (`at_margin`), or
    /// beneath younger ocean floor inside its plate or across a plate boundary, where it may
    /// reverse a running trench.
    SubductionStart {
        at_margin: bool,
    },
    /// Global plate reorganisation (mantle drive redrawn).
    Reorganisation,
    /// A microplate broke off at a triple junction.
    Microplate,
    /// A plume head reached the surface: continental flood basalt or oceanic plateau.
    LargeIgneousProvince,
}

#[derive(Clone, Debug, PartialEq)]
pub struct TectonicEvent {
    pub time_myr: f64,
    pub kind: EventKind,
    pub lat: f64,
    pub lon: f64,
    pub plates: (u16, u16),
}

/// Exact, resumable simulation state (a checkpoint is a clone of this).
#[derive(Clone, Debug, PartialEq)]
pub struct SimState {
    pub step: u64,
    pub time_myr: f64,
    pub plate: Vec<u16>,
    pub crust: Vec<u8>,
    /// Myr.
    pub age: Vec<f32>,
    /// km.
    pub thick: Vec<f32>,
    /// m/Myr, smoothed.
    pub uplift: Vec<f32>,
    pub boundary: Vec<u8>,
    pub plates: Vec<PlateState>,
    pub hotspots: Vec<Vec3>,
    pub co2_ppm: f64,
    /// Global mean surface temperature (°C) at the last carbon-cycle solve (`carbon`).
    pub global_temp_c: f64,
    /// Continental collision between plate pairs.
    pub contact: BTreeMap<(u16, u16), Contact>,
    /// Subduction zones by (overriding, subducting) plate; their slab length sets how far
    /// the arc above them has matured and how hard the slab pulls.
    pub subduction_zones: BTreeMap<(u16, u16), SubductionZone>,
    /// How long (Myr) a continent on the sinking plate has been stuck in an ocean trench, by
    /// (overriding, subducting) plate.
    pub jams: BTreeMap<(u16, u16), f64>,
    pub events: Vec<TectonicEvent>,
    /// Lagrangian reference crust (state at the last resample). Current crust is looked up
    /// through each plate's accumulated rotation, so sub-cell motion accumulates exactly.
    pub reference: CrustRef,
    /// Accumulated rotation matrix per plate since the last resample.
    pub rot: Vec<Mat3>,
    /// Reference cell each current cell was taken from (`u32::MAX` = newly formed crust).
    pub src: Vec<u32>,
    pub since_resample_myr: f64,
    /// Plate count the rifting process regulates toward (initial count).
    pub target_plates: u32,
    /// Continental crust area fraction the coastline regulariser maintains.
    pub cont_target: f64,
    /// Surface elevation (m, isostasy datum) after erosion and deposition (SPEC §6.8b).
    pub surf: Vec<f32>,
    /// Sediment / strata cover thickness (m).
    pub sed: Vec<f32>,
    /// Cumulative rock removed by erosion (m).
    pub exhum: Vec<f32>,
    /// Exponentially weighted surface uplift over the last ≈ 20 Myr (m).
    pub upl: Vec<f32>,
    /// Sea level on the isostasy datum (m), from the conserved ocean water volume.
    pub sea_level: f32,
    /// Ocean water volume (m·sr) that eustatic sea level conserves: the volume that fills the
    /// starting basins to the configured ocean fraction.
    pub water_volume: f64,
    /// Seed of the drifting mantle swells (dynamic topography); fixed for the timeline.
    pub dyn_seed: u64,
    /// Mantle heat of the run (`SimParams::mantle_heat`), which thins the plume birth
    /// schedule (`volcanism::plumes`); refreshed every step so a fork can change it.
    pub mantle_heat: f64,
    /// Secular-cooling clock of the run, which scales the plume birth schedule by the
    /// mantle's vigour at each birth; refreshed every step with `mantle_heat`.
    pub mantle_clock: super::secular::Clock,
    /// Thermal blanketing in the mantle frame (fixed mesh, 0…1): mantle under large,
    /// long-stationary continental interiors warms and swells them into broad plateaus.
    pub blanket: Vec<f32>,
    /// Stratigraphy of the sediment cover (`strata`), one column per cell; its total
    /// tracks `sed`.
    pub strata: Vec<super::strata::Column>,
    /// Volcanic pile and magmatic activity per parcel (`volcanism`).
    pub volc: Vec<Volc>,
    /// Continental flood basalt erupted this step (m), laid into `strata` by the surface
    /// pass of the same step.
    pub basalt_pending: Vec<f32>,
    /// Continental mass budget since the start of the timeline (diagnostic only).
    pub ledger: super::ledger::Ledger,
    /// When the current supercontinent (a landmass with ≥ `SUPERCONTINENT_SHARE` of the
    /// continental crust) assembled, while there is one: the mantle under it warms from then.
    pub supercontinent_since_myr: Option<f64>,
    /// Where the upwelling under the current or last supercontinent stands (mantle frame).
    pub upwelling_center: Vec3,
    /// Strength of that upwelling (0…1).
    pub upwelling: f64,
    /// Back-arc extension rate (cm/yr) each cell took up in the last step (0 elsewhere).
    pub backarc: Vec<f32>,
    /// Myr since the parcel's last tectonothermal event (orogeny, arc, rifting, eruption,
    /// a plate boundary or active margin); ordinary continental crust quiet for
    /// `CRATON_STABLE_MYR` becomes craton.
    pub stable_myr: Vec<f32>,
    /// Where slabs have sunk into the mantle recently (mantle frame): the sum of the trench
    /// positions, weighted by the area of floor (steradians) that sank there and √age, fading
    /// over `SLAB_SINKING_MYR`. Slabs spread evenly cancel; its direction is the side on which
    /// more floor sank.
    pub slab_dipole: Vec3,
    /// One-sided overturn of the mantle (mantle frame): points at its downwelling, with its
    /// strength (0…1) as length.
    pub overturn: Vec3,
}

/// The subduction girdle of every connected landmass (`SimState::landmass_girdle`).
pub struct LandmassGirdle {
    /// Landmass of each cell (`u32::MAX` for ocean).
    pub component: Vec<u32>,
    /// Area of each landmass (steradians).
    pub area: Vec<f64>,
    /// Share of each landmass's coast ringed by subduction (0…1).
    pub share: Vec<f64>,
}

/// Kinematics of one trench (`SimState::trench_kinematics`); speeds in cm/yr, positive
/// toward the overriding plate.
struct Trench {
    /// Youngest subducting floor (Myr) and thickest subducting crust (km) at the trench.
    slab_age: f32,
    slab_thick: f32,
    /// Unit tangent from the trench into the overriding plate.
    arcward: Vec3,
    /// Velocity of a neutral trench, whose overriding plate neither shortens nor extends:
    /// negative where the slab rolls back faster than the subducting plate drives it in.
    neutral_cm: f64,
    /// Trench velocity: negative where it retreats (rolls back) from the overriding plate.
    velocity_cm: f64,
    /// Shortening rate of the overriding plate: negative where it extends behind the arc.
    shortening_cm: f64,
}

/// Radius (cells) of the disc over which the direction across a plate boundary is averaged.
const BOUNDARY_NORMAL_CELLS: f64 = 4.0;

/// Share of the retroarc shortening that each ring of cells inland of the trench takes up (index:
/// distance in cells), on a mesh with cells `cell_km` wide. The belt is as wide on any planet.
fn retroarc_shares(cell_km: f64) -> Vec<f32> {
    let cell = cell_km / RETROARC_ZONE_KM;
    let end = RETROARC_START_ZONES + RETROARC_SHARES.len() as f64;
    let rings = (end / cell - 0.5).ceil() as usize;
    (0..=rings)
        .map(|ring| {
            let (near, far) = ((ring as f64 - 0.5) * cell, (ring as f64 + 0.5) * cell);
            let taken_up = RETROARC_SHARES.iter().enumerate().map(|(zone, share)| {
                let start = RETROARC_START_ZONES + zone as f64;
                share * (far.min(start + 1.0) - near.max(start)).max(0.0)
            });
            taken_up.sum::<f64>() as f32
        })
        .collect()
}

/// Trench motion from plate motions (cm/yr, positive toward the overriding plate).
#[derive(Clone, Copy, Debug, PartialEq)]
struct TrenchMotion {
    neutral_cm: f64,
    velocity_cm: f64,
    shortening_cm: f64,
}

impl TrenchMotion {
    /// Motion of a trench where the subducting plate moves toward it at `subducting_cm`, the
    /// overriding plate moves toward it at `advance_cm`, and the slab is `slab_age` Myr old.
    fn of(subducting_cm: f64, advance_cm: f64, slab_age: f32) -> Self {
        let rollback = TRENCH_ROLLBACK_CM
            * math::sqrt((f64::from(slab_age) / TRENCH_ROLLBACK_MATURE_MYR).clamp(0.0, 1.0));
        let neutral = TRENCH_SUBDUCTING_SHARE * subducting_cm - rollback;
        let upper = -advance_cm;
        Self {
            neutral_cm: neutral,
            velocity_cm: neutral + TRENCH_UPPER_PLATE_COUPLING * (upper - neutral),
            shortening_cm: (1.0 - TRENCH_UPPER_PLATE_COUPLING) * (neutral - upper),
        }
    }
}

impl Trench {
    /// Strength (0…1) of the slab's rollback, which sucks the overriding plate toward the
    /// trench (Forsyth & Uyeda 1975; Elsasser 1971): none where the subducting plate drives
    /// the trench forward.
    fn rollback_share(&self) -> f64 {
        (-self.neutral_cm / TRENCH_ROLLBACK_CM).clamp(0.0, 1.0)
    }

    /// Strength (0…1) of the push back on an overriding plate that shortens against its
    /// trench: the thickened margin resists further convergence (Iaffaldano et al. 2006 for
    /// the Andes), as continental collisions do at a larger scale.
    fn shortening_share(&self) -> f64 {
        (self.shortening_cm / FULL_RESISTANCE_SHORTENING_CM).clamp(0.0, 1.0)
    }
}

/// Per-plate area totals (steradians) and area-weighted centroid sums.
struct PlateStats {
    area: Vec<f64>,
    cont_area: Vec<f64>,
    cont_c: Vec<Vec3>,
    all_c: Vec<Vec3>,
}

pub type Mat3 = [[f64; 3]; 3];

/// The stages of [`SimState::step_observed`], in the order they run.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StepStage {
    Advect,
    Interact,
    Regularize,
    Surface,
    PlateEvents,
}

pub const IDENTITY: Mat3 = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];

/// Least time (Myr) between resamplings of the reference crust (it is also resampled after plate
/// events); a step that does not divide it makes the time longer.
const RESAMPLE_MYR: f64 = 10.0;
/// Time (Myr) between checks for small continental pieces to drown.
const SHARD_CHECK_MYR: f64 = 10.0;

/// Relaxation time (Myr) of thickened crust by lower-crustal flow and gravitational
/// spreading. Most thinning of ranges comes from erosion (`surface`); this was 85 Myr when
/// it stood in for erosion too.
const LOWER_CRUST_FLOW_MYR: f64 = 250.0;
/// Relaxation time (Myr) of an orogen's thickened crust with no convergence within reach (8 cells):
/// a belt whose collision or subduction has stopped collapses and is planed down within a
/// few hundred Myr (old orogens such as the Appalachians or Urals keep only modest roots).
/// With the 250 Myr flow alone, mean continental thickness crept from 36 to 46 km over
/// 3 Gyr and long timelines ended with half the land above 1 km. 70 Myr (80 before the
/// R18 calibration) keeps post-orogenic relief decaying with a 30–100 Myr half-life.
const IDLE_BELT_FLOW_MYR: f64 = 70.0;
/// Slab length (km) at which arc magmatism starts: the slab tip reaches the ≈ 100 km depth
/// beneath volcanic fronts (Syracuse & Abers 2006) at a typical 40–45° dip.
const ARC_ONSET_SLAB_KM: f64 = 150.0;
/// Slab length (km) at which a new arc is mature: about 3 and 8 Myr after initiation at
/// 5 cm/yr, as at Izu–Bonin–Mariana, where the forearc spread and erupted boninites for
/// ≈ 5–7 Myr before a normal arc formed (Stern 2004).
const ARC_MATURE_SLAB_KM: f64 = 400.0;
/// Slab length (km) at which slab pull is full: the slab hangs through the upper mantle to
/// 660 km depth at a dip of ≈ 60°.
const FULL_PULL_SLAB_KM: f64 = 760.0;
/// How long (Myr, rounded up to whole steps) the first continent of the sinking plate to reach an
/// ocean trench blocks it before the floor in front sinks beneath the continent instead: slabs
/// break off or reverse 2.5–4.5 Myr after a collision on average (Gün et al. 2024).
const JAM_MYR: f64 = 4.0;
/// A trench idle for this long (Myr) has lost its slab; convergence there restarts a new arc.
const TRENCH_MEMORY_MYR: f64 = 10.0;
const KM_PER_MYR_PER_CM_PER_YR: f64 = 10.0;

/// Magmatic thickening (km/Myr at 5 cm/yr convergence) of a continental arc by cell from the
/// trench: ≈ 60 km³ per km of margin per Myr, inside the 30–90 of arcs on Earth (Scholl & von
/// Huene 2009; Jicha & Jagoutz 2015). Above 5 cm/yr it follows the square root of the
/// convergence rate (≈ 86 at 10 cm/yr). Below that it also fades to nothing at 1.5 cm/yr, so
/// margins slower than ≈ 3.5 cm/yr fall under Earth's range (≈ 44, 19 and 2 at 4, 3 and
/// 2 cm/yr). Shortening behind the arc is separate (`RETROARC_SHARES`).
const ARC_PROFILE: [f32; 5] = [0.0, 0.03, 0.225, 0.21, 0.08];
/// Relaxation time (Myr) of an arc's thick crust once subduction beneath it has stopped.
const RELIC_ARC_MYR: f64 = 45.0;
/// Share of distal (far-field, flat-slab, retroarc) shortening a craton takes compared with a
/// mobile belt (orogen or rift crust, weight 1): the thick, cold, depleted keel is far stronger,
/// so the strain localizes in the belts around it (Lenardic et al. 2003). Ordinary continental
/// crust takes a noise-patchy share from 0 to 1.
const CRATON_WEAKNESS: f32 = 0.1;

/// Oceanic crust thicker than this (km) in an arc is island-arc crust and counts as continental.
const ISLAND_ARC_KM: f32 = 14.0;

/// Thick oceanic crust on the overriding plate that the arc did not build (an oceanic plateau
/// or hotspot ridge) joins the arc crust only in the forearc, within this many cells of the
/// convergent boundary; farther behind the trench it stays an oceanic plateau.
const ACCRETION_HOPS: u8 = 1;

/// Myr ordinary continental crust must stay free of tectonothermal events to become craton:
/// lithospheric thermal thickness grows ≈ 0.04 km per Myr of tectono-thermal age from ≈ 94 km
/// (Artemieva 2006) and reaches the ≈ 150 km of a cratonic root (Pearson et al. 2021) after
/// ≈ 1.4 Gyr.
const CRATON_STABLE_MYR: f32 = 1400.0;

/// Thinnest crust (km) that can become craton: stable shields and platforms carry ≈ 40 km,
/// while stretched margins are thinner than 30 km.
const CRATON_MIN_KM: f32 = 30.0;

/// Whether a parcel's lithosphere is disturbed this step: belt, arc, rift or ocean crust, the
/// reach of an active margin, a plate boundary, or an eruption.
fn tectonothermal_event(
    crust: CrustType,
    in_active_margin: bool,
    on_boundary: bool,
    erupted: bool,
) -> bool {
    !matches!(crust, CrustType::Continental | CrustType::Craton)
        || in_active_margin
        || on_boundary
        || erupted
}

/// Continental crust thinner than this (km) breaks up into ocean floor ([`breaks_up`]).
const OVER_THINNED_KM: f32 = 18.0;

/// Whether continental crust `thick` km thick gives way to ocean floor: rifted crust by
/// stretching, wherever it stands (Afar, volcanic margins), other crust once it has also
/// sunk below the sea. Land that erosion has thinned has not been stretched and stays
/// continental. Island-arc crust goes only below `ISLAND_ARC_KM`, so arcs keep maturing.
/// `rifted` is whether the crust was a rift before it relaxed in this step, which includes
/// crust that a back-arc has just stretched.
#[inline]
fn breaks_up(crust: u8, rifted: bool, thick: f32, above_sea: bool) -> bool {
    let limit = if crust == CrustType::VolcanicArc as u8 {
        ISLAND_ARC_KM
    } else {
        OVER_THINNED_KM
    };
    thick < limit && (rifted || !above_sea)
}

/// Crust thicker than this (km) spreads under its own weight even while convergence goes
/// on: the hot, weak lower crust of a doubled orogen flows out sideways (gravitational
/// collapse, channel flow), so plateaus such as Tibet stall near 70 km.
const COLLAPSE_KM: f32 = 65.0;
/// Relaxation time (Myr) of crust above `COLLAPSE_KM`.
const COLLAPSE_MYR: f64 = 20.0;
/// Forearc crust removed by subduction erosion (km³ per km of trench per Myr) at
/// [`CONVERGENCE_REF_CM`]: about 36 at erosive margins (60 % of the ≈ 60 km³/km/Myr
/// recycled at non-collisional margins, Scholl & von Huene 2009), which make up about
/// three quarters of trench length (Clift & Vannucchi 2004).
const SUBDUCTION_EROSION_KM3_PER_KM_MYR: f64 = 30.0;
/// Subduction erosion acts on the margin cell and this many cells inland (≈ 100–200 km
/// of forearc).
const SUBDUCTION_EROSION_HOPS: u8 = 1;
/// Convergence rate (cm/yr) at which subduction erosion runs at its reference flux; it
/// scales linearly with convergence up to twice that.
const CONVERGENCE_REF_CM: f32 = 5.0;
/// Arc and orogen crust deeper than this (km, ≈ 1.4 GPa) turns to garnet pyroxenite or
/// eclogite, denser than the mantle, and founders (arclogite and lower-crust
/// delamination: Kay & Kay 1993, Ducea 2002, Jull & Kelemen 2001).
const FOUNDER_KM: f32 = 52.0;
/// E-folding time (Myr) of root foundering: eclogitization of dry lower crust is slow and
/// roots drip off in episodes, so the root is removed over tens of Myr, not at once.
const FOUNDER_MYR: f64 = 65.0;
/// Slab age (Myr) below which subduction under a continent starts to flatten, and the age
/// at which it is fully flat: young lithosphere is still buoyant.
const FLAT_SLAB_AGE_MYR: f64 = 16.0;
const FLAT_SLAB_FULL_AGE_MYR: f64 = 4.0;
/// Shortening rate (cm/yr) of the overriding plate, from the trench kinematics, at which a
/// buoyant slab starts to flatten and at which it is fully flat. Flat slabs need a buoyant
/// slab (young floor, plateau or ridge) and an overriding plate driven over it faster than
/// the trench can roll back (van Hunen et al. 2002, 2004; Manea et al. 2012); they sit under
/// the most strongly shortened Andean segments (Ramos & Folguera 2009) and underlie ≈ 10 %
/// of ocean–continent margins (Gutscher et al. 2000).
const FLAT_SLAB_SHORTENING_CM: [f64; 2] = [0.0, 2.0];
/// Shortening rate (cm/yr) of the overriding plate at which its thickened margin resists further
/// convergence with full strength. Upper plates moving toward the trench faster than it can
/// migrate are in compression behind the arc, those above a rolling-back trench in extension
/// (Lallemand et al. 2005; Heuret & Lallemand 2005); the Andes and the Altiplano grew as South
/// America advanced on a trench whose wide, old slab barely migrates (Oncken et al. 2006;
/// Schellart 2008), at ≈ 0.5–1.5 cm/yr of shortening.
const FULL_RESISTANCE_SHORTENING_CM: f64 = 1.5;
/// Trench kinematics (all speeds in cm/yr, positive toward the overriding plate). A neutral
/// trench, whose overriding plate neither shortens nor extends, moves at
/// `TRENCH_SUBDUCTING_SHARE · v_sub − v_roll` (Lallemand et al. 2008: Vt = 0.5 Vsub − 2.3
/// in HS3): a fast subducting plate drives its trench forward, while slab pull rolls it
/// back. `TRENCH_ROLLBACK_CM` is the rollback of a mature slab; younger, thinner slabs pull
/// less (negative buoyancy grows with plate thickness, ∝ √age, up to
/// `TRENCH_ROLLBACK_MATURE_MYR`).
const TRENCH_SUBDUCTING_SHARE: f64 = 0.5;
const TRENCH_ROLLBACK_CM: f64 = 2.3;
const TRENCH_ROLLBACK_MATURE_MYR: f64 = 50.0;
/// Share of the departure from that neutral motion the trench takes up by following the
/// overriding plate; the rest deforms the overriding plate (shortening when it advances on
/// the trench, back-arc extension when the trench rolls back from it). Half matches the
/// spread of back-arc rates against upper-plate motion (Heuret & Lallemand 2005).
const TRENCH_UPPER_PLATE_COUPLING: f64 = 0.5;
/// Back-arc extension acts this many cells behind the trench (≈ 300–650 km on the Draft
/// mesh, behind the arc), with these shares of the opening per hop.
const BACKARC_HOPS: [u8; 2] = [4, 6];
const BACKARC_PROFILE: [f64; 3] = [0.3, 0.4, 0.3];
/// Extension or shortening rate (cm/yr) that the strength of the overriding plate takes up
/// before it deforms behind the arc: slower departures leave the margin neutral (Heuret &
/// Lallemand 2005 class slower back-arc deformation as neutral).
const UPPER_PLATE_YIELD_CM: f64 = 0.5;
/// Retroarc shortening is shared over a belt of zones, each one cell of the history mesh wide on a
/// planet of Earth's radius: how many zones from the trench the belt starts, and the share of the
/// shortening that each takes up. It holds the fold-thrust belts behind the arc out to the
/// Subandean front (≈ 840 km from the trench).
const RETROARC_ZONE_KM: f64 = 111.589_147_687_801_88;
const RETROARC_START_ZONES: f64 = 2.5;
const RETROARC_SHARES: [f64; 5] = [0.04, 0.20, 0.32, 0.28, 0.16];
/// Share of an active belt's lower-crustal relaxation that flows sideways into thinner crust
/// of the same plate (channel flow widening plateaus: Bird 1991, Clark & Royden 2000); the
/// rest is lost from the column as before.
const LATERAL_FLOW_SHARE: f32 = 0.5;
/// Share of the smoothed uplift rate (`SimState::uplift`) kept per 2 Myr.
const UPLIFT_KEEP_PER_2MYR: f64 = 0.6;
/// Starts per Myr per 1000 km of plate boundary carrying floor `FOUNDER_AGE_SCALE_MYR`
/// older than `FOUNDER_AGE_MYR`. Calibrated together with `MIN_OLD_FLOOR_AREA` against the
/// 99th percentile of floor age (≈ 180 Myr on Earth, Müller et al. 2008) and the speed of the plates:
/// a tuned value without a source.
const INITIATION_RATE: f64 = 0.072;
/// Chance of a trench starting inside a plate relative to one starting on a plate boundary.
/// Most of the starts of the last 100 Myr were forced and lay near existing subduction zones
/// (Crameri et al. 2020).
const INTRAPLATE_WEAKNESS: f64 = 0.02;
/// Ocean floor younger than this (Myr) cannot start a subduction zone on its own: its pull
/// does not yet overcome the strength of the margin or fracture zone.
const FOUNDER_AGE_MYR: f64 = 100.0;
/// Smallest area (fraction of the sphere) either side of a new trench may have.
const MIN_FOUNDER_AREA: f64 = 0.003;
/// Smallest area (fraction of the sphere) of floor older than `OLD_FLOOR_MYR` that must sink for
/// a plate to split: only a plate with enough dense floor is torn by its weight.
const MIN_OLD_FLOOR_AREA: f64 = 0.004;
const OLD_FLOOR_MYR: f64 = 150.0;
/// Smallest area (fraction of the sphere) of a severed piece that goes on as a plate of its own:
/// about the Philippine Sea plate.
const SEVERED_PLATE_AREA: f64 = 0.01;
const MAX_PLATES: usize = 40;
/// Reach (cells) over which the direction of a new trench follows its weak zone.
const WEAK_ZONE_CELLS: f64 = 4.0;
/// Forced convergence (cm/yr) that starts a new trench and fades as the slab takes
/// over. Left undisturbed it adds up to about 500 km, well past the 100 km or so that turn a
/// fracture zone into a self-sustaining trench (Hall et al. 2003).
const INITIATION_PUSH_CM: f64 = 1.5;
/// Excess age (Myr) at which the foundering weight of old floor is one.
const FOUNDER_AGE_SCALE_MYR: f64 = 100.0;
/// Age step (Myr) between neighbouring ocean floor that marks a fracture zone, fossil ridge
/// or transform.
const AGE_CONTRAST_MYR: f32 = 30.0;

/// Thickest continental crust (km): doubled crust under the greatest collisional
/// plateaus (Tibet, ≈ 75–80 km).
pub const MAX_THICKNESS: f32 = 80.0;

#[derive(Clone, Debug, PartialEq, Default)]
pub struct CrustRef {
    pub plate: Vec<u16>,
    pub crust: Vec<u8>,
    pub age: Vec<f32>,
    pub thick: Vec<f32>,
    pub uplift: Vec<f32>,
    pub surf: Vec<f32>,
    pub sed: Vec<f32>,
    pub exhum: Vec<f32>,
    pub upl: Vec<f32>,
    pub stable_myr: Vec<f32>,
    pub strata: Vec<super::strata::Column>,
    pub volc: Vec<Volc>,
    /// Where each parcel lay (unit vector, to about half a meter) at the resample. Empty: at the
    /// cell centers.
    pub position: Vec<[f32; 3]>,
}

impl CrustRef {
    fn parcel_position(&self, mesh: &SphereMesh, parcel: usize) -> Vec3 {
        self.position
            .get(parcel)
            .map_or(mesh.points[parcel], |at| at.map(f64::from))
    }

    /// The parcel nearest to `point` (the search over the mesh starts at cell `start`).
    fn nearest_parcel(&self, mesh: &SphereMesh, point: Vec3, start: u32) -> u32 {
        let cell = mesh.walk(point, start);
        if self.position.is_empty() {
            return cell;
        }
        let closeness = |parcel: u32| math::dot(self.parcel_position(mesh, parcel as usize), point);
        let mut best = (closeness(cell), cell);
        for &neighbor in mesh.neighbors(cell as usize) {
            let close = closeness(neighbor);
            if close > best.0 {
                best = (close, neighbor);
            }
        }
        best.1
    }
}

/// Which parcel each cell shows while hidden parcels are given room.
struct Passing {
    source: Vec<u32>,
    plate: Vec<u16>,
    /// Cells that show a copy.
    spare: Vec<bool>,
    /// Where each parcel lies now.
    position: Vec<Vec3>,
    seen_for: Vec<(u32, bool)>,
    /// Cells reached, each with the link before it.
    chain: Vec<(usize, Option<usize>)>,
}

impl Passing {
    /// Shows a hidden parcel by passing parcels of its plate on from cell to cell until the last
    /// takes a cell that shows a copy or, where plates converge, one of the plate below.
    fn make_room(
        &mut self,
        mesh: &SphereMesh,
        st: &SimState,
        parcel: usize,
        keep_coasts: bool,
    ) -> bool {
        let reach = math::cos(PARCEL_REACH * mesh.spacing);
        let plate = st.reference.plate[parcel];
        let kind = |parcel: u32| is_cont(st.reference.crust[parcel as usize]);
        let mark = (parcel as u32, keep_coasts);
        let farthest = if keep_coasts {
            SHIFT_SEARCH_CELLS
        } else {
            FAR_SEARCH_CELLS
        };
        self.chain.clear();
        let mut below = None;
        let mut taker = None;
        // Breadth first, so the fewest parcels move.
        let mut next: Option<usize> = None;
        'search: loop {
            let (giver, around) = match next {
                None => (
                    parcel as u32,
                    mesh.walk(self.position[parcel], parcel as u32) as usize,
                ),
                Some(link) if link < self.chain.len() => {
                    let cell = self.chain[link].0;
                    (self.source[cell], cell)
                }
                Some(_) => break,
            };
            let from = self.position[giver as usize];
            for &c in std::iter::once(&(around as u32)).chain(mesh.neighbors(around)) {
                let c = c as usize;
                let shown = self.source[c];
                if shown == u32::MAX
                    || self.seen_for[c] == mark
                    || (keep_coasts && self.plate[c] != plate)
                    || math::dot(from, mesh.points[c]) <= reach
                {
                    continue;
                }
                if self.plate[c] != plate {
                    if !keep_coasts
                        && below.is_none()
                        && st.overrides(giver, shown)
                        && gap_opening(mesh, st, c) <= 0.0
                    {
                        below = Some((c, next));
                    }
                    continue;
                }
                if self.chain.len() >= farthest || (keep_coasts && kind(giver) != kind(shown)) {
                    continue;
                }
                self.seen_for[c] = mark;
                self.chain.push((c, next));
                if self.spare[c] {
                    taker = Some(self.chain.len() - 1);
                    break 'search;
                }
            }
            if self.chain.len() >= farthest && (keep_coasts || below.is_some()) {
                break;
            }
            next = Some(next.map_or(0, |link| link + 1));
        }
        if taker.is_none()
            && let Some((c, giver)) = below
        {
            self.chain.push((c, giver));
            self.plate[c] = plate;
            taker = Some(self.chain.len() - 1);
        }
        let Some(mut link) = taker else {
            return false;
        };
        self.spare[self.chain[link].0] = false;
        while let (c, Some(previous)) = self.chain[link] {
            self.source[c] = self.source[self.chain[previous].0];
            link = previous;
        }
        self.source[self.chain[link].0] = parcel as u32;
        true
    }
}

/// The parcels that lie in each cell now.
struct Lodgers {
    first: Vec<u32>,
    next: Vec<u32>,
}

impl Lodgers {
    fn of(mesh: &SphereMesh, st: &SimState) -> Self {
        let n = mesh.len();
        // Walks start from a cell that showed the parcel last.
        let mut shown_by: Vec<u32> = (0..n as u32).collect();
        for (c, &source) in st.src.iter().enumerate() {
            if let Some(cell) = shown_by.get_mut(source as usize) {
                *cell = c as u32;
            }
        }
        let cells: Vec<u32> = (0..n)
            .into_par_iter()
            .map(|parcel| mesh.walk(st.moved_parcel(mesh, parcel), shown_by[parcel]))
            .collect();
        let (mut first, mut next) = (vec![u32::MAX; n], vec![u32::MAX; n]);
        for (parcel, &cell) in cells.iter().enumerate() {
            next[parcel] = first[cell as usize];
            first[cell as usize] = parcel as u32;
        }
        Self { first, next }
    }

    fn nearest(&self, mesh: &SphereMesh, st: &SimState, c: usize, plate: u16) -> Option<u32> {
        let mut best: Option<(f64, u32)> = None;
        let mut parcel = self.first[c];
        while parcel != u32::MAX {
            if st.reference.plate[parcel as usize] == plate {
                let close = math::dot(st.moved_parcel(mesh, parcel as usize), mesh.points[c]);
                if best.is_none_or(|(other, _)| close > other) {
                    best = Some((close, parcel));
                }
            }
            parcel = self.next[parcel as usize];
        }
        best.map(|(_, parcel)| parcel)
    }
}

/// Farthest a parcel may lie from the center of the cell that holds it (cell spacings).
/// Beyond it the cell starts a new parcel at its center, so lookups among the direct neighbors
/// of the nearest cell find about 99 % of the parcels; `show_hidden_parcels` shows the rest.
const PARCEL_REACH: f64 = 1.5;
/// Most cells searched for one that shows a copy, to make room for a parcel no cell shows.
const SHIFT_SEARCH_CELLS: usize = 61;
/// The same for a parcel that found no room at first.
const FAR_SEARCH_CELLS: usize = 4 * SHIFT_SEARCH_CELLS;

/// Rotation matrix about unit `axis` by `ang` radians.
pub fn rot_matrix(axis: Vec3, ang: f64) -> Mat3 {
    let (s, c) = (math::sin(ang), math::cos(ang));
    let t = 1.0 - c;
    let [x, y, z] = axis;
    [
        [t * x * x + c, t * x * y - s * z, t * x * z + s * y],
        [t * x * y + s * z, t * y * y + c, t * y * z - s * x],
        [t * x * z - s * y, t * y * z + s * x, t * z * z + c],
    ]
}

fn mat_mul(a: &Mat3, b: &Mat3) -> Mat3 {
    let mut r = [[0.0; 3]; 3];
    for (i, row) in r.iter_mut().enumerate() {
        for (j, v) in row.iter_mut().enumerate() {
            *v = a[i][0] * b[0][j] + a[i][1] * b[1][j] + a[i][2] * b[2][j];
        }
    }
    r
}

#[inline]
fn mat_vec(m: &Mat3, v: Vec3) -> Vec3 {
    std::array::from_fn(|row| math::dot(m[row], v))
}

/// `Mᵀ·v` (inverse rotation).
fn mat_t_vec(m: &Mat3, v: Vec3) -> Vec3 {
    [
        m[0][0] * v[0] + m[1][0] * v[1] + m[2][0] * v[2],
        m[0][1] * v[0] + m[1][1] * v[1] + m[2][1] * v[2],
        m[0][2] * v[0] + m[1][2] * v[1] + m[2][2] * v[2],
    ]
}

/// Slab-pull gain (cm/yr per unit boundary torque at mantle heat 1).
const K_SLAB_CM_YR: f64 = 5.5;
/// Slab pull saturates at this age, like plate thickness on the depth–age curve.
const SLAB_SATURATION_MYR: f32 = 80.0;
/// Speed-cap factor for plates whose craton share exceeds [`CRATON_SLOW_SHARE`]
/// (Zahirovic et al. 2015: such plates have a median of 2.8 cm/yr).
const CRATON_SPEED_FACTOR: f64 = 0.8;
const CRATON_SLOW_SHARE: f64 = 0.25;
/// Floor of a plate's RMS sin θ about its pole, so a small plate spinning about its own
/// center cannot reach an unbounded angular speed.
const MIN_RMS_SIN: f64 = 0.3;
/// Outer bound on any plate's equatorial (angular) speed, kept from the pre-R10 kinematics.
const ANGULAR_CAP_CM_YR: f64 = 11.0;

/// The site of `sites` (`SimState::initiation_sites`) that `draw` (0…1) falls on, each taking up
/// a share of the range in proportion to its weight.
fn pick_site(sites: &[(usize, usize, f64)], draw: f64) -> Option<(usize, usize)> {
    let total: f64 = sites.iter().map(|site| site.2).sum();
    let mut passed = 0.0;
    sites
        .iter()
        .find(|site| {
            passed += site.2;
            passed >= draw * total
        })
        .or(sites.last())
        .map(|&(seed, toward, _)| (seed, toward))
}

/// Slab negative buoyancy grows with lithosphere thickness, ∝ √age, and saturates.
fn slab_weight(age_myr: f32) -> f64 {
    math::sqrt(f64::from(
        age_myr.clamp(0.0, SLAB_SATURATION_MYR) / SLAB_SATURATION_MYR,
    ))
}

/// RMS surface-speed cap (cm/yr) of a plate with continental fraction `cf` and craton share
/// `craton`: 20 cm/yr × mantle heat for oceanic plates, 10 above half continental.
fn speed_cap_cm_yr(cf: f64, craton: f64, mantle_heat: f64) -> f64 {
    let cap = mantle_heat * (20.0 - 10.0 * math::smoothstep(0.25, 0.5, cf));
    if craton > CRATON_SLOW_SHARE {
        cap * CRATON_SPEED_FACTOR
    } else {
        cap
    }
}

/// Adds `a · p pᵀ` to an area-weighted second moment stored as (xx, yy, zz, xy, xz, yz).
fn accumulate_moment(m: &mut [f64; 6], p: Vec3, a: f64) {
    m[0] += a * p[0] * p[0];
    m[1] += a * p[1] * p[1];
    m[2] += a * p[2] * p[2];
    m[3] += a * p[0] * p[1];
    m[4] += a * p[0] * p[2];
    m[5] += a * p[1] * p[2];
}

/// RMS of sin θ over a plate of `area` with second moment `m`, θ measured from the pole of
/// `w`: a plate rotating at |w| has RMS surface speed |w| · R · rms_sin. Floored at
/// [`MIN_RMS_SIN`].
fn rms_sin_about(m: &[f64; 6], area: f64, w: Vec3) -> f64 {
    let om = math::len(w);
    if om <= 0.0 || area <= 0.0 {
        return 1.0;
    }
    let u = math::scale(w, 1.0 / om);
    let q = m[0] * u[0] * u[0]
        + m[1] * u[1] * u[1]
        + m[2] * u[2] * u[2]
        + 2.0 * (m[3] * u[0] * u[1] + m[4] * u[0] * u[2] + m[5] * u[1] * u[2]);
    math::sqrt((1.0 - q / area).max(0.0)).max(MIN_RMS_SIN)
}

#[cfg(test)]
mod kinematics_tests {
    use super::*;

    fn rms_sin_of(mesh: &SphereMesh, inside: impl Fn(Vec3) -> bool, w: Vec3) -> f64 {
        let mut m = [0.0; 6];
        let mut area = 0.0;
        for c in 0..mesh.len() {
            if inside(mesh.points[c]) {
                accumulate_moment(&mut m, mesh.points[c], mesh.area[c]);
                area += mesh.area[c];
            }
        }
        rms_sin_about(&m, area, w)
    }

    #[test]
    fn rms_sin_matches_analytic_cap_and_band() {
        let mesh = SphereMesh::build(40_000, Key(11), 0.4, 1);
        let z = [0.0, 0.0, 1.0];
        let alpha: f64 = 0.9;
        let ca = math::cos(alpha);
        let cap = math::sqrt((2.0 / 3.0 - ca + ca * ca * ca / 3.0) / (1.0 - ca));
        let got = rms_sin_of(&mesh, |p| p[2] > ca, z);
        assert!((got / cap - 1.0).abs() < 0.02, "cap {got} vs {cap}");
        let sb: f64 = 0.4;
        let band = math::sqrt(1.0 - sb * sb / 3.0);
        let got = rms_sin_of(&mesh, |p| p[2].abs() < sb, z);
        assert!((got / band - 1.0).abs() < 0.02, "band {got} vs {band}");
        let tiny = rms_sin_of(&mesh, |p| p[2] > 0.999, z);
        assert_eq!(tiny, MIN_RMS_SIN);
    }

    #[test]
    fn continental_plates_are_capped_at_ten() {
        assert_eq!(speed_cap_cm_yr(0.0, 0.0, 1.0), 20.0);
        assert_eq!(speed_cap_cm_yr(0.8, 0.0, 1.0), 10.0);
        assert_eq!(speed_cap_cm_yr(0.8, 0.3, 1.0), 8.0);
        assert!(slab_weight(0.0) == 0.0 && slab_weight(200.0) == 1.0);
        assert!((slab_weight(20.0) - 0.5).abs() < 1e-12);
    }
}

/// Parameters fixed for a run (derived from config).
#[derive(Clone, Debug)]
pub struct SimParams {
    pub dt: f64,
    pub radius_km: f64,
    pub g_rel: f64,
    pub mantle_heat: f64,
    pub co2_tectonic: bool,
    pub co2_base: f64,
    /// Mantle melt (CO₂ degassing) factor from secular cooling (`secular`; 1 = today).
    pub degas: f64,
    /// The run's config (carbon-cycle climate, secular cooling).
    pub world: std::sync::Arc<crate::config::WorldConfig>,
}

impl SimParams {
    pub(super) fn units(&self) -> Units {
        Units::new(self.g_rel as f32)
    }

    pub fn from_config(cfg: &crate::config::WorldConfig) -> Self {
        Self {
            dt: cfg.timeline.step_myr.clamp(0.5, 10.0),
            radius_km: cfg.planet.radius_km(),
            g_rel: cfg.planet.g_rel(),
            mantle_heat: cfg.tectonics.mantle_heat.clamp(0.1, 4.0),
            co2_tectonic: cfg.atmosphere.co2_evolution == crate::config::Co2Evolution::Tectonic,
            co2_base: cfg.atmosphere.co2_ppm,
            degas: 1.0,
            world: std::sync::Arc::new(cfg.clone()),
        }
    }
}

/// Per-cell boundary classification shared by the sim and Phase F upsampling.
pub struct BoundaryInfo {
    pub kind: Vec<u8>,
    /// Unit tangent of relative motion across the boundary (zero if none).
    pub dir: Vec<Vec3>,
    /// Closing rate in cm/yr (positive = convergent).
    pub closing_cm: Vec<f32>,
    /// For convergent cells: is the plate across the boundary continental?
    pub across_cont: Vec<bool>,
}

pub fn classify_boundaries(mesh: &SphereMesh, st: &SimState, radius_km: f64) -> BoundaryInfo {
    let n = mesh.len();
    let res: Vec<(u8, Vec3, f32, bool)> = (0..n)
        .into_par_iter()
        .map(|c| {
            let pc = mesh.points[c];
            let a = st.plate[c];
            let mut best: (u8, Vec3, f32, bool) = (Boundary::None as u8, [0.0; 3], 0.0, false);
            let mut best_mag = 0.0;
            for &nb in mesh.neighbors(c) {
                let nb = nb as usize;
                let b = st.plate[nb];
                if b == a {
                    continue;
                }
                let va = st.plates[a as usize].velocity(pc);
                let vb = st.plates[b as usize].velocity(pc);
                let rel = math::sub(vb, va);
                let to_n = math::sub(mesh.points[nb], pc);
                let dir = math::normalize(math::sub(to_n, math::scale(pc, math::dot(to_n, pc))));
                let normal = math::dot(rel, dir); // < 0: neighbour moves toward c
                let tang = math::len(math::sub(rel, math::scale(dir, normal)));
                let mag = math::len(rel);
                if mag < best_mag {
                    continue;
                }
                best_mag = mag;
                let closing = rad_per_myr_to_cm_per_yr(-normal, radius_km) as f32;
                let kind = if normal.abs() < 0.5 * tang {
                    Boundary::Transform
                } else if normal < 0.0 {
                    let me_cont = is_cont(st.crust[c]);
                    let nb_cont = is_cont(st.crust[nb]);
                    let i_sink = !me_cont
                        && if nb_cont {
                            !st.is_jammed(a, b)
                        } else {
                            st.sinks_under(c, nb)
                        };
                    if i_sink {
                        Boundary::Subduction
                    } else {
                        Boundary::Convergent
                    }
                } else {
                    Boundary::Divergent
                };
                let rd = if mag > 0.0 {
                    math::scale(rel, 1.0 / mag)
                } else {
                    [0.0; 3]
                };
                best = (kind as u8, rd, closing, is_cont(st.crust[nb]));
            }
            best
        })
        .collect();
    let mut info = BoundaryInfo {
        kind: Vec::with_capacity(n),
        dir: Vec::with_capacity(n),
        closing_cm: Vec::with_capacity(n),
        across_cont: Vec::with_capacity(n),
    };
    for (k, d, cl, ac) in res {
        info.kind.push(k);
        info.dir.push(d);
        info.closing_cm.push(cl);
        info.across_cont.push(ac);
    }
    info
}

/// Result of advecting one cell.
#[derive(Clone, Copy)]
struct Cell {
    plate: u16,
    crust: u8,
    age: f32,
    thick: f32,
    uplift: f32,
    surf: f32,
    sed: f32,
    exhum: f32,
    upl: f32,
    stable_myr: f32,
    src: u32,
    /// Gap cell whose stratigraphy and volcanic record it takes from the previous step's
    /// state (itself when a gap persists, a neighbour when one fills it); `u32::MAX` if none.
    fill: u32,
}

impl SimState {
    pub fn alive_plates(&self) -> usize {
        self.plates.iter().filter(|p| p.alive).count()
    }

    /// Which of two converging ocean cells sinks: the one whose plate already sinks beneath the
    /// other's ocean floor, so a trench keeps one direction along its length, or the older floor
    /// where neither plate has started to sink.
    fn sinks_under(&self, c: usize, nb: usize) -> bool {
        self.ocean_trench_side(self.plate[nb], self.plate[c])
            .unwrap_or(self.age[c] > self.age[nb])
    }

    /// Whether the parcel that `c` shows lies in `c`, and not in a cell nearby.
    fn shows_its_own_ground(&self, mesh: &SphereMesh, c: usize) -> bool {
        let parcel = self.src[c];
        parcel == u32::MAX
            || mesh.walk(self.moved_parcel(mesh, parcel as usize), c as u32) == c as u32
    }

    /// Whether parcel `upper` of the reference stays on top where it meets `lower`.
    fn overrides(&self, upper: u32, lower: u32) -> bool {
        let (rf, top, bottom) = (&self.reference, upper as usize, lower as usize);
        let score = |s: usize| {
            if is_cont(rf.crust[s]) {
                1.0e6 + f64::from(rf.thick[s])
            } else {
                -f64::from(rf.age[s])
            }
        };
        let trench = (!is_cont(rf.crust[top]) && !is_cont(rf.crust[bottom]))
            .then(|| self.ocean_trench_side(rf.plate[top], rf.plate[bottom]))
            .flatten();
        trench.unwrap_or(score(top) > score(bottom))
    }

    /// Whether plate `a` overrides plate `b` where their ocean floors meet, or `None` where no
    /// trench between them has a direction yet.
    fn ocean_trench_side(&self, a: u16, b: u16) -> Option<bool> {
        let overrides = self.sinks_beneath_ocean(a, b);
        (overrides != self.sinks_beneath_ocean(b, a)).then_some(overrides)
    }

    fn sinks_beneath_ocean(&self, over: u16, sub: u16) -> bool {
        self.subduction_zones
            .get(&(over, sub))
            .is_some_and(|zone| zone.beneath_ocean)
    }

    /// Whether a continent of `sub` blocks the ocean trench beneath `over`.
    fn is_jammed(&self, over: u16, sub: u16) -> bool {
        self.jams
            .get(&(over, sub))
            .is_some_and(|&stuck_myr| stuck_myr < JAM_MYR - 1e-6)
    }

    /// Whether continental cell `c` is stuck in an ocean trench of a neighboring plate.
    fn sticks_in_a_trench(&self, mesh: &SphereMesh, c: usize) -> bool {
        is_cont(self.crust[c])
            && mesh.neighbors(c).iter().any(|&nb| {
                let nb = nb as usize;
                !is_cont(self.crust[nb]) && self.is_jammed(self.plate[nb], self.plate[c])
            })
    }

    /// Advances the clocks of ocean trenches that continents on the sinking plate have reached,
    /// unless the other plate already sinks beneath a margin of theirs. Each pair of plates has
    /// one clock, which starts with the first continent and runs until none is left in the trench.
    /// Once it reaches [`JAM_MYR`], floor in front of any continent there sinks beneath it, also
    /// of one that arrives later, and the whole trench turns if continents hold most of it at that
    /// moment.
    fn track_jams(&mut self, mesh: &SphereMesh, dt: f64) {
        let mut trenches: BTreeMap<(u16, u16), (f64, f64)> = BTreeMap::new();
        for c in 0..mesh.len() {
            let sub = self.plate[c];
            let mut closing: BTreeSet<u16> = BTreeSet::new();
            for &nb in mesh.neighbors(c) {
                let nb = nb as usize;
                let over = self.plate[nb];
                if over != sub && !is_cont(self.crust[nb]) && self.sinks_beneath_ocean(over, sub) {
                    let toward = tangent_to(mesh.points[c], mesh.points[nb]);
                    if self.convergence_across(mesh, c, toward) > 0.0 {
                        closing.insert(over);
                    }
                }
            }
            for over in closing {
                let (held, whole) = trenches.entry((over, sub)).or_default();
                *whole += mesh.area[c];
                if is_cont(self.crust[c]) {
                    *held += mesh.area[c];
                }
            }
        }
        trenches.retain(|&(over, sub), &mut (held, _)| {
            let has_own_trench = self.subduction_zones.contains_key(&(sub, over));
            held > 0.0 && (self.jams.contains_key(&(over, sub)) || !has_own_trench)
        });
        self.jams.retain(|pair, _| trenches.contains_key(pair));
        for (&(over, sub), &(held, whole)) in &trenches {
            let was_jammed = self.is_jammed(over, sub);
            self.jams
                .entry((over, sub))
                .and_modify(|stuck_myr| *stuck_myr += dt)
                .or_insert(0.0);
            if was_jammed && !self.is_jammed(over, sub) && held > 0.5 * whole {
                self.start_trench(sub, over);
            }
        }
    }

    /// Advances one full time step.
    pub fn step(&mut self, mesh: &SphereMesh, params: &SimParams, key: Key) {
        self.step_observed(mesh, params, key, |_, _| {});
    }

    /// Advances one full time step and hands the state to `observe` after each stage, so
    /// diagnostics can attribute changes in the crust to the process that made them.
    pub fn step_observed(
        &mut self,
        mesh: &SphereMesh,
        params: &SimParams,
        key: Key,
        mut observe: impl FnMut(StepStage, &SimState),
    ) {
        self.mantle_heat = params.mantle_heat;
        self.mantle_clock = super::secular::Clock::of(&params.world);
        let aged = super::secular::params_at(params, self.time_myr);
        let params = aged.as_ref().unwrap_or(params);
        let dt = params.dt;
        let k = key.child(self.step);
        let max_w = self
            .plates
            .iter()
            .filter(|p| p.alive)
            .map(PlateState::omega)
            .fold(0.0, f64::max);
        let nsub = ((max_w * dt) / (0.7 * mesh.spacing)).ceil().max(1.0) as u32;
        let mut volume = self.cont_volume(mesh);
        for _ in 0..nsub {
            self.advect(mesh, dt / f64::from(nsub));
        }
        self.show_hidden_parcels(mesh, dt);
        self.book(mesh, 0, &mut volume);
        observe(StepStage::Advect, self);
        self.interact(mesh, params, k);
        self.book(mesh, 2, &mut volume);
        observe(StepStage::Interact, self);
        self.regularize(mesh, params, k);
        self.book(mesh, 3, &mut volume);
        observe(StepStage::Regularize, self);
        super::surface::step(self, mesh, params);
        self.book(mesh, 4, &mut volume);
        observe(StepStage::Surface, self);
        self.write_back();
        let girdle = self.landmass_girdle(mesh, params.radius_km);
        self.track_supercontinent(mesh, &girdle, dt);
        self.update_kinematics(mesh, params, k);
        let changed = self.plate_events(mesh, params, k, &girdle);
        self.resample_when_due(mesh, dt, changed);
        self.book(mesh, 6, &mut volume);
        observe(StepStage::PlateEvents, self);
        self.step += 1;
        self.time_myr += dt;
    }

    /// Continental crust returned to the mantle. Subduction erosion grinds away the base of
    /// the forearc at ocean–continent margins (the margin cell and the next one inland),
    /// down to the stretched-margin profile, at a rate set by convergence speed; and
    /// thickened arc and orogen roots below [`FOUNDER_KM`] turn to eclogite and founder.
    fn lose_crust(
        &mut self,
        mesh: &SphereMesh,
        params: &SimParams,
        hop: &[u8],
        collide: &[bool],
        rate: &[f32],
        coast: &[u8],
    ) {
        let dt = params.dt;
        let width_km = mesh.spacing * params.radius_km;
        let forearc_cells = f32::from(SUBDUCTION_EROSION_HOPS + 1);
        let thin_ref = params
            .units()
            .load((SUBDUCTION_EROSION_KM3_PER_KM_MYR / width_km * dt) as f32);
        let ef = (1.0 - math::exp(-dt / FOUNDER_MYR)) as f32;
        for c in 0..mesh.len() {
            let ct = CrustType::from_u8(self.crust[c]);
            if !ct.is_continental() {
                continue;
            }
            let th = self.thick[c];
            let mut left = th;
            if hop[c] <= SUBDUCTION_EROSION_HOPS && !collide[c] {
                let floor = margin_target(coast[c], ct == CrustType::Craton);
                let speed = (rate[c] / CONVERGENCE_REF_CM).min(2.0);
                left -= (thin_ref * speed / forearc_cells).min((th - floor).max(0.0));
                self.ledger.flux[super::ledger::SUBDUCTION_EROSION] +=
                    f64::from(th - left) * mesh.area[c];
            }
            if matches!(ct, CrustType::VolcanicArc | CrustType::Orogen) && left > FOUNDER_KM {
                let founder = (left - FOUNDER_KM) * ef;
                left -= founder;
                self.ledger.flux[super::ledger::FOUNDERING] += f64::from(founder) * mesh.area[c];
            }
            self.thick[c] = left;
        }
    }

    /// Lower-crustal flow out of active belts (Bird 1991; Clark & Royden 2000): the
    /// thickness `outflow` (km) leaving each cell goes to continental neighbours of the
    /// same plate that are thinner, in proportion to the thickness step, so the volume is
    /// kept and the belt's plateau widens. Crust with no thinner neighbour keeps nothing.
    fn spread_lower_crust(&mut self, mesh: &SphereMesh, outflow: &[f32]) {
        let mut gain = vec![0f64; mesh.len()];
        for (c, &out) in outflow.iter().enumerate() {
            if out <= 0.0 {
                continue;
            }
            let th = self.thick[c];
            let step = |j: usize| (th - self.thick[j]).max(0.0);
            let receivers = || {
                mesh.neighbors(c)
                    .iter()
                    .map(|&j| j as usize)
                    .filter(|&j| self.plate[j] == self.plate[c] && is_cont(self.crust[j]))
            };
            let total: f32 = receivers().map(step).sum();
            if total <= 0.0 {
                continue;
            }
            let volume = f64::from(out) * mesh.area[c];
            for j in receivers() {
                gain[j] += volume * f64::from(step(j) / total);
            }
        }
        for (c, g) in gain.into_iter().enumerate() {
            if g > 0.0 {
                let added = (g / mesh.area[c]) as f32;
                self.thick[c] = (self.thick[c] + added).min(MAX_THICKNESS);
                self.ledger.relax_added += g;
            }
        }
    }

    fn cont_volume(&self, mesh: &SphereMesh) -> f64 {
        super::ledger::cont_volume(mesh, &self.crust, &self.thick)
    }

    /// Books the continental volume change since `volume` to ledger stage `stage`.
    fn book(&mut self, mesh: &SphereMesh, stage: usize, volume: &mut f64) {
        let now = self.cont_volume(mesh);
        self.ledger.stage[stage] += now - *volume;
        *volume = now;
    }

    /// A plate cut in two by another plate stops moving as one: the largest piece keeps the
    /// plate, other pieces of at least `SEVERED_PLATE_AREA` become plates of their own (Nazca
    /// from Farallon), and smaller ones join the neighbor they share most boundary with.
    fn separate_severed_plates(&mut self, mesh: &SphereMesh) {
        let mut seen = vec![false; mesh.len()];
        let mut pieces: BTreeMap<u16, Vec<(f64, Vec<usize>)>> = BTreeMap::new();
        for c in 0..mesh.len() {
            if seen[c] {
                continue;
            }
            let p = self.plate[c];
            let cells = self.flood_where(mesh, c, p as usize, math::PI, |_| true);
            let area = cells.iter().map(|&q| mesh.area[q]).sum();
            for &q in &cells {
                seen[q] = true;
            }
            pieces.entry(p).or_default().push((area, cells));
        }
        let mut crumbs = Vec::new();
        for (p, mut parts) in pieces {
            parts.sort_by(|a, b| b.0.total_cmp(&a.0).then(a.1[0].cmp(&b.1[0])));
            for (area, cells) in parts.into_iter().skip(1) {
                if area >= SEVERED_PLATE_AREA * 4.0 * math::PI && self.alive_plates() < MAX_PLATES {
                    let id = self.split_plate(p);
                    for c in cells {
                        self.plate[c] = id;
                    }
                } else {
                    crumbs.push((p, cells));
                }
            }
        }
        for (p, cells) in crumbs {
            if let Some(neighbor) = self.main_neighbor(mesh, p, &cells) {
                for c in cells {
                    self.plate[c] = neighbor;
                }
            }
        }
    }

    /// The plate that shares the most boundary with `cells` of plate `p`.
    fn main_neighbor(&self, mesh: &SphereMesh, p: u16, cells: &[usize]) -> Option<u16> {
        let mut shared: BTreeMap<u16, usize> = BTreeMap::new();
        for &c in cells {
            for &nb in mesh.neighbors(c) {
                let q = self.plate[nb as usize];
                if q != p {
                    *shared.entry(q).or_insert(0) += 1;
                }
            }
        }
        shared
            .into_iter()
            .max_by(|a, b| a.1.cmp(&b.1).then(b.0.cmp(&a.0)))
            .map(|(q, _)| q)
    }

    /// Adds a plate with the motion, rifting clock and slabs of `parent`.
    fn split_plate(&mut self, parent: u16) -> u16 {
        let whole = self.plates[parent as usize].clone();
        let id = self.new_plate(whole.w, whole.drive, whole.boost);
        self.plates[id as usize].born_myr = whole.born_myr;
        self.plates[id as usize].rift_prior_myr = whole.rift_prior_myr;
        self.inherit_subduction_zones(parent, id);
        id
    }

    /// Majority filter on plate ids: a cell almost surrounded by another plate joins it, unless
    /// that would hand the tip of a continent to a plate with only ocean floor there.
    /// Removes the cell-scale interleaving that resampling leaves along boundaries.
    fn smooth_plate_boundaries(&mut self, mesh: &SphereMesh) {
        let st = &*self;
        let relabel: Vec<(usize, u16)> = (0..mesh.len())
            .into_par_iter()
            .filter_map(|c| {
                let own = st.plate[c];
                let nbs = mesh.neighbors(c);
                let mut ids = [u16::MAX; 8];
                let mut cnt = [0u8; 8];
                let mut k = 0;
                let mut own_n = 0;
                for &nb in nbs {
                    let q = st.plate[nb as usize];
                    if q == own {
                        own_n += 1;
                        continue;
                    }
                    match ids[..k].iter().position(|&x| x == q) {
                        Some(i) => cnt[i] += 1,
                        None if k < ids.len() => {
                            ids[k] = q;
                            cnt[k] = 1;
                            k += 1;
                        }
                        None => {}
                    }
                }
                if own_n > 1 {
                    return None;
                }
                let (i, &m) = cnt[..k]
                    .iter()
                    .enumerate()
                    .max_by(|a, b| a.1.cmp(b.1).then(ids[b.0].cmp(&ids[a.0])))?;
                let joins = ids[i];
                let same_crust =
                    |&nb: &u32| st.plate[nb as usize] == joins && is_cont(st.crust[nb as usize]);
                let torn_off = is_cont(st.crust[c]) && !nbs.iter().any(same_crust);
                (m >= 4 && st.plates[joins as usize].alive && !torn_off).then_some((c, joins))
            })
            .collect();
        for (c, q) in relabel {
            self.plate[c] = q;
        }
    }

    fn resample_when_due(&mut self, mesh: &SphereMesh, dt: f64, plates_changed: bool) {
        self.since_resample_myr += dt;
        if plates_changed || self.since_resample_myr >= RESAMPLE_MYR - 1e-6 {
            self.separate_severed_plates(mesh);
            self.smooth_plate_boundaries(mesh);
            let position = self.parcel_positions(mesh);
            self.resample();
            self.reference.position = position
                .into_iter()
                .map(|at| at.map(|x| x as f32))
                .collect();
        }
    }

    /// Where the parcel of each cell lies now. Cells are filled from the nearest parcel, so
    /// taking the cell center instead would round every parcel's path to whole cells at each
    /// resample: coasts would blur, and an edge that moves less than half a cell between
    /// resamples would stand still. Of several cells that copied one parcel, the nearest keeps
    /// its position; the others start new parcels at their centers. New crust starts as far from
    /// its center as the crust of its plate beside it, so an opening gap fills at the right rate.
    fn parcel_positions(&self, mesh: &SphereMesh) -> Vec<Vec3> {
        let n = mesh.len();
        let moved: Vec<Vec3> = (0..n)
            .into_par_iter()
            .map(|c| match self.src[c] {
                u32::MAX => mesh.points[c],
                source => self.moved_parcel(mesh, source as usize),
            })
            .collect();
        let mut nearest: Vec<Option<(f64, usize)>> = vec![None; n];
        for (c, &at) in moved.iter().enumerate() {
            if let Some(holder) = nearest.get_mut(self.src[c] as usize) {
                let close = math::dot(at, mesh.points[c]);
                if holder.is_none_or(|(best, _)| close > best) {
                    *holder = Some((close, c));
                }
            }
        }
        let reach = math::cos(PARCEL_REACH * mesh.spacing);
        let holds = |c: usize| {
            matches!(nearest.get(self.src[c] as usize),
                Some(&Some((close, cell))) if cell == c && close > reach)
        };
        let shift_beside = |c: usize| {
            let (mut shift, mut count) = ([0.0; 3], 0.0);
            for &neighbor in mesh.neighbors(c) {
                let neighbor = neighbor as usize;
                if self.plate[neighbor] == self.plate[c] && holds(neighbor) {
                    let from_center = math::sub(moved[neighbor], mesh.points[neighbor]);
                    shift = math::add(shift, from_center);
                    count += 1.0;
                }
            }
            math::scale(shift, 1.0 / f64::max(count, 1.0))
        };
        (0..n)
            .map(|c| match self.src[c] {
                u32::MAX => math::normalize(math::add(mesh.points[c], shift_beside(c))),
                _ if holds(c) => moved[c],
                _ => mesh.points[c],
            })
            .collect()
    }

    /// Where the plate of a parcel of the reference crust has carried it.
    fn moved_parcel(&self, mesh: &SphereMesh, parcel: usize) -> Vec3 {
        let from = self.reference.parcel_position(mesh, parcel);
        let plate = usize::from(self.reference.plate[parcel]);
        self.rot
            .get(plate)
            .map_or(from, |rotation| mat_vec(rotation, from))
    }

    /// Makes the current crust the new Lagrangian reference.
    pub fn resample(&mut self) {
        self.reference = CrustRef {
            plate: self.plate.clone(),
            crust: self.crust.clone(),
            age: self.age.clone(),
            thick: self.thick.clone(),
            uplift: self.uplift.clone(),
            surf: self.surf.clone(),
            sed: self.sed.clone(),
            exhum: self.exhum.clone(),
            upl: self.upl.clone(),
            stable_myr: self.stable_myr.clone(),
            strata: self.strata.clone(),
            volc: self.volc.clone(),
            position: Vec::new(),
        };
        self.rot = vec![IDENTITY; self.plates.len()];
        self.src = (0..self.plate.len() as u32).collect();
        self.since_resample_myr = 0.0;
    }

    /// Persists per-step crust changes (ageing, thickening) into the reference cells.
    fn write_back(&mut self) {
        for c in 0..self.plate.len() {
            let s = self.src[c];
            if s == u32::MAX {
                continue;
            }
            let s = s as usize;
            if self.reference.plate[s] != self.plate[c] {
                continue;
            }
            self.reference.crust[s] = self.crust[c];
            self.reference.age[s] = self.age[c];
            self.reference.thick[s] = self.thick[c];
            self.reference.uplift[s] = self.uplift[c];
            self.reference.surf[s] = self.surf[c];
            self.reference.sed[s] = self.sed[c];
            self.reference.exhum[s] = self.exhum[c];
            self.reference.upl[s] = self.upl[c];
            self.reference.stable_myr[s] = self.stable_myr[c];
            if let (Some(&col), Some(r)) = (self.strata.get(c), self.reference.strata.get_mut(s)) {
                *r = col;
            }
            self.reference.volc[s] = self.volc[c];
        }
    }

    /// Makes room for most parcels that lie in a cell of their plate but that no cell shows. On a
    /// rigid plate about 1 % of the cells still show a copy, and about as many parcels stay hidden.
    fn show_hidden_parcels(&mut self, mesh: &SphereMesh, h: f64) {
        let n = mesh.len();
        let position: Vec<Vec3> = (0..n)
            .into_par_iter()
            .map(|parcel| self.moved_parcel(mesh, parcel))
            .collect();
        let mut shown_by: Vec<Option<(f64, usize)>> = vec![None; n];
        let mut spare = vec![false; n];
        for (c, &source) in self.src.iter().enumerate() {
            let parcel = source as usize;
            let Some(holder) = shown_by.get_mut(parcel) else {
                continue;
            };
            let close = math::dot(position[parcel], mesh.points[c]);
            match *holder {
                Some((best, _)) if best >= close => spare[c] = true,
                previous => {
                    if let Some((_, other)) = previous {
                        spare[other] = true;
                    }
                    *holder = Some((close, c));
                }
            }
        }
        let mut passing = Passing {
            source: self.src.clone(),
            plate: self.plate.clone(),
            spare,
            position,
            seen_for: vec![(u32::MAX, false); n],
            chain: Vec::with_capacity(SHIFT_SEARCH_CELLS),
        };
        let mut hidden: Vec<usize> = (0..n)
            .into_par_iter()
            .filter(|&parcel| {
                shown_by[parcel].is_none() && {
                    let cell = mesh.walk(passing.position[parcel], parcel as u32) as usize;
                    self.src[cell] != u32::MAX && self.plate[cell] == self.reference.plate[parcel]
                }
            })
            .collect();
        // Parcels are first passed on among crust of their own kind, which leaves coasts in place.
        for keep_coasts in [true, false] {
            hidden.retain(|&parcel| !passing.make_room(mesh, self, parcel, keep_coasts));
        }
        let Passing { source, spare, .. } = passing;
        for (c, parcel) in source.into_iter().enumerate() {
            if parcel != self.src[c] {
                self.show_parcel(c, parcel);
            }
        }
        // A copy beside a boundary that no parcel needs marks a gap where plates move apart.
        let gaps: Vec<(usize, Cell)> = (0..n)
            .into_par_iter()
            .filter(|&c| spare[c])
            .filter(|&c| gap_opening(mesh, self, c) > 0.0)
            .map(|c| (c, self.gap_cell(mesh, c, self.plate[c], h)))
            .collect();
        for (c, cell) in gaps {
            self.put(c, &cell, &[]);
        }
    }

    fn show_parcel(&mut self, c: usize, parcel: u32) {
        let from = &self.reference;
        let s = parcel as usize;
        self.src[c] = parcel;
        self.plate[c] = from.plate[s];
        self.crust[c] = from.crust[s];
        self.age[c] = from.age[s];
        self.thick[c] = from.thick[s];
        self.uplift[c] = from.uplift[s];
        self.surf[c] = from.surf[s];
        self.sed[c] = from.sed[s];
        self.exhum[c] = from.exhum[s];
        self.upl[c] = from.upl[s];
        self.stable_myr[c] = from.stable_myr[s];
        self.volc[c] = from.volc[s];
        if let (Some(column), Some(&source)) = (self.strata.get_mut(c), from.strata.get(s)) {
            *column = source;
        }
    }

    fn advect(&mut self, mesh: &SphereMesh, h: f64) {
        let n = mesh.len();
        if self.rot.len() < self.plates.len() {
            self.rot.resize(self.plates.len(), IDENTITY);
        }
        for (p, pl) in self.plates.iter().enumerate() {
            let om = pl.omega();
            if pl.alive && om > 0.0 {
                self.rot[p] = mat_mul(
                    &rot_matrix(math::scale(pl.w, 1.0 / om), om * h),
                    &self.rot[p],
                );
            }
        }
        let st = &*self;
        let rf = &self.reference;
        let lodgers = Lodgers::of(mesh, st);
        let cells: Vec<Cell> = (0..n)
            .into_par_iter()
            .map(|c| {
                let pc = mesh.points[c];
                // Candidate plates: own plate and neighbours' plates (sorted, unique).
                let mut cands = [u16::MAX; 16];
                let mut nc = 0usize;
                let mut push = |p: u16| {
                    if !cands[..nc].contains(&p) && nc < cands.len() {
                        cands[nc] = p;
                        nc += 1;
                    }
                };
                push(st.plate[c]);
                for &nb in mesh.neighbors(c) {
                    push(st.plate[nb as usize]);
                }
                cands[..nc].sort_unstable();
                let mut found = [(0u16, 0u32); 16];
                let mut nf = 0usize;
                // Beside a boundary a plate reaches as far as its parcels do: a cell belongs to a
                // plate with a parcel in it, and an open gap stays open while plates move apart.
                let beside_boundary = nc > 1;
                if beside_boundary {
                    for &p in &cands[..nc] {
                        if st.plates[p as usize].alive
                            && let Some(parcel) = lodgers.nearest(mesh, st, c, p)
                        {
                            found[nf] = (p, parcel);
                            nf += 1;
                        }
                    }
                }
                let stays_open = beside_boundary
                    && nf == 0
                    && st.src[c] == u32::MAX
                    && gap_opening(mesh, st, c) > 0.0;
                if nf == 0 && !stays_open {
                    for &p in &cands[..nc] {
                        if !st.plates[p as usize].alive {
                            continue;
                        }
                        let src = mat_t_vec(&st.rot[p as usize], pc);
                        // The parcel this cell showed last is seldom more than a cell away.
                        let start = match st.src[c] {
                            parcel if parcel != u32::MAX && st.plate[c] == p => parcel,
                            _ => c as u32,
                        };
                        let s = rf.nearest_parcel(mesh, src, start);
                        if rf.plate[s as usize] == p {
                            found[nf] = (p, s);
                            nf += 1;
                        }
                    }
                }
                let copy = |p: u16, s: usize| Cell {
                    plate: p,
                    crust: rf.crust[s],
                    age: rf.age[s],
                    thick: rf.thick[s],
                    uplift: rf.uplift[s],
                    surf: rf.surf[s],
                    sed: rf.sed[s],
                    exhum: rf.exhum[s],
                    upl: rf.upl[s],
                    stable_myr: rf.stable_myr[s],
                    src: s as u32,
                    fill: u32::MAX,
                };
                match nf {
                    0 => {
                        let keep = st.plate[c];
                        let plate = if st.plates[keep as usize].alive {
                            keep
                        } else {
                            cands[0]
                        };
                        st.gap_cell(mesh, c, plate, h)
                    }
                    1 => copy(found[0].0, found[0].1 as usize),
                    _ => {
                        // Overlap: the most buoyant crust stays on top, and between two ocean floors
                        // the one that overrides at their trench.
                        let mut wi = 0;
                        for i in 1..nf {
                            if st.overrides(found[i].1, found[wi].1) {
                                wi = i;
                            }
                        }
                        let (wp, ws) = (found[wi].0, found[wi].1 as usize);
                        let mut cell = copy(wp, ws);
                        for (i, &(_, ls)) in found[..nf].iter().enumerate() {
                            let ls = ls as usize;
                            if i == wi || !is_cont(rf.crust[ls]) || !is_cont(rf.crust[ws]) {
                                continue;
                            }
                            // Continental collision: crust stacks at a finite rate (capped), orogen forms.
                            cell.thick =
                                (cell.thick + 0.012 * h as f32 * rf.thick[ls]).min(MAX_THICKNESS);
                            cell.crust = CrustType::Orogen as u8;
                        }
                        cell
                    }
                }
            })
            .collect();
        // Columns of the cells that fill other gaps, read before any is overwritten.
        let filled: Vec<(usize, super::strata::Column)> = cells
            .iter()
            .enumerate()
            .filter(|(c, cell)| cell.fill != u32::MAX && cell.fill as usize != *c)
            .map(|(c, cell)| {
                let col = self
                    .strata
                    .get(cell.fill as usize)
                    .copied()
                    .unwrap_or_default();
                (c, col)
            })
            .collect();
        for (c, cell) in cells.iter().enumerate() {
            self.put(c, cell, &filled);
        }
    }

    /// What fills cell `c` where no crust lies.
    fn gap_cell(&self, mesh: &SphereMesh, c: usize, plate: u16, h: f64) -> Cell {
        let st = self;
        // Gap: ridge or rift. Continental crust is never created here: a
        // continent drifting off leaves ocean floor behind it (its trailing
        // crust would otherwise be copied into every gap and grow a ribbon
        // that heals back to full thickness), and only a continent torn
        // between two plates leaves a thinning rift.
        let nbs = mesh.neighbors(c);
        let cont_nb = nbs
            .iter()
            .filter(|&&nb| is_cont(st.crust[nb as usize]))
            .count();
        let torn = nbs
            .iter()
            .any(|&nb| st.plate[nb as usize] != plate && is_cont(st.crust[nb as usize]));
        if !torn && is_cont(st.crust[c]) && cont_nb + 1 >= nbs.len() {
            // Rounding hole inside one plate's continent: keep the crust.
            Cell {
                plate,
                crust: st.crust[c],
                age: st.age[c],
                thick: st.thick[c],
                uplift: st.uplift[c],
                surf: st.surf[c],
                sed: st.sed[c],
                exhum: st.exhum[c],
                upl: st.upl[c],
                stable_myr: st.stable_myr[c],
                src: u32::MAX,
                fill: u32::MAX,
            }
        } else if torn && is_cont(st.crust[c]) && cont_nb >= 3 && st.thick[c] * 0.8 > 20.0 {
            Cell {
                plate,
                crust: CrustType::Rift as u8,
                age: st.age[c],
                thick: (st.thick[c] - 1.5 * h as f32).max(15.0),
                uplift: 0.0,
                surf: st.surf[c],
                sed: st.sed[c],
                exhum: st.exhum[c],
                upl: st.upl[c],
                stable_myr: 0.0,
                src: u32::MAX,
                fill: u32::MAX,
            }
        } else if st.src[c] == u32::MAX
            && st.plate[c] == plate
            && st.crust[c] == CrustType::Oceanic as u8
        {
            // Still a gap since the last step: the crust that filled it keeps
            // ageing until the next resample makes it part of the reference.
            Cell {
                plate,
                crust: st.crust[c],
                age: st.age[c],
                thick: st.thick[c],
                uplift: st.uplift[c],
                surf: st.surf[c],
                sed: st.sed[c],
                exhum: st.exhum[c],
                upl: st.upl[c],
                stable_myr: st.stable_myr[c],
                src: u32::MAX,
                fill: c as u32,
            }
        } else {
            // New ocean floor only where the plates around the gap move apart.
            // Along a transform or a convergent boundary the gap is a
            // cell-scale rounding hole (paired with an overlap nearby), and
            // the neighbouring ocean floor fills it.
            let fill = (gap_opening(mesh, st, c) <= 0.0)
                .then(|| fill_source(mesh, st, c, plate))
                .flatten();
            match fill {
                Some(f) => Cell {
                    plate,
                    crust: CrustType::Oceanic as u8,
                    age: st.age[f],
                    thick: st.thick[f],
                    uplift: 0.0,
                    surf: st.surf[f],
                    sed: st.sed[f],
                    exhum: 0.0,
                    upl: 0.0,
                    stable_myr: 0.0,
                    src: u32::MAX,
                    fill: f as u32,
                },
                // Depth is independent of gravity at the reference thickness.
                None => Cell {
                    plate,
                    crust: CrustType::Oceanic as u8,
                    age: 0.0,
                    thick: OCEAN_THICKNESS,
                    uplift: 0.0,
                    surf: isostasy(CrustType::Oceanic as u8, OCEAN_THICKNESS, 0.0, 1.0),
                    sed: 0.0,
                    exhum: 0.0,
                    upl: 0.0,
                    stable_myr: 0.0,
                    src: u32::MAX,
                    fill: u32::MAX,
                },
            }
        }
    }

    /// Puts `cell` in place; `filled` holds the columns of the cells that filled gaps.
    fn put(&mut self, c: usize, cell: &Cell, filled: &[(usize, super::strata::Column)]) {
        self.plate[c] = cell.plate;
        self.crust[c] = cell.crust;
        self.age[c] = cell.age;
        self.thick[c] = cell.thick;
        self.uplift[c] = cell.uplift;
        self.surf[c] = cell.surf;
        self.sed[c] = cell.sed;
        self.exhum[c] = cell.exhum;
        self.upl[c] = cell.upl;
        self.stable_myr[c] = cell.stable_myr;
        // Stratigraphy follows the parcel (looked up here rather than carried in `Cell`):
        // copied crust takes its reference column, a rift or a persisting gap keeps its
        // own, a filled gap takes its neighbour's, new ocean floor starts bare.
        if self.strata.len() == self.plate.len() {
            if cell.fill != u32::MAX {
                if let Ok(i) = filled.binary_search_by_key(&c, |x| x.0) {
                    self.strata[c] = filled[i].1;
                }
            } else if cell.src != u32::MAX {
                self.strata[c] = self
                    .reference
                    .strata
                    .get(cell.src as usize)
                    .copied()
                    .unwrap_or_default();
            } else if !is_cont(cell.crust) {
                self.strata[c] = Default::default();
            }
        }
        // The volcanic record rides with the reference crust (kept out of `Cell` to keep
        // the advection pass lean): a rift gap keeps its own, new ocean floor has none.
        self.volc[c] = match cell.src {
            u32::MAX if cell.fill as usize == c || is_cont(cell.crust) => self.volc[c],
            u32::MAX => Volc::NONE,
            s => self.reference.volc[s as usize],
        };
        self.src[c] = cell.src;
    }

    fn interact(&mut self, mesh: &SphereMesh, params: &SimParams, key: Key) {
        let dt = params.dt;
        let units = params.units();
        let n = mesh.len();
        self.track_jams(mesh, dt);
        let info = classify_boundaries(mesh, self, params.radius_km);
        let before = self.thick.clone();
        let crust_before = self.crust.clone();
        let before_volume = self.cont_volume(mesh);

        // Arc and orogen growth: BFS (≤ 3 hops) into the overriding plate from convergent cells.
        let mut hop = vec![u8::MAX; n];
        let mut rate = vec![0f32; n];
        let mut collide = vec![false; n];
        // Flat-slab strength (0…1): buoyant ocean floor subducting fast under a continent
        // that is driven over it does not sink steeply but underplates it, so shortening
        // steps far inland (Laramide, Sierras Pampeanas) and the arc shuts off.
        let mut flat = vec![0f32; n];
        // Retroarc shortening rate (cm/yr): an overriding plate driven toward the trench
        // shortens and thickens its crust behind the arc (Andean retroarc fold-thrust
        // belts and the Altiplano), while a retreating one does not.
        let mut retro = vec![0f32; n];
        // Back-arc extension rate (cm/yr) of the overriding plate above a trench that rolls
        // back from it.
        let mut extension = vec![(0f32, [0.0; 3]); n];
        let mut frontier: Vec<usize> = Vec::new();
        let converges =
            |c: usize| info.kind[c] == Boundary::Convergent as u8 && info.closing_cm[c] > 0.2;
        for c in (0..n).filter(|&c| converges(c)) {
            collide[c] =
                is_cont(self.crust[c]) && (info.across_cont[c] || self.sticks_in_a_trench(mesh, c));
        }
        let trenches = self.trenches(mesh, params.radius_km, |c| converges(c) && !collide[c]);
        for c in 0..n {
            if converges(c) {
                hop[c] = 0;
                rate[c] = info.closing_cm[c].min(15.0);
                if let Some(trench) = &trenches[c] {
                    let at = mesh.area[c] * dt;
                    self.ledger.trench_area += at;
                    self.ledger.trench_velocity += trench.velocity_cm * at;
                    if trench.velocity_cm < 0.0 {
                        self.ledger.retreat_area += at;
                    }
                    if trench.shortening_cm < -UPPER_PLATE_YIELD_CM {
                        self.ledger.extending_area += at;
                        extension[c] = (
                            (-trench.shortening_cm - UPPER_PLATE_YIELD_CM) as f32,
                            trench.arcward,
                        );
                    } else if trench.shortening_cm > 0.0 {
                        self.ledger.shortening_area += at;
                    }
                    if is_cont(self.crust[c]) {
                        // Buoyant slab: very young lithosphere, or an oceanic plateau or
                        // hotspot track (thick plume crust) arriving at the trench.
                        let young = math::smoothstep(
                            FLAT_SLAB_AGE_MYR,
                            FLAT_SLAB_FULL_AGE_MYR,
                            f64::from(trench.slab_age),
                        );
                        let plateau = math::smoothstep(9.0, 16.0, f64::from(trench.slab_thick));
                        let overriding = math::smoothstep(
                            FLAT_SLAB_SHORTENING_CM[0],
                            FLAT_SLAB_SHORTENING_CM[1],
                            trench.shortening_cm,
                        );
                        flat[c] = (young.max(plateau)
                            * overriding
                            * math::smoothstep(2.0, 6.0, f64::from(rate[c])))
                            as f32;
                        retro[c] = (trench.shortening_cm - UPPER_PLATE_YIELD_CM).max(0.0) as f32
                            * (1.0 - flat[c]);
                    }
                }
                frontier.push(c);
            }
        }
        for c in 0..n {
            if hop[c] == 0 && !collide[c] && is_cont(self.crust[c]) {
                let at = mesh.area[c] * dt;
                self.ledger.margin_area += at;
                if flat[c] > 0.5 {
                    self.ledger.flat_area += at;
                }
            }
        }
        let mut mature = self.advance_subduction_zones(mesh, &info, &hop, &collide, dt);
        // Arcs reach 4 cells inland, retroarc shortening the width of its belt; collision and
        // flat-slab stress reach 8 (far-field intracontinental shortening, Tian Shan / Laramide
        // style).
        let belt = retroarc_shares(mesh.spacing * params.radius_km);
        let belt_reach = belt.len() as u8 - 1;
        for h in 1..=belt_reach.max(8) {
            let mut next = Vec::new();
            for &c in &frontier {
                let stress_reach = if collide[c] || flat[c] >= 0.05 { 8 } else { 4 };
                let shortening_reach = if retro[c] > 0.0 { belt_reach } else { 0 };
                let reach = shortening_reach.max(stress_reach);
                if h > reach {
                    continue;
                }
                for &nb in mesh.neighbors(c) {
                    let nb = nb as usize;
                    if hop[nb] == u8::MAX && self.plate[nb] == self.plate[c] {
                        hop[nb] = h;
                        rate[nb] = rate[c];
                        collide[nb] = collide[c];
                        flat[nb] = flat[c];
                        retro[nb] = retro[c];
                        mature[nb] = mature[c];
                        next.push(nb);
                    }
                }
            }
            frontier = next;
        }
        let mh = params.mantle_heat as f32;
        let cell_km = (mesh.spacing * params.radius_km) as f32;
        // Arc eruption rate (m/Myr): flux melting above the slab at ≈ 100 km depth.
        let mut arc_rate = vec![0f32; n];
        let widths_per_cm_yr = (KM_PER_MYR_PER_CM_PER_YR * dt) as f32 / cell_km;
        let shortening: Vec<Option<f32>> = (0..n)
            .map(|c| (hop[c] != u8::MAX && !collide[c]).then_some(retro[c] * widths_per_cm_yr))
            .collect();
        let retroarc = self.retroarc_strain(mesh, &hop, &shortening, &belt);
        for c in 0..n {
            if hop[c] == u8::MAX {
                continue;
            }
            if !collide[c] && hop[c] <= 4 {
                let h = hop[c] as usize;
                let w = if is_cont(self.crust[c]) {
                    [0.0, 0.0, 1.0, 0.6, 0.1][h] * (1.0 - flat[c])
                } else {
                    [0.0, 0.3, 0.7, 0.2, 0.0][h]
                };
                // Slow or oblique convergence barely melts the mantle wedge.
                let fast = math::smoothstep(1.0, 4.0, f64::from(rate[c])) as f32;
                arc_rate[c] =
                    volcanism::ARC_RATE * w * fast * (rate[c] / 5.0).min(2.0) * mh * mature[c];
            }
            let r = rate[c] / 5.0;
            let ct = CrustType::from_u8(self.crust[c]);
            let weak = || self.shortening_ease(mesh, c);
            let far = (collide[c] && hop[c] > 3) || (!collide[c] && hop[c] > 4);
            if far && !ct.is_continental() {
                continue;
            }
            let scale = r * dt as f32;
            // Growth (km) by ledger flux: index and amount of up to three parts. Shortening
            // thickens the crust in proportion to itself, and a hot mantle speeds it up only
            // through the convergence rate; arc magma adds a true thickness, more of it in a hot
            // mantle.
            let parts: [(usize, f32); 3] = if collide[c] && hop[c] > 3 {
                let g = [0.30, 0.27, 0.24, 0.20, 0.16][hop[c] as usize - 4] * weak();
                [(super::ledger::FAR_FIELD, g), (0, 0.0), (0, 0.0)]
            } else if collide[c] {
                // Continental collision: broad thickening peaking near the suture.
                let g = [0.70, 0.55, 0.32, 0.12][hop[c] as usize];
                [(super::ledger::SUTURE, g), (0, 0.0), (0, 0.0)]
            } else if ct.is_continental() {
                // Andean arc: volcanic belt 2–3 cells (≈ 150–350 km) inland of the trench
                // behind a lower forearc. Great ranges need fast convergence; slow or
                // oblique margins build only modest hills. A flat slab silences the arc
                // and moves the shortening inland; an advancing overriding plate shortens
                // the retroarc 3–6 cells inland.
                let h = hop[c] as usize;
                let arc = if h <= 4 {
                    ARC_PROFILE[h] * math::smoothstep(1.5, 5.0, f64::from(rate[c])) as f32
                        / r.sqrt()
                } else {
                    0.0
                };
                let fs = if (3..=8).contains(&h) {
                    [0.0, 0.0, 0.0, 0.10, 0.20, 0.22, 0.20, 0.16, 0.12][h] * weak()
                } else {
                    0.0
                };
                let ra = retroarc[c] * self.thick[c] / scale;
                [
                    (
                        super::ledger::ARC,
                        units.load(arc * mh * mature[c] * (1.0 - 0.7 * flat[c])),
                    ),
                    (super::ledger::FLAT_SLAB, fs * flat[c]),
                    (super::ledger::RETROARC, ra),
                ]
            } else if hop[c] <= 3 {
                // Intra-oceanic arc: grows slowly, so island arcs need long-lived subduction.
                let g = units.load([0.0, 0.10, 0.12, 0.03][hop[c] as usize] * mh * mature[c]);
                [(super::ledger::ARC, g), (0, 0.0), (0, 0.0)]
            } else {
                [(0, 0.0); 3]
            };
            let growth: f32 = parts.iter().map(|&(_, g)| g).sum::<f32>() * scale;
            let grown = (self.thick[c] + growth).min(MAX_THICKNESS);
            if ct.is_continental() && growth > 0.0 {
                let added = f64::from(grown - self.thick[c]) * mesh.area[c];
                for (flux, g) in parts {
                    self.ledger.flux[flux] += added * f64::from(g * scale / growth);
                }
            }
            self.thick[c] = grown;
            // Distal shortening builds intracontinental belts; it does not rework a craton,
            // whose keel survives (an arc or a suture at its margin, or collision overlap,
            // still turns it into belt crust), as Archean cratons have outlasted the belts
            // around them (Pearson et al. 2021).
            let distal = far || flat[c] > 0.5 || (hop[c] >= 4 && retro[c] > 0.0);
            if collide[c] {
                if ct.is_continental()
                    && self.thick[c] > 40.0
                    && !(ct == CrustType::Craton && distal)
                {
                    self.crust[c] = CrustType::Orogen as u8;
                }
            } else if ct == CrustType::Oceanic
                && self.thick[c] > ISLAND_ARC_KM
                && (before[c] <= ISLAND_ARC_KM || hop[c] <= ACCRETION_HOPS)
            {
                self.crust[c] = CrustType::VolcanicArc as u8; // island arc → accreted crust
            } else if ct.is_continental()
                && ct != CrustType::Orogen
                && self.thick[c] > 38.0
                && !(ct == CrustType::Craton && distal)
            {
                self.crust[c] = if distal {
                    CrustType::Orogen as u8
                } else {
                    CrustType::VolcanicArc as u8
                };
            }
        }

        self.extend_back_arcs(mesh, params.radius_km, dt, &extension, key);

        // Plumes thicken the crust right above them: intrusions under a continent, and on
        // the ocean floor a thick igneous root (Iceland, Hawaii ≈ 20–30 km) that stays with
        // the plate. Eruptions and the broader underplating are in `volcanism`.
        for (h, env) in volcanism::active_plumes(self, self.time_myr + dt) {
            let c = mesh.nearest(h, None) as usize;
            let target = if is_cont(self.crust[c]) {
                self.thick[c] + units.load(0.05 * (dt * env.min(2.0)) as f32)
            } else {
                units.thickened_floor(30.0)
            };
            self.thick[c] = self.thick[c].max(target).min(MAX_THICKNESS);
        }
        // Magmatism: arcs, plumes and rifts build volcanic piles on the parcels.
        volcanism::step(self, mesh, params, &arc_rate);

        let grown = self.cont_volume(mesh);
        self.ledger.stage[1] += grown - before_volume;
        self.ledger.stage[2] -= grown - before_volume;
        let hops = coast_hops(mesh, &self.crust);
        self.lose_crust(mesh, params, &hop, &collide, &rate, &hops);
        let lost = self.cont_volume(mesh);
        self.ledger.stage[5] += lost - grown;
        self.ledger.stage[2] -= lost - grown;

        // Continental crust relaxes toward a passive-margin profile (thinned, stretched
        // margins → shelves; thick, stable interiors), orogens erode, oceanic crust subsides.
        let ek = (1.0 - math::exp(-dt / LOWER_CRUST_FLOW_MYR)) as f32;
        let ek_idle = (1.0 - math::exp(-dt / IDLE_BELT_FLOW_MYR)) as f32;
        let ec = (1.0 - math::exp(-dt / COLLAPSE_MYR)) as f32;
        let ef = (1.0 - math::exp(-dt / 18.0)) as f32;
        let er = (1.0 - math::exp(-dt / RELIC_ARC_MYR)) as f32;
        let es = (1.0 - math::exp(-dt / 60.0)) as f32;
        let uplift_keep = math::pow(UPLIFT_KEEP_PER_2MYR, dt / 2.0);
        let (uplift_old, uplift_new) = (uplift_keep as f32, (1.0 - uplift_keep) as f32);
        let mut outflow = vec![0f32; n];
        for c in 0..n {
            let ct = CrustType::from_u8(self.crust[c]);
            if ct.is_continental() {
                let tgt = margin_target(hops[c], ct == CrustType::Craton);
                let th = self.thick[c];
                // Thickened crust is not relaxed here: surface processes erode it
                // (`surface::step`), so ranges wear down at rates set by relief, rock and
                // climate. Only a gentle lower-crustal flow remains for very thick crust.
                self.thick[c] = match ct {
                    CrustType::Rift => th,
                    CrustType::VolcanicArc if hop[c] == u8::MAX => {
                        // Relic arc: the hot, thick arc crust relaxes and subsides once
                        // subduction stops.
                        th + (tgt - th) * er
                    }
                    CrustType::Orogen | CrustType::VolcanicArc if th > tgt && hop[c] != u8::MAX => {
                        // Active belt: hot lower crust flows out sideways (above
                        // `COLLAPSE_KM` fast, below it slowly) into thinner crust of the
                        // same plate, so belts widen into plateaus.
                        let collapsed = th - (th - COLLAPSE_KM).max(0.0) * ec;
                        let left = collapsed - (collapsed - tgt) * ek;
                        outflow[c] = (th - left) * LATERAL_FLOW_SHARE;
                        left
                    }
                    CrustType::Orogen | CrustType::VolcanicArc => {
                        if th > tgt {
                            let th = th - (th - COLLAPSE_KM).max(0.0) * ec;
                            th - (th - tgt) * ek_idle
                        } else {
                            th + (tgt - th) * ef
                        }
                    }
                    _ => relax_stable(th, tgt, hops[c], ef, ek),
                };
                let relaxed = f64::from(self.thick[c] - th) * mesh.area[c];
                if relaxed > 0.0 {
                    self.ledger.relax_added += relaxed;
                } else {
                    self.ledger.relax_removed -= relaxed;
                }
                if ct == CrustType::VolcanicArc
                    && hop[c] == u8::MAX
                    && self.thick[c] < 38.0
                    && key.unit(c as u64, 12, 0) < dt / 30.0
                {
                    self.crust[c] = CrustType::Continental as u8;
                }
                if ct == CrustType::Orogen && self.thick[c] < 38.0 {
                    self.crust[c] = CrustType::Continental as u8;
                }
                if ct == CrustType::Rift
                    && info.kind[c] == Boundary::None as u8
                    && key.unit(c as u64, 11, 0) < dt / 40.0
                {
                    self.crust[c] = CrustType::Continental as u8;
                }
                let above_sea = self.surf[c] >= self.sea_level;
                let rifted = ct == CrustType::Rift;
                if breaks_up(self.crust[c], rifted, self.thick[c], above_sea) {
                    self.crust[c] = CrustType::Oceanic as u8;
                    self.age[c] = 0.0;
                }
            } else if self.thick[c] > OCEAN_THICKNESS {
                self.thick[c] -= (self.thick[c] - OCEAN_THICKNESS) * es;
            }
            self.age[c] += dt as f32;
            let dthick = ((self.thick[c] - before[c]) / dt as f32).max(0.0);
            self.uplift[c] =
                uplift_old * self.uplift[c] + uplift_new * dthick * 150.0 / params.g_rel as f32;
        }
        self.spread_lower_crust(mesh, &outflow);
        self.boundary = info.kind;
        self.stabilize(&crust_before, &hop, dt);

        // Long-term carbon cycle (`carbon`): steady-state CO₂ from outgassing vs. weathering.
        super::carbon::update(self, mesh, params);
    }

    /// Advances every parcel's tectonothermal clock and turns thick ordinary continental
    /// crust that has stayed quiet for `CRATON_STABLE_MYR` into craton: undisturbed
    /// lithosphere cools and grows a cratonic root (Artemieva 2006; Pearson et al. 2021).
    fn stabilize(&mut self, crust_before: &[u8], hop: &[u8], dt: f64) {
        for c in 0..self.crust.len() {
            let crust = CrustType::from_u8(self.crust[c]);
            let was = CrustType::from_u8(crust_before[c]);
            if tectonothermal_event(was, false, false, false)
                || tectonothermal_event(
                    crust,
                    hop[c] != u8::MAX,
                    self.boundary[c] != Boundary::None as u8,
                    self.volc[c].since <= 0.0,
                )
            {
                self.stable_myr[c] = 0.0;
                continue;
            }
            self.stable_myr[c] += dt as f32;
            if crust == CrustType::Continental
                && self.stable_myr[c] >= CRATON_STABLE_MYR
                && self.thick[c] >= CRATON_MIN_KM
            {
                self.crust[c] = CrustType::Craton as u8;
            }
        }
    }

    /// Keeps continental crust coherent: removes one-cell spurs and tiny shards left by
    /// resampling, fills notches and holes (curvature smoothing at the cell scale), and
    /// regulates total continental area toward its initial fraction by accreting or
    /// drowning coastal cells, so the land/ocean hypsometry stays bimodal. A surplus (arc
    /// growth adds crust) drowns the narrowest crust first: strips, spits and relic arc or
    /// orogen ribbons, measured by the continental share of the two-ring neighbourhood.
    /// Cratons and active margins never drown; broad coasts only slowly. (Drowning broad
    /// coasts evenly while arcs kept adding ribbons replaced compact continents by belts
    /// over ≈ 1 Gyr.)
    fn regularize(&mut self, mesh: &SphereMesh, params: &SimParams, key: Key) {
        let n = mesh.len();
        let total: f64 = mesh.area.iter().sum();
        let cont: f64 = (0..n)
            .filter(|&c| is_cont(self.crust[c]))
            .map(|c| mesh.area[c])
            .sum();
        let deficit = self.cont_target - cont / total;
        let rate = ((deficit.abs() / 0.01).min(2.0) * 0.15 * params.dt).min(1.0);
        let st = &*self;
        // 0 = keep, 1 = drown (→ ocean), 2 = accrete (→ continent).
        let ops: Vec<u8> = (0..n)
            .into_par_iter()
            .map(|c| {
                let p = st.plate[c];
                let nbs = mesh.neighbors(c);
                let (mut same, mut kc_same, mut kc_any) = (0usize, 0usize, 0usize);
                for &nb in nbs {
                    let nb = nb as usize;
                    let cn = is_cont(st.crust[nb]);
                    kc_any += usize::from(cn);
                    if st.plate[nb] == p {
                        same += 1;
                        kc_same += usize::from(cn);
                    }
                }
                let u = key.unit(c as u64, 41, 0);
                let ct = st.crust[c];
                // A coast is judged where its parcels lie: a cell that shows a parcel from a
                // cell nearby can look like a spur or a notch that the crust does not have.
                let coastal = if is_cont(ct) {
                    kc_any <= 1
                } else {
                    kc_same >= 2
                };
                if coastal && !st.shows_its_own_ground(mesh, c) {
                    return 0;
                }
                if is_cont(ct) {
                    let arc = ct == CrustType::VolcanicArc as u8;
                    if ct == CrustType::Rift as u8 || kc_any == nbs.len() {
                        return 0;
                    }
                    // One-cell spurs drown (island arcs excepted: they start as one cell).
                    if kc_any <= 1 && !arc {
                        return 1;
                    }
                    if deficit >= -0.002
                        || ct == CrustType::Craton as u8
                        || st.boundary[c] != Boundary::None as u8
                    {
                        return 0;
                    }
                    // Surplus: coastal crust subsides, narrowest first (spits, strips and
                    // relic island arcs before the coasts of broad continents).
                    let (mut k2, mut r2) = (0usize, 0usize);
                    for &a in nbs {
                        for &b in mesh.neighbors(a as usize) {
                            let b = b as usize;
                            if b != c && !nbs.contains(&(b as u32)) {
                                r2 += 1;
                                k2 += usize::from(is_cont(st.crust[b]));
                            }
                        }
                    }
                    let f2 = (kc_any + k2) as f64 / (nbs.len() + r2).max(1) as f64;
                    // Belts (orogens, arcs) go only as strips; their broad parts stay.
                    let belt = arc || ct == CrustType::Orogen as u8;
                    let w = if f2 < 0.45 {
                        1.0
                    } else if belt {
                        0.0
                    } else if f2 < 0.6 {
                        0.35
                    } else {
                        0.1
                    };
                    u8::from(u < rate * w)
                } else {
                    if same != nbs.len() || st.thick[c] > 12.0 {
                        return 0;
                    }
                    if kc_same >= 5
                        || (deficit > 0.0 && kc_same >= 4)
                        || (deficit > 0.002 && kc_same >= 3 && u < rate)
                        || (deficit > 0.01 && kc_same >= 2 && u < 0.25 * rate)
                    {
                        return 2;
                    }
                    0
                }
            })
            .collect();
        let mut drown = Vec::new();
        for (c, &op) in ops.iter().enumerate() {
            match op {
                1 => drown.push(c),
                2 => {
                    let (mut a, mut k) = (0.0f32, 0.0f32);
                    for &nb in mesh.neighbors(c) {
                        if is_cont(self.crust[nb as usize]) {
                            a += self.age[nb as usize];
                            k += 1.0;
                        }
                    }
                    self.crust[c] = CrustType::Continental as u8;
                    self.thick[c] = margin_target(1, false);
                    self.age[c] = a / k.max(1.0);
                    self.ledger.flux[super::ledger::ACCRETE] +=
                        f64::from(self.thick[c]) * mesh.area[c];
                }
                _ => {}
            }
        }
        // Shards: small continental pieces without an arc drown too.
        let checks_by = |time_myr: f64| (time_myr / SHARD_CHECK_MYR + 1e-6).floor();
        if checks_by(self.time_myr) > checks_by(self.time_myr - params.dt) {
            let (_, comps) = graph::components(mesh, |c| is_cont(self.crust[c]));
            for comp in comps {
                if comp.len() < 10
                    && !comp
                        .iter()
                        .any(|&c| self.crust[c as usize] == CrustType::VolcanicArc as u8)
                {
                    drown.extend(comp.iter().map(|&c| c as usize));
                }
            }
        }
        for c in drown {
            if is_cont(self.crust[c]) {
                self.ledger.flux[super::ledger::DROWN] += f64::from(self.thick[c]) * mesh.area[c];
            }
            self.crust[c] = CrustType::Oceanic as u8;
            self.thick[c] = OCEAN_THICKNESS;
            self.age[c] = 40.0;
        }
    }

    /// Force-balance plate kinematics. Each plate's rotation relaxes toward the velocity
    /// set by slab pull (trench length × √slab age), ridge push, collision resistance and
    /// trench suction (the pull of a slab rolling back from its overriding plate), divided
    /// by basal drag (continental keels drag ~2.5× more), plus a
    /// slowly wandering mantle-convection drive and decaying post-rift boosts. Occasional
    /// global reorganisations redraw the mantle drive.
    fn update_kinematics(&mut self, mesh: &SphereMesh, params: &SimParams, key: Key) {
        let dt = params.dt;
        let n = mesh.len();
        let np = self.plates.len();
        let mh = params.mantle_heat;
        let cm = |v: f64| cm_per_yr_to_rad_per_myr(v, params.radius_km);
        let mut area = vec![0.0; np];
        let mut cont = vec![0.0; np];
        let mut craton = vec![0.0; np];
        let mut moment = vec![[0.0; 6]; np];
        let mut slab = vec![[0.0; 3]; np];
        let mut ridge = vec![[0.0; 3]; np];
        let mut coll = vec![[0.0; 3]; np];
        let mut suct = vec![[0.0; 3]; np];
        let mut trench = vec![0.0; np];
        let mut sunk = [0.0; 3];
        let trenches = self.trenches(mesh, params.radius_km, |c| {
            self.boundary[c] == Boundary::Convergent as u8
        });
        for c in 0..n {
            let a = self.plate[c] as usize;
            area[a] += mesh.area[c];
            if is_cont(self.crust[c]) {
                cont[a] += mesh.area[c];
            }
            if self.crust[c] == CrustType::Craton as u8 {
                craton[a] += mesh.area[c];
            }
            accumulate_moment(&mut moment[a], mesh.points[c], mesh.area[c]);
            let kind = self.boundary[c];
            if kind == Boundary::None as u8 || kind == Boundary::Transform as u8 {
                continue;
            }
            let pc = mesh.points[c];
            let mut nsum = [0.0; 3];
            let mut nb_cont = false;
            for &nb in mesh.neighbors(c) {
                let nb = nb as usize;
                if self.plate[nb] as usize == a {
                    continue;
                }
                nsum = math::add(nsum, tangent_to(pc, mesh.points[nb]));
                nb_cont |= is_cont(self.crust[nb]);
            }
            if math::len(nsum) < 1e-12 {
                continue;
            }
            // Torque of a unit pull toward the boundary, weighted by boundary length.
            let t = math::scale(
                math::cross(pc, math::normalize(nsum)),
                math::sqrt(mesh.area[c]),
            );
            if kind == Boundary::Subduction as u8 {
                let pull = self.hanging_slab(mesh, c) * slab_weight(self.age[c]);
                slab[a] = math::add(slab[a], math::scale(t, pull));
                trench[a] += math::sqrt(mesh.area[c]);
                let convergence = self.convergence_across(mesh, c, math::normalize(nsum));
                let flux = convergence * slab_weight(self.age[c]) * math::sqrt(mesh.area[c]);
                sunk = math::add(sunk, math::scale(pc, flux * dt));
            } else if kind == Boundary::Divergent as u8 {
            } else if is_cont(self.crust[c]) && (nb_cont || self.sticks_in_a_trench(mesh, c)) {
                coll[a] = math::sub(coll[a], t);
            } else {
                let rollback = trenches[c].as_ref().map_or(0.0, |trench| {
                    trench.rollback_share() - trench.shortening_share()
                });
                suct[a] = math::add(suct[a], math::scale(t, rollback));
            }
        }
        self.slab_dipole = math::add(
            math::scale(self.slab_dipole, math::exp(-dt * mh / SLAB_SINKING_MYR)),
            sunk,
        );
        self.update_overturn(dt * mh);
        let mut traction = vec![[0.0; 3]; np];
        for c in 0..n {
            let a = self.plate[c] as usize;
            let pc = mesh.points[c];
            let coupling = if is_cont(self.crust[c]) {
                1.0 + KEEL_DRAG
            } else {
                ridge[a] = math::add(ridge[a], ridge_push_torque(mesh, self, c));
                1.0
            };
            let pull = math::cross(pc, self.overturn);
            traction[a] = math::add(traction[a], math::scale(pull, coupling * mesh.area[c]));
        }
        let trench_resistance = TRENCH_RESISTANCE_KM / params.radius_km;
        let (k_slab, k_ridge, k_coll, k_suct) = (
            cm(K_SLAB_CM_YR) * mh,
            cm(K_RIDGE_CM_YR) * mh,
            cm(K_COLLISION_CM_YR) * mh,
            cm(1.0) * mh,
        );
        let dispersal = self.dispersal_flow(mesh, cm(DISPERSAL_CM_PER_YR) * mh);
        let k_flow = cm(OVERTURN_CM_PER_YR) * mh;
        let relax = 1.0 - math::exp(-dt / 8.0);
        let decay = math::exp(-dt / 35.0);
        let tau_d = 70.0;
        let sigma = cm(2.8) * mh / math::sqrt(3.0) * math::sqrt(2.0 / tau_d) * math::sqrt(dt);
        let vmin = cm(0.3);
        let reorg = key.unit(0, 31, 0) < dt / 110.0 * math::sqrt(mh);
        let gauss = |p: u64, ch: u64| {
            (key.unit(p, ch, 0) + key.unit(p, ch, 1) + key.unit(p, ch, 2) - 1.5) * 2.0
        };
        for p in 0..np {
            if !self.plates[p].alive {
                continue;
            }
            let pu = p as u64;
            let a = area[p].max(1e-6);
            let cf = cont[p] / a;
            let drag = (a + KEEL_DRAG * cont[p] + trench_resistance * trench[p]).max(0.25);
            let pl = &mut self.plates[p];
            let g = [gauss(pu, 32), gauss(pu, 33), gauss(pu, 34)];
            pl.drive = math::add(
                math::scale(pl.drive, 1.0 - dt / tau_d),
                math::scale(g, sigma),
            );
            if reorg || key.unit(pu, 35, 0) < dt / 300.0 {
                let dir = [gauss(pu, 36), gauss(pu, 37), gauss(pu, 38)];
                pl.drive = math::scale(
                    math::normalize(dir),
                    cm(1.5 + 3.0 * key.unit(pu, 39, 0)) * mh,
                );
            }
            pl.boost = math::scale(pl.boost, decay);
            let force = math::add(
                math::add(
                    math::add(math::scale(slab[p], k_slab), math::scale(ridge[p], k_ridge)),
                    math::add(math::scale(coll[p], k_coll), math::scale(suct[p], k_suct)),
                ),
                math::scale(traction[p], k_flow),
            );
            let target = math::add(
                math::add(
                    math::scale(force, 1.0 / drag),
                    math::scale(pl.drive, 1.0 / (1.0 + KEEL_DRAG * cf)),
                ),
                math::add(pl.boost, dispersal[p]),
            );
            let w = math::add(pl.w, math::scale(math::sub(target, pl.w), relax));
            let om = math::len(w);
            let rms_sin = rms_sin_about(&moment[p], a, w);
            let vmax = (cm(speed_cap_cm_yr(cf, craton[p] / a, mh)) / rms_sin)
                .min(cm(ANGULAR_CAP_CM_YR * mh));
            pl.w = if om > 0.0 {
                math::scale(w, om.clamp(vmin, vmax) / om)
            } else {
                w
            };
        }
        if reorg {
            let (lat, lon) = math::to_lat_lon(math::normalize([
                key.signed(0, 40, 0),
                key.signed(0, 40, 1),
                key.signed(0, 40, 2),
            ]));
            self.events.push(TectonicEvent {
                time_myr: self.time_myr + dt,
                kind: EventKind::Reorganisation,
                lat,
                lon,
                plates: (0, 0),
            });
        }
    }

    /// Speed (rad/Myr) at which boundary cell `c` closes along `toward` on the plates it touches,
    /// averaged over its neighbors on them; 0 where they part.
    fn convergence_across(&self, mesh: &SphereMesh, c: usize, toward: Vec3) -> f64 {
        let point = mesh.points[c];
        let own = self.plates[self.plate[c] as usize].velocity(point);
        let (mut closing, mut others) = ([0.0; 3], 0.0);
        for &nb in mesh.neighbors(c) {
            let across = self.plate[nb as usize];
            if across != self.plate[c] {
                let velocity = self.plates[across as usize].velocity(point);
                closing = math::add(closing, math::sub(own, velocity));
                others += 1.0;
            }
        }
        if others > 0.0 {
            (math::dot(closing, toward) / others).max(0.0)
        } else {
            0.0
        }
    }

    /// Per-plate totals: area, continental area, continental and overall area centroids.
    fn plate_stats(&self, mesh: &SphereMesh) -> PlateStats {
        let np = self.plates.len();
        let mut s = PlateStats {
            area: vec![0.0; np],
            cont_area: vec![0.0; np],
            cont_c: vec![[0.0; 3]; np],
            all_c: vec![[0.0; 3]; np],
        };
        for c in 0..mesh.len() {
            let p = self.plate[c] as usize;
            let a = mesh.area[c];
            s.area[p] += a;
            s.all_c[p] = math::add(s.all_c[p], math::scale(mesh.points[c], a));
            if is_cont(self.crust[c]) {
                s.cont_area[p] += a;
                s.cont_c[p] = math::add(s.cont_c[p], math::scale(mesh.points[c], a));
            }
        }
        s
    }

    /// Unit tangent at boundary cell `c` toward the plates `across`, averaged over a disc: a
    /// disc has no preferred direction, while the few neighbors of a cell follow the lattice of
    /// the mesh.
    fn across_boundary(&self, mesh: &SphereMesh, c: usize, across: &BTreeSet<u16>) -> Vec3 {
        let point = mesh.points[c];
        let reach = math::cos(BOUNDARY_NORMAL_CELLS * mesh.spacing);
        let mut disc = vec![c as u32];
        let mut visited = 0;
        while let Some(&cell) = disc.get(visited) {
            visited += 1;
            for &nb in mesh.neighbors(cell as usize) {
                if !disc.contains(&nb) && math::dot(mesh.points[nb as usize], point) >= reach {
                    disc.push(nb);
                }
            }
        }
        disc.sort_unstable();
        let toward = disc
            .into_iter()
            .map(|cell| cell as usize)
            .filter(|&cell| across.contains(&self.plate[cell]))
            .fold([0.0; 3], |sum, cell| {
                math::add(sum, tangent_to(point, mesh.points[cell]))
            });
        math::normalize(toward)
    }

    /// How easily (0…1) crust at `c` shortens far from a plate boundary: old belts and rifts are
    /// weak, cratons strong, and other crust patchy.
    fn shortening_ease(&self, mesh: &SphereMesh, c: usize) -> f32 {
        match CrustType::from_u8(self.crust[c]) {
            CrustType::Orogen | CrustType::Rift => 1.0,
            CrustType::Craton => CRATON_WEAKNESS,
            _ => {
                let place = math::scale(mesh.points[c], 6.0);
                let patchy = noise::fbm(self.dyn_seed ^ 0x7153, place, 3, 2.0, 0.5);
                math::smoothstep(0.05, 0.3, patchy) as f32
            }
        }
    }

    /// Share of its width by which each cell behind a trench shortens in a step, where the plate
    /// shortens by `shortening` cell widths in all (`None` where a cell takes no part) and
    /// `shares` of it fall on the rings of cells inland ([`retroarc_shares`]). Crust takes
    /// shortening only up to `COLLAPSE_KM`, because the weight of a plateau pushes the
    /// deformation to its edge (Molnar & Lyon-Caen 1988; England & Houseman 1986). What a cell
    /// cannot take passes to its neighbors one cell further inland (at a bend of the mesh, to
    /// those of the cells beside it), and beyond the belt the plate does not shorten.
    fn retroarc_strain(
        &self,
        mesh: &SphereMesh,
        hop: &[u8],
        shortening: &[Option<f32>],
        shares: &[f32],
    ) -> Vec<f32> {
        let takes_part = |c: usize| {
            shortening[c].is_some() && CrustType::from_u8(self.crust[c]).is_continental()
        };
        let mut by_hop = vec![Vec::new(); shares.len()];
        for c in (0..mesh.len()).filter(|&c| takes_part(c)) {
            let ring = usize::from(hop[c]);
            if shares.get(ring).is_some_and(|&share| share > 0.0) {
                by_hop[ring].push(c);
            }
        }
        let mut strain = vec![0f32; mesh.len()];
        let mut passed = vec![0f64; mesh.len()];
        for (cells, share) in by_hop.iter().zip(shares) {
            for &c in cells {
                let received = (passed[c] / mesh.area[c]) as f32;
                let wanted = (share * shortening[c].unwrap_or(0.0) + received)
                    * self.shortening_ease(mesh, c);
                let room = (COLLAPSE_KM / self.thick[c] - 1.0).max(0.0);
                strain[c] = wanted.min(room);
                let on_same_plate = |cell: usize, ring: u8| {
                    let neighbors = mesh.neighbors(cell).iter().map(|&nb| nb as usize);
                    neighbors.filter(move |&nb| {
                        hop[nb] == ring && self.plate[nb] == self.plate[c] && takes_part(nb)
                    })
                };
                let next = hop[c] + 1;
                let mut inland: BTreeSet<usize> = on_same_plate(c, next).collect();
                if inland.is_empty() {
                    inland = on_same_plate(c, hop[c])
                        .flat_map(|beside| on_same_plate(beside, next))
                        .collect();
                }
                let left = f64::from(wanted - strain[c]) * mesh.area[c];
                for &nb in &inland {
                    passed[nb] += left / inland.len() as f64;
                }
            }
        }
        strain
    }

    /// Kinematics of the trench at each of the cells `at` ([`Self::trench_kinematics`]).
    fn trenches(
        &self,
        mesh: &SphereMesh,
        radius_km: f64,
        at: impl Fn(usize) -> bool + Sync,
    ) -> Vec<Option<Trench>> {
        (0..mesh.len())
            .into_par_iter()
            .map(|c| at(c).then(|| self.trench_kinematics(mesh, c, radius_km))?)
            .collect()
    }

    /// Kinematics of the trench in front of convergent cell `c` on the overriding plate, if
    /// oceanic floor of another plate subducts there. Speeds are taken across the trench, so
    /// slip along it counts neither as convergence nor as shortening.
    fn trench_kinematics(&self, mesh: &SphereMesh, c: usize, radius_km: f64) -> Option<Trench> {
        let pc = mesh.points[c];
        let v_over = self.plates[self.plate[c] as usize].velocity(pc);
        let mut slab_age = f32::INFINITY;
        let mut slab_thick = 0f32;
        let mut v_slab = [0.0; 3];
        let mut slab_cells = 0.0;
        let mut sinking = BTreeSet::new();
        for &j in mesh.neighbors(c) {
            let j = j as usize;
            if self.plate[j] == self.plate[c] || is_cont(self.crust[j]) {
                continue;
            }
            slab_age = slab_age.min(self.age[j]);
            slab_thick = slab_thick.max(self.thick[j]);
            sinking.insert(self.plate[j]);
            let velocity = self.plates[self.plate[j] as usize].velocity(mesh.points[j]);
            v_slab = math::add(v_slab, velocity);
            slab_cells += 1.0;
        }
        if !slab_age.is_finite() {
            return None;
        }
        let toward_slab = self.across_boundary(mesh, c, &sinking);
        let across =
            |velocity: Vec3| rad_per_myr_to_cm_per_yr(math::dot(velocity, toward_slab), radius_km);
        let motion = TrenchMotion::of(-across(v_slab) / slab_cells, across(v_over), slab_age);
        Some(Trench {
            slab_age,
            slab_thick,
            arcward: math::scale(toward_slab, -1.0),
            neutral_cm: motion.neutral_cm,
            velocity_cm: motion.velocity_cm,
            shortening_cm: motion.shortening_cm,
        })
    }

    /// Back-arc extension behind trenches that roll back from their overriding plate. Each
    /// trench cell's opening (cm/yr) is shared over the cells `BACKARC_HOPS` behind it on a
    /// path that walks straight away from the trench (along its arcward normal), so the
    /// area opened matches the opening rate times the trench length. Continental and arc
    /// crust stretches and thins (and turns to ocean floor once thinned below 18 km, as the
    /// Japan Sea and the Tyrrhenian opened); behind intra-oceanic arcs new ocean floor forms
    /// by back-arc spreading (Mariana Trough, Lau Basin), on as much area as opened.
    /// Cratons are too strong to stretch.
    fn extend_back_arcs(
        &mut self,
        mesh: &SphereMesh,
        radius_km: f64,
        dt: f64,
        extension: &[(f32, Vec3)],
        key: Key,
    ) {
        let n = mesh.len();
        let mut opening = vec![0f64; n];
        for (seed, &(rate, arcward)) in extension.iter().enumerate() {
            if rate <= 0.0 {
                continue;
            }
            let progress =
                |c: usize| math::dot(math::sub(mesh.points[c], mesh.points[seed]), arcward);
            let mut at = seed;
            for h in 1..=BACKARC_HOPS[1] {
                let here = progress(at) + 0.5 * mesh.spacing;
                let Some(next) = mesh
                    .neighbors(at)
                    .iter()
                    .map(|&nb| nb as usize)
                    .filter(|&nb| self.plate[nb] == self.plate[seed] && progress(nb) > here)
                    .max_by(|&a, &b| progress(a).total_cmp(&progress(b)))
                else {
                    break;
                };
                at = next;
                if h >= BACKARC_HOPS[0] {
                    opening[at] +=
                        f64::from(rate) * BACKARC_PROFILE[usize::from(h - BACKARC_HOPS[0])];
                }
            }
        }
        let cell_km = mesh.spacing * radius_km;
        for c in 0..n {
            self.backarc[c] = opening[c] as f32;
            if opening[c] <= 0.0 {
                continue;
            }
            let strain = opening[c] * 10.0 * dt / cell_km;
            let ct = CrustType::from_u8(self.crust[c]);
            if ct == CrustType::Oceanic {
                if key.unit(c as u64, 14, 0) < strain {
                    self.age[c] = 0.0;
                    self.thick[c] = OCEAN_THICKNESS;
                    self.ledger.backarc_floor += mesh.area[c];
                }
            } else if ct != CrustType::Craton {
                let thinned = self.thick[c] / (1.0 + strain) as f32;
                self.ledger.backarc_thinned += f64::from(self.thick[c] - thinned) * mesh.area[c];
                self.thick[c] = thinned;
                self.crust[c] = CrustType::Rift as u8;
            }
        }
    }

    /// Whether cell `c` lies on a trench: its floor sinks there, or another plate's slab
    /// sinks beneath it (continental collisions excluded).
    fn on_trench(&self, mesh: &SphereMesh, c: usize) -> bool {
        let kind = self.boundary[c];
        if kind == Boundary::Subduction as u8 {
            return true;
        }
        kind == Boundary::Convergent as u8
            && !(is_cont(self.crust[c])
                && mesh.neighbors(c).iter().any(|&nb| {
                    let nb = nb as usize;
                    self.plate[nb] != self.plate[c] && is_cont(self.crust[nb])
                }))
    }

    /// The subduction girdle of every connected landmass: the share of its coast (0…1) that
    /// trenches within `GIRDLE_REACH_KM` (in mesh hops) pull outward in balanced, opposing
    /// directions.
    /// Rollback at a trench pulls the margin in front of it toward the trench, and pulls on
    /// opposite coasts cancel in the landmass's motion and stretch it instead. A
    /// supercontinent ringed by subduction scores near 1, one trench along one coast near 0
    /// (Collins 2003; Yoshida 2013).
    pub fn landmass_girdle(&self, mesh: &SphereMesh, radius_km: f64) -> LandmassGirdle {
        let (component, components) = graph::components(mesh, |c| is_cont(self.crust[c]));
        let area = components
            .iter()
            .map(|cells| cells.iter().map(|&c| mesh.area[c as usize]).sum())
            .collect();
        if self.boundary.len() != mesh.len() {
            let share = vec![0.0; components.len()];
            return LandmassGirdle {
                component,
                area,
                share,
            };
        }
        let reach = (GIRDLE_REACH_KM / (radius_km * mesh.spacing))
            .round()
            .max(1.0) as u8;
        let mut frontier: Vec<usize> = (0..mesh.len())
            .filter(|&c| self.on_trench(mesh, c))
            .collect();
        let mut trench_hops = vec![u8::MAX; mesh.len()];
        for &c in &frontier {
            trench_hops[c] = 0;
        }
        for hop in 1..=reach {
            let mut next = Vec::new();
            for &c in &frontier {
                for &nb in mesh.neighbors(c) {
                    let nb = nb as usize;
                    if trench_hops[nb] == u8::MAX {
                        trench_hops[nb] = hop;
                        next.push(nb);
                    }
                }
            }
            frontier = next;
        }
        let share = components
            .iter()
            .map(|cells| {
                let (mut coast, mut girdled) = (0.0, 0.0);
                let mut net_pull = [0.0; 3];
                for &c in cells {
                    let c = c as usize;
                    let point = mesh.points[c];
                    let mut outward = [0.0; 3];
                    for &nb in mesh.neighbors(c) {
                        let nb = nb as usize;
                        if !is_cont(self.crust[nb]) {
                            outward = math::add(outward, tangent_to(point, mesh.points[nb]));
                        }
                    }
                    if math::len(outward) < 1e-12 {
                        continue;
                    }
                    let length = math::sqrt(mesh.area[c]);
                    coast += length;
                    if trench_hops[c] <= reach {
                        girdled += length;
                        let torque = math::cross(point, math::normalize(outward));
                        net_pull = math::add(net_pull, math::scale(torque, length));
                    }
                }
                if coast > 0.0 {
                    ((girdled - math::len(net_pull)) / coast).clamp(0.0, 1.0)
                } else {
                    0.0
                }
            })
            .collect();
        LandmassGirdle {
            component,
            area,
            share,
        }
    }

    /// Records when the current supercontinent assembled (cleared once none remains) and
    /// advances the upwelling under it: the mantle under the supercontinent warms toward
    /// `INSULATION_SHARE + (1 − INSULATION_SHARE) × girdle` over `WARMING_MYR`, from
    /// insulation and the return flow of its subduction girdle, and cools as slowly once it
    /// has dispersed. The upwelling stays where the supercontinent last stood in the mantle.
    fn track_supercontinent(&mut self, mesh: &SphereMesh, girdle: &LandmassGirdle, dt: f64) {
        let total: f64 = girdle.area.iter().sum();
        let supercontinent = (0..girdle.area.len())
            .find(|&landmass| total > 0.0 && girdle.area[landmass] >= SUPERCONTINENT_SHARE * total)
            .filter(|_| shape::clustering(mesh, &self.crust) >= SUPERCONTINENT_CLUSTERING);
        let target = match supercontinent {
            Some(landmass) => {
                let mut center = [0.0; 3];
                for (c, &component) in girdle.component.iter().enumerate() {
                    if component as usize == landmass {
                        center = math::add(center, math::scale(mesh.points[c], mesh.area[c]));
                    }
                }
                self.upwelling_center = math::normalize(center);
                self.supercontinent_since_myr.get_or_insert(self.time_myr);
                INSULATION_SHARE + (1.0 - INSULATION_SHARE) * girdle.share[landmass]
            }
            None => {
                self.supercontinent_since_myr = None;
                0.0
            }
        };
        let relax = 1.0 - math::exp(-dt / WARMING_MYR);
        self.upwelling += (target - self.upwelling) * relax;
    }

    /// Advances the one-sided overturn of the mantle by `dt` Myr (longer in a hotter, faster
    /// mantle). Without a supercontinent it grows toward the side where more slabs sank and away
    /// from the upwelling of the last supercontinent; under one it dies down.
    fn update_overturn(&mut self, dt: f64) {
        let target =
            if self.supercontinent_since_myr.is_some() || math::len(self.slab_dipole) < 1e-9 {
                [0.0; 3]
            } else {
                let toward = math::sub(
                    math::normalize(self.slab_dipole),
                    math::scale(self.upwelling_center, OVERTURN_REPULSION * self.upwelling),
                );
                math::scale(toward, 1.0 / math::len(toward).max(0.2))
            };
        let relax = 1.0 - math::exp(-dt / OVERTURN_GROWTH_MYR);
        self.overturn = math::add(
            self.overturn,
            math::scale(math::sub(target, self.overturn), relax),
        );
    }

    /// Per plate, the rotation (rad/Myr) that carries its continental crust away from the
    /// upwelling under the current or last supercontinent: the upwelling spreads beneath the
    /// landmass and rollback of the girdle's trenches pulls each margin toward its trench
    /// (Gurnis 1988; Collins 2003; Zhong et al. 2007). The flow is the surface pattern of a
    /// degree-1 cell, `speed` × the upwelling's strength × sin θ at angle θ from it: still
    /// over the upwelling, fastest across the girdle, converging on the far side where the
    /// next supercontinent can gather (extroversion; Murphy & Nance 2003). A plate carrying
    /// the whole landmass straddles the upwelling and is stretched instead (the rifting
    /// rate); once it rifts, its fragments drift apart.
    fn dispersal_flow(&self, mesh: &SphereMesh, speed: f64) -> Vec<Vec3> {
        let mut flow = vec![[0.0; 3]; self.plates.len()];
        if self.upwelling < 1e-3 {
            return flow;
        }
        let mut continental = vec![(0.0, [0.0; 3]); self.plates.len()];
        for c in 0..mesh.len() {
            if is_cont(self.crust[c]) {
                let entry = &mut continental[self.plate[c] as usize];
                entry.0 += mesh.area[c];
                entry.1 = math::add(entry.1, math::scale(mesh.points[c], mesh.area[c]));
            }
        }
        let minimum = 0.005 * 4.0 * math::PI;
        for (plate, (area, sum)) in continental.into_iter().enumerate() {
            if area < minimum {
                continue;
            }
            let centroid = math::normalize(sum);
            let axis = math::cross(self.upwelling_center, centroid);
            if math::len(axis) < 1e-6 {
                continue;
            }
            flow[plate] = math::scale(axis, speed * self.upwelling);
        }
        flow
    }

    /// Per plate, the subduction girdle of the landmass holding most of its continental
    /// crust (`landmass_girdle`; 0 for plates without continental crust), and whether that
    /// landmass is a supercontinent.
    fn plate_girdle(
        &self,
        mesh: &SphereMesh,
        landmass_girdle: &LandmassGirdle,
    ) -> Vec<(f64, bool)> {
        let total: f64 = landmass_girdle.area.iter().sum();
        let mut share: BTreeMap<(u16, u32), f64> = BTreeMap::new();
        for (c, &landmass) in landmass_girdle.component.iter().enumerate() {
            if landmass != u32::MAX {
                *share.entry((self.plate[c], landmass)).or_insert(0.0) += mesh.area[c];
            }
        }
        let mut largest = vec![(0.0, 0.0, false); self.plates.len()];
        for ((plate, landmass), area) in share {
            let entry = &mut largest[plate as usize];
            if area > entry.0 {
                let landmass = landmass as usize;
                let supercontinent = landmass_girdle.area[landmass] >= SUPERCONTINENT_SHARE * total;
                *entry = (area, landmass_girdle.share[landmass], supercontinent);
            }
        }
        largest
            .into_iter()
            .map(|(_, girdle, supercontinent)| (girdle, supercontinent))
            .collect()
    }

    /// Area of the divergent boundary cells between each plate pair in `pairs`.
    fn spreading_between(
        &self,
        mesh: &SphereMesh,
        pairs: &[(u16, u16)],
    ) -> BTreeMap<(u16, u16), f64> {
        let mut spreading = BTreeMap::new();
        if pairs.is_empty() || self.boundary.len() != mesh.len() {
            return spreading;
        }
        for c in 0..mesh.len() {
            if self.boundary[c] != Boundary::Divergent as u8 {
                continue;
            }
            let own = self.plate[c];
            let across = mesh
                .neighbors(c)
                .iter()
                .map(|&nb| self.plate[nb as usize])
                .find(|&q| q != own && pairs.contains(&(own.min(q), own.max(q))));
            if let Some(q) = across {
                *spreading.entry((own.min(q), own.max(q))).or_insert(0.0) += mesh.area[c];
            }
        }
        spreading
    }

    /// Advances the slab of every trench the overriding plate's `hop`-0 cells sit on and
    /// returns each such cell's arc maturity (0…1; 1 elsewhere). Trenches already active
    /// when the timeline starts are mature.
    fn advance_subduction_zones(
        &mut self,
        mesh: &SphereMesh,
        info: &BoundaryInfo,
        hop: &[u8],
        collide: &[bool],
        dt: f64,
    ) -> Vec<f32> {
        let n = mesh.len();
        let mut pair = vec![None; n];
        let mut closing: BTreeMap<(u16, u16), (f64, f64)> = BTreeMap::new();
        for c in 0..n {
            if hop[c] != 0 || collide[c] {
                continue;
            }
            let over = self.plate[c];
            let sub = mesh
                .neighbors(c)
                .iter()
                .map(|&j| j as usize)
                .filter(|&j| self.plate[j] != over)
                .max_by_key(|&j| info.kind[j] == Boundary::Subduction as u8)
                .map(|j| self.plate[j]);
            if let Some(sub) = sub {
                pair[c] = Some((over, sub));
                let e = closing.entry((over, sub)).or_insert((0.0, 0.0));
                e.0 += f64::from(info.closing_cm[c]);
                e.1 += 1.0;
            }
        }
        self.keep_one_direction(&mut closing, &pair);
        let start_slab = if self.step == 0 {
            FULL_PULL_SLAB_KM
        } else {
            0.0
        };
        let now = self.time_myr;
        let handed_over = self.slabs_changing_overriding_plate(mesh, &pair);
        for (&k, &(sum, count)) in &closing {
            let beneath_ocean = !self.sinks_beneath_ocean(k.1, k.0);
            let t = self.subduction_zones.entry(k).or_insert(SubductionZone {
                slab_km: handed_over.get(&k).copied().unwrap_or(start_slab),
                seen_myr: now,
                beneath_ocean,
                turned_myr: f64::NEG_INFINITY,
            });
            t.slab_km += sum / count * KM_PER_MYR_PER_CM_PER_YR * dt;
            t.beneath_ocean |= beneath_ocean;
            t.seen_myr = now;
        }
        self.subduction_zones
            .retain(|_, t| now - t.seen_myr <= TRENCH_MEMORY_MYR);
        pair.iter()
            .map(|k| {
                k.map_or(1.0, |k| {
                    math::smoothstep(
                        ARC_ONSET_SLAB_KM,
                        ARC_MATURE_SLAB_KM,
                        self.subduction_zones.get(&k).map_or(0.0, |z| z.slab_km),
                    ) as f32
                })
            })
            .collect()
    }

    /// Drops from `closing` the trenches that would sink the wrong way: between two plates
    /// only one direction starts, the one along more of their boundary, and it holds while its
    /// trench lives. A continental margin always overrides, so two margins that face each other
    /// across a closing basin may each have a trench.
    fn keep_one_direction(
        &self,
        closing: &mut BTreeMap<(u16, u16), (f64, f64)>,
        pair: &[Option<(u16, u16)>],
    ) {
        let continental: BTreeSet<(u16, u16)> = pair
            .iter()
            .zip(&self.crust)
            .filter(|(_, crust)| is_cont(**crust))
            .filter_map(|(&k, _)| k)
            .collect();
        let extent: BTreeMap<(u16, u16), f64> = closing.iter().map(|(&k, e)| (k, e.1)).collect();
        closing.retain(|&k, e| {
            let reverse = (k.1, k.0);
            let longer = extent
                .get(&reverse)
                .is_none_or(|&other| (e.1, k.0) > (other, reverse.0));
            self.subduction_zones.contains_key(&k)
                || continental.contains(&k)
                || (longer && !self.subduction_zones.contains_key(&reverse))
        });
    }

    /// Slab length of trenches where a new overriding plate moved in: the slab belongs to the
    /// sinking plate, so it carries over from the adjoining stretch of the same trench.
    fn slabs_changing_overriding_plate(
        &self,
        mesh: &SphereMesh,
        pair: &[Option<(u16, u16)>],
    ) -> BTreeMap<(u16, u16), f64> {
        let mut slabs = BTreeMap::new();
        for (c, k) in pair.iter().enumerate() {
            let Some(k) = *k else { continue };
            if self.subduction_zones.contains_key(&k) {
                continue;
            }
            for adjoining in mesh.neighbors(c).iter().filter_map(|&nb| pair[nb as usize]) {
                if let Some(zone) = self.subduction_zones.get(&adjoining)
                    && adjoining.1 == k.1
                {
                    let slab = slabs.entry(k).or_insert(zone.slab_km);
                    *slab = zone.slab_km.max(*slab);
                }
            }
        }
        slabs
    }

    /// Share (0…1) of full slab pull at trench cell `c` of a subducting plate: the slab pulls in
    /// proportion to the length that hangs in the upper mantle.
    fn hanging_slab(&self, mesh: &SphereMesh, c: usize) -> f64 {
        let sub = self.plate[c];
        mesh.neighbors(c)
            .iter()
            .map(|&nb| self.plate[nb as usize])
            .filter(|&over| over != sub)
            .filter_map(|over| self.subduction_zones.get(&(over, sub)))
            .map(|zone| zone.slab_km / FULL_PULL_SLAB_KM)
            .fold(0.0, f64::max)
            .min(1.0)
    }

    /// A plate split off `parent` keeps the parent's subduction zones (their slabs are
    /// already down); those the new plate does not border expire.
    fn inherit_subduction_zones(&mut self, parent: u16, child: u16) {
        let inherited: Vec<((u16, u16), SubductionZone)> = self
            .subduction_zones
            .iter()
            .filter(|(k, _)| k.0 == parent || k.1 == parent)
            .map(|(&(a, b), &t)| {
                let swap = |q: u16| if q == parent { child } else { q };
                ((swap(a), swap(b)), t)
            })
            .collect();
        self.subduction_zones.extend(inherited);
        let jams: Vec<((u16, u16), f64)> = self
            .jams
            .iter()
            .filter(|(k, _)| k.0 == parent || k.1 == parent)
            .map(|(&(over, sub), &stuck_myr)| {
                let swap = |q: u16| if q == parent { child } else { q };
                ((swap(over), swap(sub)), stuck_myr)
            })
            .collect();
        self.jams.extend(jams);
    }

    /// Relabels every cell of plate `gone` as `keep` and retires `gone`.
    fn merge_plate(&mut self, gone: usize, keep: usize) {
        for c in 0..self.plate.len() {
            if self.plate[c] as usize == gone {
                self.plate[c] = keep as u16;
            }
        }
        self.plates[gone].alive = false;
        let (gone, keep) = (gone as u16, keep as u16);
        let contacts = std::mem::take(&mut self.contact);
        for ((a, b), contact) in contacts {
            let swap = |plate: u16| if plate == gone { keep } else { plate };
            let (a, b) = (swap(a), swap(b));
            if a != b {
                self.contact
                    .entry((a.min(b), a.max(b)))
                    .and_modify(|other| {
                        other.pressed_myr = other.pressed_myr.max(contact.pressed_myr);
                        other.since_myr = other.since_myr.min(contact.since_myr);
                    })
                    .or_insert(contact);
            }
        }
        let moved: Vec<((u16, u16), SubductionZone)> = self
            .subduction_zones
            .iter()
            .filter(|(k, _)| k.0 == gone || k.1 == gone)
            .map(|(&(a, b), &t)| {
                let swap = |q: u16| if q == gone { keep } else { q };
                ((swap(a), swap(b)), t)
            })
            .filter(|(k, _)| k.0 != k.1)
            .collect();
        self.subduction_zones
            .retain(|k, _| k.0 != gone && k.1 != gone);
        for (k, t) in moved {
            self.subduction_zones
                .entry(k)
                .and_modify(|e| {
                    e.slab_km = e.slab_km.max(t.slab_km);
                    e.beneath_ocean |= t.beneath_ocean;
                    e.turned_myr = e.turned_myr.max(t.turned_myr);
                })
                .or_insert(t);
        }
        for ((over, sub), stuck_myr) in std::mem::take(&mut self.jams) {
            let swap = |plate: u16| if plate == gone { keep } else { plate };
            let (over, sub) = (swap(over), swap(sub));
            if over != sub {
                self.jams
                    .entry((over, sub))
                    .and_modify(|other| *other = other.max(stuck_myr))
                    .or_insert(stuck_myr);
            }
        }
        self.settle_directions(keep);
    }

    /// Where merging plates left ocean floor sinking both ways between `plate` and a neighbor,
    /// the trench with the longer slab keeps its direction.
    fn settle_directions(&mut self, plate: u16) {
        let shorter: Vec<(u16, u16)> = self
            .subduction_zones
            .iter()
            .filter(|(k, _)| k.0 == plate || k.1 == plate)
            .filter(|(k, zone)| {
                let reverse = (k.1, k.0);
                zone.beneath_ocean
                    && self.subduction_zones.get(&reverse).is_some_and(|other| {
                        other.beneath_ocean && (zone.slab_km, reverse) < (other.slab_km, **k)
                    })
            })
            .map(|(&k, _)| k)
            .collect();
        for k in shorter {
            if let Some(zone) = self.subduction_zones.get_mut(&k) {
                zone.beneath_ocean = false;
            }
        }
    }

    /// Advances the clock of every continental collision by `passed` Myr ([`collision_time`]):
    /// forward, up to [`COLLISION_MYR`], while continents press on each other across the boundary
    /// of two plates, back while they do not. Returns the area of the cells along each such front.
    fn track_collisions(&mut self, mesh: &SphereMesh, passed: f64) -> BTreeMap<(u16, u16), f64> {
        let mut fronts: BTreeMap<(u16, u16), f64> = BTreeMap::new();
        if self.boundary.len() != mesh.len() {
            return fronts;
        }
        for c in 0..mesh.len() {
            if self.boundary[c] != Boundary::Convergent as u8 || !is_cont(self.crust[c]) {
                continue;
            }
            let own = self.plate[c];
            let mut across: Vec<u16> = mesh
                .neighbors(c)
                .iter()
                .filter(|&&nb| self.plate[nb as usize] != own && is_cont(self.crust[nb as usize]))
                .map(|&nb| self.plate[nb as usize])
                .collect();
            across.sort_unstable();
            across.dedup();
            for other in across {
                *fronts
                    .entry((own.min(other), own.max(other)))
                    .or_insert(0.0) += mesh.area[c];
            }
        }
        for (pair, contact) in &mut self.contact {
            let direction = if fronts.contains_key(pair) { 1.0 } else { -1.0 };
            contact.pressed_myr = (contact.pressed_myr + direction * passed).min(COLLISION_MYR);
        }
        self.contact.retain(|_, contact| contact.pressed_myr > 1e-9);
        for &pair in fronts.keys() {
            self.contact.entry(pair).or_insert(Contact {
                pressed_myr: passed.min(COLLISION_MYR),
                since_myr: self.time_myr,
            });
        }
        fronts
    }

    /// Adds a plate, reusing the lowest dead plate id no cell still carries, so ids stay
    /// small (`u16`) and per-plate loops do not grow over billions of years.
    fn new_plate(&mut self, w: Vec3, drive: Vec3, boost: Vec3) -> u16 {
        let ps = PlateState {
            w,
            alive: true,
            born_myr: self.time_myr,
            rift_prior_myr: None,
            drive,
            boost,
        };
        let dead: Vec<bool> = self.plates.iter().map(|p| !p.alive).collect();
        if dead.iter().any(|&d| d) {
            let mut used = vec![false; self.plates.len()];
            for &q in &self.plate {
                used[q as usize] = true;
            }
            if let Some(id) = (0..self.plates.len()).find(|&i| dead[i] && !used[i]) {
                self.plates[id] = ps;
                let id16 = id as u16;
                self.contact.retain(|k, _| k.0 != id16 && k.1 != id16);
                self.subduction_zones
                    .retain(|k, _| k.0 != id16 && k.1 != id16);
                self.jams.retain(|k, _| k.0 != id16 && k.1 != id16);
                return id16;
            }
        }
        self.plates.push(ps);
        (self.plates.len() - 1) as u16
    }

    fn plate_events(
        &mut self,
        mesh: &SphereMesh,
        params: &SimParams,
        key: Key,
        landmass_girdle: &LandmassGirdle,
    ) -> bool {
        let mut changed = false;
        let dt = params.dt;
        let mh = params.mantle_heat;
        let cm = |v: f64| cm_per_yr_to_rad_per_myr(v, params.radius_km);
        let sphere = 4.0 * math::PI;
        let mut stats = self.plate_stats(mesh);
        for (p, pl) in self.plates.iter_mut().enumerate() {
            if pl.alive && stats.area[p] <= 0.0 {
                pl.alive = false;
            }
        }

        // Suturing: a collision that has run its course merges the smaller plate into the larger.
        let fronts = self.track_collisions(mesh, collision_time(params));
        let ready: Vec<(u16, u16)> = fronts
            .keys()
            .copied()
            .filter(|pair| self.contact[pair].pressed_myr > COLLISION_MYR - 1e-6)
            .collect();
        let spreading = self.spreading_between(mesh, &ready);
        for (a, b) in ready {
            let Some(met_myr) = self.contact.get(&(a, b)).map(|contact| contact.since_myr) else {
                continue;
            };
            let front_area = fronts[&(a, b)];
            let spreading_area = spreading.get(&(a, b)).copied().unwrap_or(0.0);
            let (a, b) = (a as usize, b as usize);
            if !self.plates[a].alive || !self.plates[b].alive {
                self.contact.remove(&(a as u16, b as u16));
                continue;
            }
            // Plates still spreading apart along more of their shared boundary than they
            // collide on do not weld: the far end of a scissor-opening rift buckles into a
            // fold belt (the Pyrenees as Biscay opened) while the rift keeps opening.
            if spreading_area > front_area {
                continue;
            }
            let (keep, gone) = if stats.area[a] >= stats.area[b] {
                (a, b)
            } else {
                (b, a)
            };
            let tot = stats.area[keep] + stats.area[gone];
            let fk = stats.area[keep] / tot;
            let fg = stats.area[gone] / tot;
            let mix = |x: Vec3, y: Vec3| math::add(math::scale(x, fk), math::scale(y, fg));
            self.plates[keep].w = mix(self.plates[keep].w, self.plates[gone].w);
            self.plates[keep].drive = mix(self.plates[keep].drive, self.plates[gone].drive);
            // A docking terrane joins the drift a rift started; a continent-continent
            // collision stops it.
            self.plates[keep].boost =
                if stats.cont_area[gone].min(stats.cont_area[keep]) > 0.03 * sphere {
                    [0.0; 3]
                } else {
                    mix(self.plates[keep].boost, self.plates[gone].boost)
                };
            // The rifting clock belongs to the larger continent, whichever plate keeps the
            // id. A major assembly restarts it from when the two continents met: the mantle
            // under the joined continent warms from then on (thermal blanketing), so
            // continents that touched from the start keep their clock. Halves of a rift
            // whose continents collide again within a failed rift's lifetime never opened
            // an ocean between them or vented that heat: they keep the clock they had
            // before the rift.
            let failed_rift = self.plates[keep].born_myr == self.plates[gone].born_myr
                && met_myr - self.plates[keep].born_myr < FAILED_RIFT_MYR
                && self.plates[keep].rift_prior_myr.is_some()
                && self.plates[keep].rift_prior_myr == self.plates[gone].rift_prior_myr;
            if stats.cont_area[gone] > stats.cont_area[keep] {
                self.plates[keep].born_myr = self.plates[gone].born_myr;
            }
            if failed_rift {
                if let Some(prior) = self.plates[keep].rift_prior_myr {
                    self.plates[keep].born_myr = prior;
                }
            } else if stats.cont_area[gone].min(stats.cont_area[keep]) > 0.03 * sphere {
                let b = &mut self.plates[keep].born_myr;
                *b = b.max(met_myr);
            }
            let mut loc = [0.0; 3];
            for c in 0..mesh.len() {
                if self.plate[c] as usize == gone && self.crust[c] == CrustType::Orogen as u8 {
                    loc = math::add(loc, mesh.points[c]);
                }
            }
            self.merge_plate(gone, keep);
            stats.area[keep] = tot;
            stats.cont_area[keep] += stats.cont_area[gone];
            stats.cont_c[keep] = math::add(stats.cont_c[keep], stats.cont_c[gone]);
            stats.all_c[keep] = math::add(stats.all_c[keep], stats.all_c[gone]);
            stats.area[gone] = 0.0;
            stats.cont_area[gone] = 0.0;
            let (lat, lon) = math::to_lat_lon(math::normalize(if math::len(loc) > 0.0 {
                loc
            } else {
                stats.cont_c[keep]
            }));
            self.events.push(TectonicEvent {
                time_myr: self.time_myr + dt,
                kind: EventKind::Suture,
                lat,
                lon,
                plates: (keep as u16, gone as u16),
            });
            changed = true;
        }

        // Rifting: large continental plates break up after a randomised incubation
        // (supercontinent instability); big oceanic plates split when plates are scarce.
        let a_min = 0.03 * sphere;
        let alive_count = self.alive_plates();
        let starved = (alive_count as u32) < self.target_plates;
        let plate_girdle = self.plate_girdle(mesh, landmass_girdle);
        for p in 0..self.plates.len() {
            if alive_count >= MAX_PLATES || !self.plates[p].alive {
                continue;
            }
            let age = self.time_myr - self.plates[p].born_myr;
            let (girdle, in_supercontinent) = plate_girdle[p];
            let cont = stats.cont_area[p] >= a_min;
            // The ocean floor a plate carries splits off once it is as large as the largest
            // oceanic plates, whether or not the plate also carries a continent: sutures
            // would otherwise weld plates into one spanning most of the globe.
            let ocean_big = stats.area[p] - stats.cont_area[p]
                > if starved { 0.08 } else { 0.22 } * sphere
                && age > if starved { 10.0 } else { 50.0 };
            if !cont && !ocean_big {
                continue;
            }
            let mut did = false;
            if cont {
                // Per-plate incubation time, stable for the plate's lifetime.
                let pk = Key(0x7269_6674 ^ (p as u64) ^ self.plates[p].born_myr.to_bits());
                let t0 = 20.0 + 80.0 * pk.unit(0, 0, 0);
                // Every plate holding part of a supercontinent sits on the mantle that has
                // warmed under it since it assembled, rift halves included.
                let age = match self.supercontinent_since_myr {
                    Some(since) if in_supercontinent => age.max(self.time_myr - since),
                    _ => age,
                };
                let ramp = math::smoothstep(t0, t0 + 60.0, age);
                // The mantle under the continent keeps warming while it stays whole, so the
                // rifting rate grows past the ramp. Part of the warming is insulation; the
                // rest is the return flow of the subduction girdle, which rises under the
                // landmass only as far as trenches ring it (Zhong et al. 2007; Heron &
                // Lowman 2011). Rollback of the girdle's trenches also stretches the
                // landmass directly, from the moment it is ringed (Collins 2003).
                let upwelling = INSULATION_SHARE + (1.0 - INSULATION_SHARE) * girdle;
                let warming = 1.0 + (age - t0 - 60.0).max(0.0) / WARMING_MYR * upwelling;
                let rollback = 1.0 + ROLLBACK_GAIN * girdle;
                let prob = dt / 220.0
                    * mh
                    * (stats.cont_area[p] / a_min).min(4.0)
                    * ramp
                    * warming
                    * rollback;
                if key.unit(p as u64, 21, 0) < prob {
                    did = self.rift_continent(mesh, params, key, p, &stats, girdle);
                }
            }
            if !did && ocean_big {
                let prob = if starved {
                    dt / 20.0 * mh
                } else {
                    dt / 250.0 * mh
                };
                if key.unit(p as u64, 24, 0) < prob {
                    // Shedding ocean floor leaves a continent's rifting clock running.
                    let born = self.plates[p].born_myr;
                    did = self.rift_ocean(mesh, params, key, p, &stats);
                    if cont {
                        self.plates[p].born_myr = born;
                    }
                }
            }
            if did {
                changed = true;
                if !starved {
                    break; // at most one rift per step unless plates are scarce
                }
            }
        }

        changed |= self.start_subduction(mesh, params, key);

        // Microplates: occasionally a small spinning plate breaks off at a triple junction.
        let alive_count = self.alive_plates();
        let micro_cap = (self.target_plates as usize * 3 / 2).max(self.target_plates as usize + 4);
        if alive_count < micro_cap.min(MAX_PLATES) && key.unit(0, 80, 0) < dt / 45.0 * mh {
            let mut best: Option<(u64, usize)> = None;
            for c in 0..mesh.len() {
                if is_cont(self.crust[c]) {
                    continue;
                }
                let mut ids = [self.plate[c]; 3];
                let mut k = 1;
                for &nb in mesh.neighbors(c) {
                    let q = self.plate[nb as usize];
                    if k < 3 && !ids[..k].contains(&q) {
                        ids[k] = q;
                        k += 1;
                    }
                }
                if k >= 3 {
                    let h = key.hash(c as u64, 81, 0);
                    if best.is_none_or(|b| h < b.0) {
                        best = Some((h, c));
                    }
                }
            }
            if let Some((_, seed)) = best {
                let p = self.plate[seed] as usize;
                let r = mesh.spacing * (3.0 + 4.0 * key.unit(0, 82, 0));
                let cells = self.flood(mesh, seed, p, r, true);
                if cells.len() >= 8 {
                    let mut w = [0.0; 3];
                    let mut drive = [0.0; 3];
                    let mut k = 0.0;
                    for &nb in mesh.neighbors(seed).iter() {
                        let q = &self.plates[self.plate[nb as usize] as usize];
                        w = math::add(w, q.w);
                        drive = math::add(drive, q.drive);
                        k += 1.0;
                    }
                    let sp = mesh.points[seed];
                    let spin = math::scale(
                        sp,
                        cm(15.0 + 25.0 * key.unit(0, 83, 0)) * key.signed(0, 84, 0).signum(),
                    );
                    let w = math::add(math::scale(w, 1.0 / k), spin);
                    let id = self.new_plate(w, math::scale(drive, 1.0 / k), spin);
                    self.inherit_subduction_zones(p as u16, id);
                    for c in cells {
                        self.plate[c] = id;
                    }
                    let (lat, lon) = math::to_lat_lon(sp);
                    self.events.push(TectonicEvent {
                        time_myr: self.time_myr + dt,
                        kind: EventKind::Microplate,
                        lat,
                        lon,
                        plates: (p as u16, id),
                    });
                    changed = true;
                }
            }
        }

        // Tiny plates (rift crumbs, old microplates) are captured by their main neighbour.
        if changed {
            stats = self.plate_stats(mesh);
        }
        let tiny = 0.002 * sphere;
        for p in 0..self.plates.len() {
            let pl = &self.plates[p];
            if !pl.alive || stats.area[p] >= tiny || self.time_myr - pl.born_myr < 30.0 {
                continue;
            }
            let cells: Vec<usize> = (0..mesh.len())
                .filter(|&c| self.plate[c] as usize == p)
                .collect();
            let Some(keep) = self.main_neighbor(mesh, p as u16, &cells) else {
                continue;
            };
            let keep = keep as usize;
            if !self.plates[keep].alive {
                continue;
            }
            self.merge_plate(p, keep);
            stats.area[keep] += stats.area[p];
            stats.area[p] = 0.0;
            changed = true;
        }
        changed
    }

    /// Cells of plate `p` reachable from `seed` within angular distance `r`
    /// (oceanic cells only if `ocean_only`).
    fn flood(
        &self,
        mesh: &SphereMesh,
        seed: usize,
        p: usize,
        r: f64,
        ocean_only: bool,
    ) -> Vec<usize> {
        self.flood_where(mesh, seed, p, r, |c| !ocean_only || !is_cont(self.crust[c]))
    }

    /// Cells of plate `p` that pass `keep`, reachable from `seed` through such cells within
    /// angular distance `r`.
    fn flood_where(
        &self,
        mesh: &SphereMesh,
        seed: usize,
        p: usize,
        r: f64,
        keep: impl Fn(usize) -> bool,
    ) -> Vec<usize> {
        let ok = |c: usize| self.plate[c] as usize == p && keep(c) && mesh.dist(seed, c) <= r;
        let mut seen = vec![false; mesh.len()];
        let mut out = vec![seed];
        seen[seed] = true;
        let mut i = 0;
        while i < out.len() {
            let c = out[i];
            i += 1;
            for &nb in mesh.neighbors(c) {
                let nb = nb as usize;
                if !seen[nb] && ok(nb) {
                    seen[nb] = true;
                    out.push(nb);
                }
            }
        }
        out.sort_unstable();
        out
    }

    /// Direction (unit tangent at `seed`) in which old floor founders at a weak zone it shares
    /// with `over`: across the weak zone, toward the middle of the younger floor or continent
    /// of `over`'s plate within `WEAK_ZONE_CELLS`.
    fn founder_direction(&self, mesh: &SphereMesh, seed: usize, over: usize) -> Vec3 {
        let from = mesh.points[seed];
        let reach = WEAK_ZONE_CELLS * mesh.spacing;
        let across = (0..mesh.len())
            .filter(|&c| self.plate[c] == self.plate[over] && mesh.dist(seed, c) <= reach)
            .filter(|&c| self.is_weaker(seed, c))
            .fold(tangent_to(from, mesh.points[over]), |sum, c| {
                math::add(sum, tangent_to(from, mesh.points[c]))
            });
        math::normalize(across)
    }

    /// Whether `other` is a continent or ocean floor `AGE_CONTRAST_MYR` younger than ocean cell
    /// `c`, so that floor at `c` can founder beneath it.
    fn is_weaker(&self, c: usize, other: usize) -> bool {
        is_cont(self.crust[other]) || self.age[other] + AGE_CONTRAST_MYR <= self.age[c]
    }

    /// The part of plate `p` that sinks when a trench starts at `seed` and dips under `over`:
    /// everything behind the trench line, out to the plate's far edge. The slab pulls the whole
    /// plate, so a continent behind the trench rides along (India behind the Tethys floor); each
    /// continent stays whole, on the side that holds most of it.
    fn sinking_side(&self, mesh: &SphereMesh, seed: usize, over: usize, p: usize) -> Vec<usize> {
        let toward = self.founder_direction(mesh, seed, over);
        let behind = |c: usize| math::dot(mesh.points[c], toward) <= 0.5 * mesh.spacing;
        let mut sinks = vec![false; mesh.len()];
        let mut seen = vec![false; mesh.len()];
        for c in 0..mesh.len() {
            if self.plate[c] as usize != p || seen[c] {
                continue;
            }
            if !is_cont(self.crust[c]) {
                sinks[c] = behind(c);
                continue;
            }
            let continent =
                self.flood_where(mesh, c, p, std::f64::consts::PI, |q| is_cont(self.crust[q]));
            let area = |cells: &mut dyn Iterator<Item = &usize>| -> f64 {
                cells.map(|&q| mesh.area[q]).sum()
            };
            let rides = !continent.contains(&over)
                && area(&mut continent.iter().filter(|&&q| behind(q)))
                    > 0.5 * area(&mut continent.iter());
            for q in continent {
                seen[q] = true;
                sinks[q] = rides;
            }
        }
        self.flood_where(mesh, seed, p, std::f64::consts::PI, |c| sinks[c])
    }

    /// Subduction initiation: old ocean floor founders where the lithosphere is weak, on a plate
    /// boundary, at a passive margin or where it abuts younger, more buoyant floor across a
    /// fracture zone (Stern 2004). Starts follow one another at random intervals until the step
    /// is used up, so the chance at a given set of sites does not depend on the step length. A pair
    /// of plates starts at most once per step, because its boundary is classified again only in the
    /// next one, and a plate that cannot split at the chosen site is not tried again in that step.
    /// Returns whether a plate was split.
    fn start_subduction(&mut self, mesh: &SphereMesh, params: &SimParams, key: Key) -> bool {
        let heated_myr = params.dt * params.mantle_heat;
        let ordered = |a: u16, b: u16| (a.min(b), a.max(b));
        let mut started = BTreeSet::new();
        let mut split = false;
        for (channel, on_boundary) in [(70, true), (72, false)] {
            let mut waited_myr = 0.0;
            for draw in 0.. {
                let sites: Vec<_> = self
                    .initiation_sites(mesh, params.radius_km)
                    .into_iter()
                    .filter(|&(seed, toward, _)| {
                        let (p, over) = (self.plate[seed], self.plate[toward]);
                        (p != over) == on_boundary && !started.contains(&ordered(p, over))
                    })
                    .collect();
                let starts_per_myr = INITIATION_RATE * sites.iter().map(|site| site.2).sum::<f64>();
                waited_myr -= math::ln(1.0 - key.unit(draw, channel, 0)) / starts_per_myr;
                let Some((seed, toward)) = pick_site(&sites, key.unit(draw, channel + 1, 0))
                    .filter(|_| waited_myr <= heated_myr && self.alive_plates() < MAX_PLATES)
                else {
                    break;
                };
                split |= self.initiate_subduction(mesh, params, seed, toward);
                started.insert(ordered(self.plate[seed], self.plate[toward]));
            }
        }
        split
    }

    /// Starts a trench at weak-zone cell `seed`, sinking toward neighbor cell `toward`, and pushes
    /// it shut. On a plate boundary no plate is split; inside a plate everything behind the trench
    /// becomes the sinking plate, unless either side would be too small or too little old floor
    /// would sink. Returns whether a plate was split.
    fn initiate_subduction(
        &mut self,
        mesh: &SphereMesh,
        params: &SimParams,
        seed: usize,
        toward: usize,
    ) -> bool {
        let (p, over) = (self.plate[seed], self.plate[toward]);
        let point = mesh.points[seed];
        let axis = math::cross(point, self.founder_direction(mesh, seed, toward));
        let speed = cm_per_yr_to_rad_per_myr(INITIATION_PUSH_CM, params.radius_km);
        let push = math::scale(axis, speed * params.mantle_heat);
        let split = over == p;
        let sinks = if split {
            let sinking = self.sinking_side(mesh, seed, toward, p as usize);
            let area = |cells: &mut dyn Iterator<Item = usize>| -> f64 {
                cells.map(|c| mesh.area[c]).sum()
            };
            let behind = area(&mut sinking.iter().copied());
            let whole = area(&mut (0..mesh.len()).filter(|&c| self.plate[c] == p));
            let old_floor =
                area(&mut sinking.iter().copied().filter(|&c| {
                    !is_cont(self.crust[c]) && f64::from(self.age[c]) > OLD_FLOOR_MYR
                }));
            let sphere = 4.0 * math::PI;
            let smallest = MIN_FOUNDER_AREA * sphere;
            if behind <= smallest
                || whole - behind <= smallest
                || old_floor < MIN_OLD_FLOOR_AREA * sphere
            {
                return false;
            }
            let id = self.split_plate(p);
            let plate = &mut self.plates[id as usize];
            plate.boost = [0.0; 3];
            if !sinking.iter().any(|&c| is_cont(self.crust[c])) {
                plate.born_myr = self.time_myr;
                plate.rift_prior_myr = None;
            }
            for c in sinking {
                self.plate[c] = id;
            }
            id
        } else {
            p
        };
        let plate = &mut self.plates[sinks as usize];
        plate.w = math::add(plate.w, push);
        plate.boost = math::add(plate.boost, push);
        self.start_trench(over, sinks);
        let (lat, lon) = math::to_lat_lon(point);
        self.events.push(TectonicEvent {
            time_myr: self.time_myr + params.dt,
            kind: EventKind::SubductionStart {
                at_margin: is_cont(self.crust[toward]),
            },
            lat,
            lon,
            plates: (over, sinks),
        });
        split
    }

    /// Starts a trench where ocean floor of `sub` sinks beneath ocean floor of `over`. A
    /// trench of the opposite direction lives on only along continental margins, as the Pacific
    /// sinks under North Island while Australia sinks under the Pacific south of New Zealand.
    fn start_trench(&mut self, over: u16, sub: u16) {
        if let Some(opposite) = self.subduction_zones.get_mut(&(sub, over)) {
            opposite.beneath_ocean = false;
        }
        let now = self.time_myr;
        let zone = self
            .subduction_zones
            .entry((over, sub))
            .or_insert(SubductionZone {
                slab_km: 0.0,
                seen_myr: now,
                beneath_ocean: true,
                turned_myr: now,
            });
        zone.beneath_ocean = true;
        zone.turned_myr = now;
    }

    /// Whether floor of `sub` started to founder beneath `over` so lately that the slab of the
    /// opposite trench, which it replaced, still hangs.
    fn turned_lately(&self, over: u16, sub: u16) -> bool {
        self.subduction_zones.get(&(over, sub)).is_some_and(|zone| {
            zone.beneath_ocean && self.time_myr - zone.turned_myr < TRENCH_MEMORY_MYR
        })
    }

    /// Pairs `(over, sub)` of plates whose ocean trench could turn so that `sub` sinks: along their
    /// boundary the floor of `sub`, which now overrides, is on average the older one. A trench
    /// turns as a whole, so the whole of it must have cause to.
    fn trenches_that_can_turn(&self, mesh: &SphereMesh) -> BTreeSet<(u16, u16)> {
        let mut older_by: BTreeMap<(u16, u16), f64> = BTreeMap::new();
        for c in (0..mesh.len()).filter(|&c| !is_cont(self.crust[c])) {
            for &nb in mesh.neighbors(c) {
                let nb = nb as usize;
                let (over, sub) = (self.plate[nb], self.plate[c]);
                if over != sub && !is_cont(self.crust[nb]) && self.sinks_beneath_ocean(sub, over) {
                    *older_by.entry((over, sub)).or_default() +=
                        f64::from(self.age[c]) - f64::from(self.age[nb]);
                }
            }
        }
        older_by.retain(|_, older_by| *older_by > 0.0);
        older_by.into_keys().collect()
    }

    /// The neighbor beneath which old floor at `c` would founder: one across a plate boundary
    /// before one inside the plate, then the youngest ocean floor, then the plate's own
    /// continent. `None` where nothing beside `c` is weak, it already sinks there, or the trench
    /// that sinks the other way has only just turned or is not among those that `can_turn`.
    fn weakest_neighbor(
        &self,
        mesh: &SphereMesh,
        c: usize,
        can_turn: &BTreeSet<(u16, u16)>,
    ) -> Option<usize> {
        let p = self.plate[c];
        let strength = |nb: usize| {
            let age = if is_cont(self.crust[nb]) {
                f32::INFINITY
            } else {
                self.age[nb]
            };
            (self.plate[nb] == p, age)
        };
        mesh.neighbors(c)
            .iter()
            .map(|&nb| nb as usize)
            .filter(|&nb| {
                self.is_weaker(c, nb)
                    && (!is_cont(self.crust[nb]) || self.plate[nb] == p)
                    && !self.sinks_beneath_ocean(self.plate[nb], p)
                    && !self.turned_lately(p, self.plate[nb])
                    && (!self.sinks_beneath_ocean(p, self.plate[nb])
                        || can_turn.contains(&(self.plate[nb], p)))
            })
            .min_by(|&a, &b| {
                let ((a_inside, a_age), (b_inside, b_age)) = (strength(a), strength(b));
                a_inside
                    .cmp(&b_inside)
                    .then(a_age.total_cmp(&b_age))
                    .then(a.cmp(&b))
            })
    }

    /// Weak zones where old ocean floor can founder: `(cell, neighbour it sinks toward,
    /// weight)`. A site is an oceanic cell older than `FOUNDER_AGE_MYR` that is not already
    /// subducting, next to continental crust of its own plate (a passive margin) or to ocean
    /// floor at least `AGE_CONTRAST_MYR` younger (a fracture zone, fossil ridge or transform).
    /// The weight is the site's length (1000 km) times the cube of the old floor's excess age:
    /// the area of Earth's floor falls about linearly with age to nothing near 180 Myr
    /// (Parsons 1982), so the chance that floor sinks climbs steeply as it nears that age.
    fn initiation_sites(&self, mesh: &SphereMesh, radius_km: f64) -> Vec<(usize, usize, f64)> {
        let t0 = FOUNDER_AGE_MYR;
        let can_turn = self.trenches_that_can_turn(mesh);
        (0..mesh.len())
            .filter_map(|c| {
                let age = self.age[c];
                if is_cont(self.crust[c])
                    || f64::from(age) <= t0
                    || self.boundary[c] == Boundary::Subduction as u8
                    || self.boundary[c] == Boundary::Convergent as u8
                    || self.boundary[c] == Boundary::Divergent as u8
                {
                    return None;
                }
                let p = self.plate[c];
                let toward = self.weakest_neighbor(mesh, c, &can_turn)?;
                let over = self.plate[toward];
                let length = math::sqrt(mesh.area[c]) * radius_km / 1000.0;
                let excess = (f64::from(age) - t0) / FOUNDER_AGE_SCALE_MYR;
                let weakness = if over == p { INTRAPLATE_WEAKNESS } else { 1.0 };
                Some((c, toward, length * weakness * excess * math::sq(excess)))
            })
            .collect()
    }

    /// Splits continental plate `p`. The rift follows the weakest short path across the
    /// continent (necks, old sutures and orogens) that leaves two substantial halves;
    /// sometimes it is a three-armed rift around a triple junction.
    fn rift_continent(
        &mut self,
        mesh: &SphereMesh,
        params: &SimParams,
        key: Key,
        p: usize,
        stats: &PlateStats,
        girdle: f64,
    ) -> bool {
        let pu = p as u64;
        let mut c0 = math::normalize(stats.cont_c[p]);
        let mut r_cont = math::sqrt(stats.cont_area[p] / math::PI);
        let cells: Vec<usize> = (0..mesh.len())
            .filter(|&c| self.plate[c] as usize == p)
            .collect();
        let mut cont_cells: Vec<usize> = cells
            .iter()
            .copied()
            .filter(|&c| is_cont(self.crust[c]))
            .collect();
        // The rift splits the plate's largest continental block; other blocks on the plate
        // go whole to one side.
        let (_, comps) = graph::components(mesh, |c| {
            self.plate[c] as usize == p && is_cont(self.crust[c])
        });
        let main_block = comps
            .iter()
            .enumerate()
            .max_by(|a, b| a.1.len().cmp(&b.1.len()).then(b.0.cmp(&a.0)))
            .map(|(i, _)| i as u32);
        let mut in_block = Vec::new();
        if let Some(mb) = main_block {
            cont_cells = comps[mb as usize].iter().map(|&c| c as usize).collect();
            cont_cells.sort_unstable();
            let mut s = [0.0; 3];
            let mut a = 0.0;
            for &c in &cont_cells {
                s = math::add(s, math::scale(mesh.points[c], mesh.area[c]));
                a += mesh.area[c];
            }
            c0 = math::normalize(s);
            r_cont = math::sqrt(a / math::PI);
            in_block = vec![false; mesh.len()];
            for &c in &cont_cells {
                in_block[c] = true;
            }
        }
        let band = 1.5 * mesh.spacing;
        let mut best: Option<(f64, Vec3, Vec3, f64)> = None;
        for j in 0..24u64 {
            let (e, nn) = math::tangent_basis(c0);
            let a = key.unit(pu, 50, j) * math::TAU;
            let axis = math::add(math::scale(e, math::cos(a)), math::scale(nn, math::sin(a)));
            let o = math::rotate(c0, axis, 0.4 * r_cont * key.unit(pu, 51, j));
            let (e, nn) = math::tangent_basis(o);
            let th = key.unit(pu, 52, j) * math::TAU;
            let t = math::add(
                math::scale(e, math::cos(th)),
                math::scale(nn, math::sin(th)),
            );
            let m = math::normalize(math::cross(o, t));
            let (mut sa, mut sb, mut cross_a, mut weak, mut crat) = (0.0, 0.0, 0.0, 0.0, 0.0);
            for &c in &cont_cells {
                let s = math::dot(mesh.points[c], m);
                let ar = mesh.area[c];
                if s > 0.0 {
                    sa += ar;
                } else {
                    sb += ar;
                }
                if s.abs() < band {
                    cross_a += ar;
                    let ct = self.crust[c];
                    if ct == CrustType::Craton as u8 {
                        crat += ar;
                    }
                    if ct == CrustType::Orogen as u8
                        || ct == CrustType::Rift as u8
                        || ct == CrustType::VolcanicArc as u8
                        || self.thick[c] > 40.0
                    {
                        weak += ar;
                    }
                }
            }
            let bal = sa.min(sb) / (sa + sb).max(1e-12);
            if bal < 0.2 {
                continue;
            }
            if !in_block.is_empty() {
                // Both halves must stay broad: reject cuts that leave a strip (most of a
                // half's cells on its coast or on the rift).
                let (mut edge, mut tot) = ([0usize; 2], [0usize; 2]);
                for &c in &cont_cells {
                    let sd = usize::from(math::dot(mesh.points[c], m) > 0.0);
                    tot[sd] += 1;
                    if mesh.neighbors(c).iter().any(|&nb| {
                        let nb = nb as usize;
                        !in_block[nb] || usize::from(math::dot(mesh.points[nb], m) > 0.0) != sd
                    }) {
                        edge[sd] += 1;
                    }
                }
                if (0..2).any(|k| edge[k] * 100 > tot[k].max(1) * 40) {
                    continue;
                }
            }
            let k_crat = 4.0;
            // A cut that would close behind its pole re-welds the halves at once: weigh the
            // closing crust like craton.
            let (_, closing) = rift_opening(mesh, &cont_cells, o, m, band + RIFT_WOBBLE);
            // Under girdle tension the landmass fails first along its weak belts: old
            // sutures, arcs and earlier rifts (the Wilson cycle reopens old oceans).
            let k_weak = 0.7 * (1.0 + girdle);
            let score = cross_a * (1.25 - bal) - k_weak * weak + k_crat * (crat + closing);
            if best.as_ref().is_none_or(|b| score < b.0) {
                best = Some((score, o, m, crat));
            }
        }
        let Some((_, o, m, crat)) = best else {
            return false;
        };
        // Cratons resist rifting: no breakup through more than a sliver of craton.
        let cell_a = 4.0 * math::PI / mesh.len() as f64;
        // A supercontinent (≥ 6 % of the sphere) usually tears anyway, along its weakest
        // line: insulated mantle beneath it drives breakup. Refusing half of these cuts kept
        // supercontinents together too long, with wide shelves and low coastal plains.
        let big = stats.cont_area[p] >= 2.0 * 0.03 * 4.0 * math::PI;
        if crat > 3.0 * cell_a && (!big || key.unit(pu, 57, 0) > 0.85) {
            return false;
        }
        let nseed = key.derive("rift-noise").child(pu).0;
        let wobble = |q: Vec3| RIFT_WOBBLE * noise::fbm(nseed, math::scale(q, 2.5), 3, 2.0, 0.5);
        let s = cm_per_yr_to_rad_per_myr(2.0 + 3.0 * key.unit(pu, 23, 0), params.radius_km)
            * params.mantle_heat;
        let w_old = self.plates[p].w;
        let drive = self.plates[p].drive;
        let rift_prior = Some(self.plates[p].born_myr);
        self.plates[p].born_myr = self.time_myr;
        self.plates[p].rift_prior_myr = rift_prior;
        let three = key.unit(pu, 53, 0) < 0.3;
        let mut arms_ok = false;
        let mut new_id = p as u16;
        if three {
            // Triple junction: three arms ~120° apart from `o`, each sector drifts outward.
            let (e, nn) = math::tangent_basis(o);
            let a0 = key.unit(pu, 54, 0) * math::TAU;
            let arms = [
                a0,
                a0 + math::TAU / 3.0 + 0.5 * key.signed(pu, 55, 0),
                a0 + 2.0 * math::TAU / 3.0 + 0.5 * key.signed(pu, 56, 0),
            ];
            let sector = |q: Vec3| -> usize {
                let ang = math::atan2(math::dot(q, nn), math::dot(q, e)) + 3.0 * wobble(q);
                // Sector k spans counter-clockwise from arm k to arm k+1.
                (0..3)
                    .find(|&k| {
                        let span = (arms[(k + 1) % 3] - arms[k]).rem_euclid(math::TAU);
                        (ang - arms[k]).rem_euclid(math::TAU) < span
                    })
                    .unwrap_or(2)
            };
            let mut area = [0.0; 3];
            let sec: Vec<usize> = cells.iter().map(|&c| sector(mesh.points[c])).collect();
            for (i, &c) in cells.iter().enumerate() {
                if is_cont(self.crust[c]) && (in_block.is_empty() || in_block[c]) {
                    area[sec[i]] += mesh.area[c];
                }
            }
            let tot: f64 = area.iter().sum();
            let min_sec = if in_block.is_empty() { 0.12 } else { 0.2 };
            // Arms through cratons: count craton cells on a sector boundary.
            let crat_ok = {
                let mut sec_of = vec![u8::MAX; mesh.len()];
                for (i, &c) in cells.iter().enumerate() {
                    sec_of[c] = sec[i] as u8;
                }
                let k = cells
                    .iter()
                    .filter(|&&c| {
                        self.crust[c] == CrustType::Craton as u8
                            && mesh.neighbors(c).iter().any(|&nb| {
                                let s = sec_of[nb as usize];
                                s != u8::MAX && s != sec_of[c]
                            })
                    })
                    .count();
                k <= 4
            };
            if crat_ok && area.iter().all(|&a| a > min_sec * tot) {
                arms_ok = true;
                let mut ids = [p as u16; 3];
                for (k, id) in ids.iter_mut().enumerate() {
                    let mid = arms[k] + 0.5 * (arms[(k + 1) % 3] - arms[k]).rem_euclid(math::TAU);
                    let d = math::add(
                        math::scale(e, math::cos(mid)),
                        math::scale(nn, math::sin(mid)),
                    );
                    let boost = math::scale(math::cross(o, d), 0.5 * s);
                    if k == 0 {
                        self.plates[p].w = math::add(w_old, boost);
                        self.plates[p].boost = math::add(self.plates[p].boost, boost);
                        self.plates[p].drive = math::add(drive, boost);
                    } else {
                        *id =
                            self.new_plate(math::add(w_old, boost), math::add(drive, boost), boost);
                        self.plates[*id as usize].rift_prior_myr = rift_prior;
                        self.inherit_subduction_zones(p as u16, *id);
                        new_id = *id;
                    }
                }
                for (i, &c) in cells.iter().enumerate() {
                    self.plate[c] = ids[sec[i]];
                }
            }
        }
        if !arms_ok {
            let (pole, _) = rift_opening(mesh, &cont_cells, o, m, band + RIFT_WOBBLE);
            let r = math::scale(pole, 0.5 * s);
            self.plates[p].w = math::sub(w_old, r);
            self.plates[p].boost = math::sub(self.plates[p].boost, r);
            self.plates[p].drive = math::sub(drive, r);
            let id = self.new_plate(math::add(w_old, r), math::add(drive, r), r);
            self.plates[id as usize].rift_prior_myr = rift_prior;
            self.inherit_subduction_zones(p as u16, id);
            new_id = id;
            for &c in &cells {
                let q = mesh.points[c];
                if math::dot(q, m) + wobble(q) > 0.0 {
                    self.plate[c] = id;
                }
            }
        }
        // Other continental blocks of the plate stay whole, with the plate most of them
        // fell on.
        for (i, comp) in comps.iter().enumerate() {
            if Some(i as u32) == main_block {
                continue;
            }
            let mut tally: BTreeMap<u16, f64> = BTreeMap::new();
            for &c in comp {
                *tally.entry(self.plate[c as usize]).or_insert(0.0) += mesh.area[c as usize];
            }
            if let Some((&q, _)) = tally
                .iter()
                .max_by(|a, b| a.1.total_cmp(b.1).then(b.0.cmp(a.0)))
            {
                for &c in comp {
                    self.plate[c as usize] = q;
                }
            }
        }
        let (lat, lon) = math::to_lat_lon(o);
        self.events.push(TectonicEvent {
            time_myr: self.time_myr + params.dt,
            kind: EventKind::Rift,
            lat,
            lon,
            plates: (p as u16, new_id),
        });
        true
    }

    /// Splits a large oceanic plate along a noisy great circle through its centroid.
    fn rift_ocean(
        &mut self,
        mesh: &SphereMesh,
        params: &SimParams,
        key: Key,
        p: usize,
        stats: &PlateStats,
    ) -> bool {
        let pu = p as u64;
        let c0 = math::normalize(stats.all_c[p]);
        let (e, nn) = math::tangent_basis(c0);
        let th = key.unit(pu, 22, 0) * math::TAU;
        let t = math::add(
            math::scale(e, math::cos(th)),
            math::scale(nn, math::sin(th)),
        );
        let m = math::normalize(math::cross(c0, t));
        let nseed = key.derive("rift-noise").child(pu).0;
        let mut moved = Vec::new();
        for c in 0..mesh.len() {
            if self.plate[c] as usize != p {
                continue;
            }
            let q = mesh.points[c];
            if math::dot(q, m) + 0.08 * noise::fbm(nseed, math::scale(q, 2.5), 3, 2.0, 0.5) > 0.0 {
                moved.push(c);
            }
        }
        {
            // Continental blocks on the plate go whole to the side holding most of them.
            let mut side = vec![false; mesh.len()];
            for &c in &moved {
                side[c] = true;
            }
            let (_, comps) = graph::components(mesh, |c| {
                self.plate[c] as usize == p && is_cont(self.crust[c])
            });
            for comp in comps {
                let (mut a_in, mut a_all) = (0.0, 0.0);
                for &c in &comp {
                    a_all += mesh.area[c as usize];
                    if side[c as usize] {
                        a_in += mesh.area[c as usize];
                    }
                }
                let to = a_in * 2.0 >= a_all;
                for &c in &comp {
                    side[c as usize] = to;
                }
            }
            // The side carrying most of the continental crust keeps the plate and its
            // rifting clock.
            let continental_moved: f64 = (0..mesh.len())
                .filter(|&c| self.plate[c] as usize == p && is_cont(self.crust[c]))
                .map(|c| if side[c] { mesh.area[c] } else { -mesh.area[c] })
                .sum();
            moved = (0..mesh.len())
                .filter(|&c| self.plate[c] as usize == p && side[c] == (continental_moved <= 0.0))
                .collect();
        }
        if moved.is_empty() {
            return false;
        }
        let s = cm_per_yr_to_rad_per_myr(2.0 + 3.0 * key.unit(pu, 23, 0), params.radius_km)
            * params.mantle_heat;
        let r = math::scale(math::cross(c0, m), 0.5 * s);
        let w_old = self.plates[p].w;
        let drive = self.plates[p].drive;
        self.plates[p].w = math::sub(w_old, r);
        self.plates[p].boost = math::sub(self.plates[p].boost, r);
        self.plates[p].born_myr = self.time_myr;
        let id = self.new_plate(math::add(w_old, r), drive, r);
        self.inherit_subduction_zones(p as u16, id);
        for c in moved {
            self.plate[c] = id;
        }
        true
    }

    /// Fast isostatic elevation (m, relative to mantle reference) — before sea-level solve.
    pub fn raw_elevation(&self, g_rel: f64) -> Vec<f32> {
        if self.surf.len() == self.plate.len() {
            return self.surf.clone();
        }
        (0..self.plate.len())
            .map(|c| isostasy(self.crust[c], self.thick[c], self.age[c], g_rel as f32))
            .collect()
    }
}

/// Isostatic elevation of a crust column (m, arbitrary datum; sea level is solved later).
/// Active back-arc basins: regions of one plate that took up back-arc extension in the last
/// step, joining extending cells up to two cells apart (the strips behind neighboring
/// trench cells).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct BackArcBasins {
    pub count: usize,
    /// Total area (sr).
    pub area: f64,
    /// Basins floored at least in part by ocean floor younger than 10 Myr.
    pub spreading: usize,
    /// Basins of at least `MAJOR_BASIN_CELLS` cells (≈ 60 000 km²): the rest are short
    /// trench segments flickering into extension.
    pub major: usize,
}

const MAJOR_BASIN_CELLS: usize = 5;

pub fn back_arc_basins(mesh: &SphereMesh, st: &SimState) -> BackArcBasins {
    let n = mesh.len();
    let mut seen = vec![false; n];
    let mut basins = BackArcBasins::default();
    for start in 0..n {
        if seen[start] || st.backarc[start] <= 0.0 {
            continue;
        }
        seen[start] = true;
        let mut stack = vec![start];
        let mut spreading = false;
        let mut cells = 0;
        while let Some(c) = stack.pop() {
            cells += 1;
            basins.area += mesh.area[c];
            spreading |= !is_cont(st.crust[c]) && st.age[c] < 10.0;
            for &near in mesh.neighbors(c) {
                for &nb in std::iter::once(&near).chain(mesh.neighbors(near as usize)) {
                    let nb = nb as usize;
                    if !seen[nb] && st.backarc[nb] > 0.0 && st.plate[nb] == st.plate[c] {
                        seen[nb] = true;
                        stack.push(nb);
                    }
                }
            }
        }
        basins.count += 1;
        basins.spreading += usize::from(spreading);
        basins.major += usize::from(cells >= MAJOR_BASIN_CELLS);
    }
    basins
}

#[inline]
pub fn isostasy(crust: u8, thick: f32, age: f32, g_rel: f32) -> f32 {
    let lift = 150.0 / g_rel; // m per km of extra crust (Airy, ρc/ρm ≈ 0.85)
    if is_cont(crust) {
        400.0 + (thick - CONT_THICKNESS) * lift
    } else {
        -ocean_depth_gdh1(age) + (thick - OCEAN_THICKNESS) * lift
    }
}

/// Coast hops of the stretched-margin strip (≈ 200 km on the Draft mesh) whose crust keeps
/// the margin profile in both directions: its thickness is set by rifting and thermal
/// subsidence of the margin, not by the erosion history of the coast.
const MARGIN_STRIP_HOPS: u8 = 2;

/// One relaxation step of stable continental crust (`Continental`, `Craton`) of thickness
/// `th` toward the margin profile `tgt`, `hops` cells from the coast, with step fractions
/// `ef` (18 Myr, margin stretching) and `ek` (lower-crustal flow). Inland, crust only thins
/// toward the profile: crust that erosion thinned stays thin, so eroded rock is not
/// regrown (crust is added by convergence, magmatism and buried sediment).
#[inline]
pub fn relax_stable(th: f32, tgt: f32, hops: u8, ef: f32, ek: f32) -> f32 {
    if th > tgt {
        th - (th - tgt) * if hops <= 5 { ef } else { ek }
    } else if hops <= MARGIN_STRIP_HOPS {
        th + (tgt - th) * ef
    } else {
        th
    }
}

/// Rate (rad/Myr) at which the plates around gap cell `c` move apart: the largest, over pairs
/// of plates within two cells, of the rate of change of the distance between their local
/// crust centroids. Positive at a spreading ridge, about zero along a transform, negative
/// where plates converge.
fn gap_opening(mesh: &SphereMesh, st: &SimState, c: usize) -> f64 {
    let mut ids = [u16::MAX; 8];
    let mut sums = [[0.0f64; 3]; 8];
    let mut k = 0;
    let mut add = |x: usize| {
        if st.src[x] == u32::MAX {
            return;
        }
        let p = st.plate[x];
        let i = match ids[..k].iter().position(|&q| q == p) {
            Some(i) => i,
            None if k < ids.len() => {
                ids[k] = p;
                k += 1;
                k - 1
            }
            None => return,
        };
        sums[i] = math::add(sums[i], mesh.points[x]);
    };
    let mut ring = [u32::MAX; 64];
    let mut nr = 0;
    for &a in mesh.neighbors(c) {
        for &b in std::iter::once(&a).chain(mesh.neighbors(a as usize)) {
            if b as usize != c && !ring[..nr].contains(&b) && nr < ring.len() {
                ring[nr] = b;
                nr += 1;
            }
        }
    }
    for &x in &ring[..nr] {
        add(x as usize);
    }
    let mut best = f64::NEG_INFINITY;
    for i in 0..k {
        for j in i + 1..k {
            let (xi, xj) = (math::normalize(sums[i]), math::normalize(sums[j]));
            let d = math::sub(xj, xi);
            let len = math::len(d);
            if len < 1e-12 {
                continue;
            }
            let rel = math::sub(
                st.plates[ids[j] as usize].velocity(xj),
                st.plates[ids[i] as usize].velocity(xi),
            );
            best = best.max(math::dot(rel, d) / len);
        }
    }
    best
}

/// Oceanic crust next to gap cell `c` to fill it from where the plates are not moving apart:
/// the same plate's first oceanic neighbour, else any oceanic neighbour (previous step).
fn fill_source(mesh: &SphereMesh, st: &SimState, c: usize, plate: u16) -> Option<usize> {
    let nbs = mesh.neighbors(c);
    let ocean = |x: usize| st.crust[x] == CrustType::Oceanic as u8;
    nbs.iter()
        .map(|&x| x as usize)
        .find(|&x| st.plate[x] == plate && ocean(x))
        .or_else(|| nbs.iter().map(|&x| x as usize).find(|&x| ocean(x)))
}

/// Distance (km) from a coast within which a trench's rollback pulls that margin: trenches
/// lie ≈ 100–300 km off an Andean margin and farther behind a back-arc basin.
const GIRDLE_REACH_KM: f64 = 400.0;

/// Largest offset of a continental rift from its great circle (radians).
const RIFT_WOBBLE: f64 = 0.05;
/// Lifetime (Myr) of a failed continental rift: halves whose continents meet again sooner
/// never opened an ocean between them (the Midcontinent Rift was active ≈ 25 Myr, Stein et
/// al. 2018).
const FAILED_RIFT_MYR: f64 = 50.0;
/// Time (Myr) over which the warming mantle adds the base rifting rate again once a
/// continent's incubation ramp is complete, under a landmass fully ringed by subduction: the
/// mantle under a supercontinent warms by ≈ 100 K over ≈ 100–200 Myr (Coltice et al. 2007,
/// *Geology* 35).
const WARMING_MYR: f64 = 100.0;
/// Share of that warming due to continental insulation alone; the rest is the return flow
/// of the subduction girdle (Lenardic et al. 2005; Heron & Lowman 2011).
const INSULATION_SHARE: f64 = 0.35;
/// Rifting-rate gain from the extension that rollback of a full subduction girdle puts on
/// the landmass inside it.
const ROLLBACK_GAIN: f64 = 1.0;
/// Share of the continental crust a connected landmass must hold for the mantle under it to
/// drive dispersal of the whole assembly (the cadence measure's breakup level).
const SUPERCONTINENT_SHARE: f64 = 0.65;
/// How closely the continents must be gathered (`shape::clustering`) for that. Tuned, between today's
/// Earth (≈ 0.52) and Pangaea (0.73–0.81). Looser than `shape::GATHERED` on purpose: the mantle stays
/// warm while a supercontinent assembles and breaks up. In plate reconstructions this limit and the
/// one above hold for most of the time from ≈ 350 to ≈ 60 Ma, around Pangaea at 320–160 Ma.
const SUPERCONTINENT_CLUSTERING: f64 = 0.55;
/// Speed (cm/yr) of the dispersal flow 90° from the upwelling of a warmed supercontinent
/// fully ringed by subduction: trenches retreat ≈ 1–4 cm/yr (Schellart et al. 2008), and
/// Pangaea's fragments first drifted apart at ≈ 1–3 cm/yr.
const DISPERSAL_CM_PER_YR: f64 = 2.0;

/// Angular distance (radians) from a rift's Euler pole within which the crossing opens
/// too slowly to part before the rift's drift decays: the halves pivot there, stay joined
/// and weld back.
const RIFT_PIVOT_RAD: f64 = 0.35;

/// Continental area of a crossing (angle along the cut, area) on its opening side within
/// the pivot distance of the pole at angle `pole` or of its antipode.
fn pivoting(crossing: &[(f64, f64)], pole: f64) -> f64 {
    crossing
        .iter()
        .filter(|cell| {
            let from_pole = (cell.0 - pole).rem_euclid(math::TAU);
            from_pole < RIFT_PIVOT_RAD
                || (from_pole > math::PI - RIFT_PIVOT_RAD && from_pole <= math::PI)
        })
        .map(|cell| cell.1)
        .sum()
}

/// Distance (cells) between a rift's Euler pole and the continent's end along the rift.
const RIFT_POLE_MARGIN_CELLS: f64 = 2.0;

/// Euler pole of a two-armed rift through `o` with cut-plane normal `m`, and the
/// continental area on the cut that it would close. The pole lies on the cut's great circle,
/// 90° from `o` when the whole crossing opens about that point; otherwise just beyond one end
/// of the crossing, so the rift opens like a zipper from the pole (South Atlantic, Red Sea)
/// instead of closing scissor-like beyond it. A crossing longer than a half circle cannot open
/// whole about any pole: the part past it closes. Crust near the pole or its antipode counts
/// as closing too, since it pivots instead of parting (`pivoting`).
fn rift_opening(
    mesh: &SphereMesh,
    cont_cells: &[usize],
    o: Vec3,
    m: Vec3,
    band: f64,
) -> (Vec3, f64) {
    let along = math::cross(m, o);
    let mut crossing: Vec<(f64, f64)> = cont_cells
        .iter()
        .filter(|&&c| math::dot(mesh.points[c], m).abs() < band)
        .map(|&c| {
            let q = mesh.points[c];
            let angle = math::atan2(math::dot(q, along), math::dot(q, o));
            (angle.rem_euclid(math::TAU), mesh.area[c])
        })
        .collect();
    let pole_at = |angle: f64| {
        math::add(
            math::scale(o, math::cos(angle)),
            math::scale(along, math::sin(angle)),
        )
    };
    let quarter_back = 1.5 * math::PI;
    if crossing.is_empty() {
        return (pole_at(quarter_back), 0.0);
    }
    crossing.sort_by(|a, b| a.0.total_cmp(&b.0));
    // The continent starts after the widest empty arc of the circle.
    let count = crossing.len();
    let (mut gap, mut start) = (0.0, 0);
    for index in 0..count {
        let next = crossing[(index + 1) % count].0;
        let width = (next - crossing[index].0).rem_euclid(math::TAU);
        let width = if count == 1 { math::TAU } else { width };
        if width > gap {
            gap = width;
            start = (index + 1) % count;
        }
    }
    let begin = crossing[start].0;
    let extent = math::TAU - gap;
    let margin = RIFT_POLE_MARGIN_CELLS * mesh.spacing;
    if extent <= math::PI - 2.0 * margin {
        // Pole angles that open the whole crossing, measured from `begin`; prefer 90° from `o`.
        let (from, to) = (extent - math::PI + margin, -margin);
        let preferred = (quarter_back - begin + math::PI).rem_euclid(math::TAU) - math::PI;
        let pole = begin + preferred.clamp(from, to);
        return (pole_at(pole), pivoting(&crossing, pole));
    }
    let pole = begin - margin;
    let closing: f64 = crossing
        .iter()
        .filter(|cell| (cell.0 - pole).rem_euclid(math::TAU) > math::PI)
        .map(|cell| cell.1)
        .sum();
    (pole_at(pole), closing + pivoting(&crossing, pole))
}

/// Depth of sediment-free oceanic basement below the ridge datum (m) for floor of
/// `age_myr`: the GDH1 plate model of Stein & Stein (1992), fitted jointly to depth and
/// heat flow. Half-space √t subsidence while the plate is young, then an exponential
/// approach to 5651 m once the 95 km plate has cooled through, so old floor flattens
/// instead of deepening forever.
#[inline]
pub fn ocean_depth_gdh1(age_myr: f32) -> f32 {
    let t = f64::from(age_myr.max(0.0));
    let d = if t < 20.0 {
        2600.0 + 365.0 * math::sqrt(t)
    } else {
        5651.0 - 2473.0 * math::exp(-0.0278 * t)
    };
    d as f32
}

/// Width (km) of plate base whose drag equals the resistance a subducting plate meets per
/// unit length of trench: bending through the outer rise and the slab's viscous coupling to
/// the upper mantle. Slab pull is balanced partly at the trench, so slab-attached plates
/// approach their slabs' sinking speed instead of speeding up as they shrink (Forsyth &
/// Uyeda 1975; Conrad & Hager 1999). Calibrated so the area-weighted median plate speed is
/// near Earth's ≈ 4 cm/yr (Zahirovic et al. 2015).
const TRENCH_RESISTANCE_KM: f64 = 400.0;
/// Extra basal drag of continental lithosphere per unit area: keels couple 2.5× more strongly
/// to the mantle beneath them, both to the drag at rest and to its large-scale flow. Deep roots
/// raise basal tractions ≈ 2–5× (Conrad & Lithgow-Bertelloni 2006).
const KEEL_DRAG: f64 = 1.5;
/// Time (Myr) over which sunken slabs lose their say in which side of the mantle sinks; shorter
/// in a hotter mantle. A modeling choice: the oldest slabs still seen in the mantle sank ≈ 300 Myr
/// ago (van der Meer et al. 2018).
const SLAB_SINKING_MYR: f64 = 300.0;
/// Speed (cm/yr) of the mantle's one-sided overturn 90° from its downwelling. This flow is imposed
/// and is what gathers the continents; the slabs only choose its direction. Tuned (4 gathers them
/// for too little of the time); Earth's plates move at a median of ≈ 4 (Zahirovic et al. 2015).
const OVERTURN_CM_PER_YR: f64 = 5.0;
/// Time (Myr) over which the overturn grows and dies down. A modeling choice: a slab sinks through the lower mantle at
/// 12 ± 3 mm/yr, in ≈ 180 Myr (van der Meer et al. 2010), so its flow builds up over about half that.
const OVERTURN_GROWTH_MYR: f64 = 100.0;
/// Weight of the last supercontinent's upwelling against the slabs in choosing where the mantle
/// sinks next. A modeling choice: a fully warmed upwelling outweighs the slabs.
const OVERTURN_REPULSION: f64 = 2.0;
/// Push of a mature ridge (cm/yr), on Earth ≈ 2.5–3·10¹² N per meter of boundary (Copley et al.
/// 2010; Parsons & Richter 1980).
const K_RIDGE_CM_YR: f64 = 1.5;
/// Nominal resistance of a continental collision (cm/yr at mantle heat 1). It is a force against the
/// drag of the mantle like the pushes and pulls on a plate, so it scales with heat as they do. Raising the Himalaya and Tibet holds India
/// back with 5–6·10¹² N/m (Copley et al. 2010): 1.8 times a ridge push of 3·10¹², 2.2 times their
/// 2.5·10¹². Only ≈ 70 % of the cells along a straight front count as convergent, so the resistance
/// in effect is ≈ 1.3 ridge pushes.
const K_COLLISION_CM_YR: f64 = 2.75;
/// How long continents press on each other before their plates weld into one (Myr). A modeling
/// choice: India still closes on Asia ≈ 50 Myr after they met, and collision belts are reported to
/// collapse 50–85 Myr after first contact, which is later than the end of the closing.
const COLLISION_MYR: f64 = 70.0;

/// Time (Myr) by which one step advances the clock of a collision. The clock stands for the
/// shortening that two continents of Earth's size take up before they weld: a hotter mantle drives
/// them through it faster, and on a smaller planet they are narrower and have less to give.
fn collision_time(params: &SimParams) -> f64 {
    params.dt * params.mantle_heat * EARTH_RADIUS_KM / params.radius_km
}

/// Age (Myr) by which oceanic lithosphere has cooled through its full plate thickness, so
/// its ridge push stops growing (the plate model flattens at ≈ 80 Myr).
const RIDGE_PUSH_MATURE_MYR: f32 = 80.0;

/// Share of a mature ridge's push that floor of `age_myr` has built up: the push of a
/// cooling plate grows linearly with its age (Turcotte & Schubert 2014, §6.20; Parsons &
/// Richter 1980) and levels off once the plate is mature.
fn ridge_push_share(age_myr: f32) -> f64 {
    f64::from(age_myr.clamp(0.0, RIDGE_PUSH_MATURE_MYR) / RIDGE_PUSH_MATURE_MYR)
}

/// Torque of the ridge-push body force on oceanic cell `c`: the down-slope pull of its
/// cooling lithosphere toward older floor on the same plate, the gradient of the ridge-push
/// share times the cell's area. Summed across a flank it equals the boundary-length push of
/// a mature ridge, and a fraction of it while the ocean behind the ridge is young.
fn ridge_push_torque(mesh: &SphereMesh, st: &SimState, c: usize) -> Vec3 {
    let pc = mesh.points[c];
    let own = ridge_push_share(st.age[c]);
    let neighbors = mesh.neighbors(c);
    let mut gradient = [0.0; 3];
    for &nb in neighbors {
        let nb = nb as usize;
        if st.plate[nb] != st.plate[c] || is_cont(st.crust[nb]) {
            continue;
        }
        let q = mesh.points[nb];
        let distance = math::len(math::sub(q, pc)).max(1e-12);
        let rise = (ridge_push_share(st.age[nb]) - own) / distance;
        gradient = math::add(gradient, math::scale(tangent_to(pc, q), rise));
    }
    // A sum of directional differences over k evenly spread neighbours is k/2 times the
    // gradient.
    let gradient = math::scale(gradient, 2.0 / neighbors.len() as f64);
    math::scale(math::cross(pc, gradient), mesh.area[c])
}

/// Unit tangent at `p` pointing toward `q`.
#[inline]
fn tangent_to(p: Vec3, q: Vec3) -> Vec3 {
    let d = math::sub(q, p);
    math::normalize(math::sub(d, math::scale(p, math::dot(d, p))))
}

/// Hop distance (in cells, through continental crust) from each continental cell to the
/// nearest oceanic cell: 1 = coastal margin, capped at 16. Oceanic cells get 0.
pub fn coast_hops(mesh: &SphereMesh, crust: &[u8]) -> Vec<u8> {
    const MAX: u8 = 16;
    let n = mesh.len();
    let mut h = vec![0u8; n];
    let mut frontier = Vec::new();
    for c in 0..n {
        if is_cont(crust[c]) {
            h[c] = MAX;
            if mesh
                .neighbors(c)
                .iter()
                .any(|&nb| !is_cont(crust[nb as usize]))
            {
                h[c] = 1;
                frontier.push(c);
            }
        }
    }
    for k in 2..MAX {
        let mut next = Vec::new();
        for &c in &frontier {
            for &nb in mesh.neighbors(c) {
                let nb = nb as usize;
                if h[nb] == MAX {
                    h[nb] = k;
                    next.push(nb);
                }
            }
        }
        frontier = next;
    }
    h
}

/// Equilibrium thickness (km) of stable continental crust by distance from the coast:
/// stretched passive margins form shelves (≈ −200 m), and the land rises gently over
/// ≈ 1500 km inland (thicker, older lithosphere toward continental interiors), so large
/// continents are not one flat plain cut by the sea-level solve.
#[inline]
pub fn margin_target(hops: u8, craton: bool) -> f32 {
    // A graded ramp keeps elevation monotonic in distance from the coast, so wherever the
    // sea-level solve lands it cuts the continent along a margin-parallel contour.
    let t = match hops {
        0 | 1 => 22.0,
        2 => 28.0,
        3 => 31.5,
        4 => 33.4,
        5 => 34.4,
        6 => 34.9,
        7 => 35.2,
        8 => 35.5,
        9 => 35.7,
        10 => 35.9,
        11 => 36.1,
        12 => 36.3,
        13 => 36.5,
        14 => 36.7,
        15 => 36.8,
        _ => 36.9,
    };
    if craton && hops >= 6 { t - 0.3 } else { t }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn eroded_interior_crust_is_not_regrown() {
        let (ef, ek) = (
            (1.0 - math::exp(-1.0 / 18.0)) as f32,
            (1.0 - math::exp(-1.0 / LOWER_CRUST_FLOW_MYR)) as f32,
        );
        let tgt = margin_target(10, false);
        // An interior cell thinned 3 km by erosion stays thinned after 100 Myr.
        let mut th = tgt - 3.0;
        for _ in 0..100 {
            th = relax_stable(th, tgt, 10, ef, ek);
        }
        assert!(tgt - th >= 2.5, "regrown to {th} (target {tgt})");
        // Thickened interior crust still flows back toward the profile.
        let mut thick = tgt + 6.0;
        for _ in 0..250 {
            thick = relax_stable(thick, tgt, 10, ef, ek);
        }
        assert!(thick - tgt < 6.0 * 0.4, "thickened crust stuck at {thick}");
        // The stretched-margin strip keeps its profile.
        let coast = margin_target(1, false);
        let mut strip = coast - 3.0;
        for _ in 0..100 {
            strip = relax_stable(strip, coast, 1, ef, ek);
        }
        assert!((strip - coast).abs() < 0.1);
    }

    /// An all-oceanic world split along the equator: plate 0 stays put, plate 1 rotates at
    /// `speed_cm_yr` about a pole at `pole_lat_deg` on the meridian through x.
    fn two_plate_ocean(mesh: &SphereMesh, pole_lat_deg: f64, speed_cm_yr: f64) -> SimState {
        let config = crate::config::WorldConfig::default();
        let key = Key::from_seed(&config.seed);
        let mut st = super::super::init::initial_state(&config, mesh, key);
        for c in 0..mesh.len() {
            st.crust[c] = CrustType::Oceanic as u8;
            st.age[c] = 50.0;
            st.thick[c] = OCEAN_THICKNESS;
            st.plate[c] = u16::from(mesh.points[c][2] > 0.0);
        }
        let latitude = pole_lat_deg.to_radians();
        let omega = cm_per_yr_to_rad_per_myr(speed_cm_yr, config.planet.radius_km());
        for (index, plate) in st.plates.iter_mut().enumerate() {
            plate.alive = index < 2;
            plate.w = if index == 1 {
                math::scale([math::cos(latitude), 0.0, math::sin(latitude)], omega)
            } else {
                [0.0; 3]
            };
        }
        st.resample();
        st
    }

    fn draft_mesh() -> SphereMesh {
        let key = Key::from_seed("ridge-tests");
        SphereMesh::build(
            crate::mesh::cells_for_quality(crate::config::Quality::Draft),
            key,
            0.5,
            1,
        )
    }

    #[test]
    fn uplift_memory_is_set_in_myr() {
        let after = |dt: f64, myr: f64| {
            let keep = math::pow(UPLIFT_KEEP_PER_2MYR, dt / 2.0);
            (0..(myr / dt).round() as u32).fold(1.0, |rate, _| rate * keep)
        };
        assert!((after(1.0, 20.0) - after(5.0, 20.0)).abs() < 1e-9);
        // At the default 2 Myr step the weights are exactly the old 0.6 / 0.4.
        let keep = math::pow(UPLIFT_KEEP_PER_2MYR, 1.0);
        assert_eq!((keep as f32, (1.0 - keep) as f32), (0.6, 0.4));
    }

    #[test]
    fn new_ocean_floor_matches_the_opening_flux_at_any_obliquity() {
        let mesh = draft_mesh();
        for pole_lat_deg in [0.0, 30.0, 45.0, 60.0] {
            let mut st = two_plate_ocean(&mesh, pole_lat_deg, 5.0);
            let (dt, steps) = (2.0, 20);
            for _ in 0..steps {
                move_crust(&mesh, &mut st, dt);
            }
            let created: f64 = (0..mesh.len())
                .filter(|&c| st.age[c] == 0.0)
                .map(|c| mesh.area[c])
                .sum();
            let samples = 3600;
            let opening: f64 = (0..samples)
                .map(|index| {
                    let longitude = (index as f64 + 0.5) / samples as f64 * math::TAU;
                    let point = [math::cos(longitude), math::sin(longitude), 0.0];
                    math::cross(st.plates[1].w, point)[2].max(0.0)
                })
                .sum::<f64>()
                * math::TAU
                / samples as f64;
            let ratio = created / (opening * dt * steps as f64);
            assert!(
                (0.9..1.05).contains(&ratio),
                "pole at {pole_lat_deg}°: new floor / opening flux = {ratio:.3}"
            );
        }
    }

    #[test]
    fn trenches_roll_back_from_slow_plates_and_advance_under_fast_ones() {
        let slow = TrenchMotion::of(2.0, 0.0, 120.0);
        assert!(slow.velocity_cm < 0.0, "slow plate, old slab: {slow:?}");
        assert!(slow.shortening_cm < 0.0, "back-arc extends: {slow:?}");
        let andes = TrenchMotion::of(7.0, 3.0, 40.0);
        assert!(
            andes.velocity_cm < 0.0,
            "Andean trench retreats slowly: {andes:?}"
        );
        assert!(
            andes.shortening_cm > 1.0,
            "Andean upper plate shortens: {andes:?}"
        );
        let fast = TrenchMotion::of(10.0, 0.0, 120.0);
        assert!(
            fast.velocity_cm > 0.0,
            "fast old plate drives its trench: {fast:?}"
        );
        let young = TrenchMotion::of(2.0, 0.0, 5.0);
        assert!(
            young.neutral_cm > slow.neutral_cm,
            "young slabs roll back less"
        );
        let following = TrenchMotion::of(2.0, -slow.neutral_cm, 120.0);
        assert!(following.shortening_cm.abs() < 1e-9, "{following:?}");
    }

    fn params_at_gravity(g_rel: f64) -> SimParams {
        SimParams {
            g_rel,
            ..params_with_step(2.0)
        }
    }

    /// Arc magma and the crust that subduction grinds away are true volumes: the crust gains
    /// and loses their load. Shortening thickens crust in proportion to itself.
    #[test]
    fn magma_and_subduction_erosion_move_their_load() {
        use super::super::ledger::{ARC, FAR_FIELD, RETROARC, SUBDUCTION_EROSION, SUTURE};
        let config = crate::config::WorldConfig {
            seed: "gravity".into(),
            quality: crate::config::Quality::Draft,
            ..Default::default()
        };
        let mut h = crate::history::History::new(&config);
        h.run(0, 60.0, &crate::progress::Ctx::silent()).unwrap();
        let start = &h.branches[0].head;
        let fluxes = |g_rel: f64| {
            let mut st = start.clone();
            // Far from the floor that ends subduction erosion and the ceiling of growth.
            for c in 0..h.mesh.len() {
                if is_cont(st.crust[c]) {
                    st.thick[c] = 45.0;
                }
            }
            let before = st.ledger.flux;
            st.interact(
                &h.mesh,
                &params_at_gravity(g_rel),
                Key::from_seed("gravity"),
            );
            std::array::from_fn::<f64, { super::super::ledger::FLUXES }, _>(|i| {
                st.ledger.flux[i] - before[i]
            })
        };
        let default = config.planet.g_rel();
        let earth = fluxes(default);
        for g_rel in [0.3, 2.0] {
            let other = fluxes(g_rel);
            for flux in [ARC, SUBDUCTION_EROSION] {
                assert!(earth[flux] > 0.0);
                let ratio = other[flux] / earth[flux] / (g_rel / default);
                assert!(
                    (ratio - 1.0).abs() < 0.01,
                    "flux {flux}: {ratio} at {g_rel} g"
                );
            }
            for flux in [SUTURE, FAR_FIELD, RETROARC] {
                let change = (other[flux] - earth[flux]).abs();
                assert!(change <= 0.01 * earth[flux], "flux {flux} at {g_rel} g");
            }
        }
    }

    #[test]
    fn an_island_arc_grows_by_the_load_of_its_magma_and_with_mantle_heat() {
        let mesh = SphereMesh::build(2_000, Key::from_seed("arc"), 0.5, 1);
        let gained = |g_rel: f64, mantle_heat: f64| {
            let params = SimParams {
                mantle_heat,
                ..params_at_gravity(g_rel)
            };
            let mut st = ocean_ocean_subduction(&mesh, 6.0);
            let (side, _) = convergence(&mesh, &st, &params);
            let arc = band(&mesh, &st, side, 0, 1.5..3.5);
            let before = st.thick.clone();
            interact_for(&mesh, &mut st, &params, 16.0, |_| {});
            assert!(arc.iter().all(|&c| !is_cont(st.crust[c])));
            arc.iter()
                .map(|&c| f64::from(st.thick[c] - before[c]))
                .sum::<f64>()
        };
        let default = crate::config::WorldConfig::default().planet.g_rel();
        let earth = gained(default, 1.0);
        assert!(earth > 0.1, "no arc: {earth} km");
        for g_rel in [0.3, 2.0] {
            let ratio = gained(g_rel, 1.0) / earth / (g_rel / default);
            assert!((ratio - 1.0).abs() < 0.01, "{ratio} at {g_rel} g");
        }
        let ratio = gained(default, 2.0) / earth;
        assert!((ratio - 2.0).abs() < 0.02, "{ratio} at mantle heat 2");
    }

    /// A plume's intrusions under a continent and its root under the ocean, on plates that
    /// hold still.
    #[test]
    fn a_plume_adds_the_load_of_its_melt() {
        let mesh = SphereMesh::build(2_000, Key::from_seed("plume"), 0.5, 1);
        for crust in [CrustType::Continental, CrustType::Oceanic] {
            let gained = |g_rel: f64| {
                let mut st = two_plate_ocean(&mesh, 0.0, 0.0);
                st.crust.fill(crust as u8);
                let thick = if is_cont(crust as u8) {
                    45.0
                } else {
                    OCEAN_THICKNESS
                };
                st.thick.fill(thick);
                let step = |mut st: SimState| {
                    st.interact(&mesh, &params_at_gravity(g_rel), Key::from_seed("plume"));
                    st.thick
                };
                let without = step(st.clone());
                st.hotspots = vec![[0.0, 0.6, 0.8]];
                step(st)
                    .iter()
                    .zip(without)
                    .map(|(a, b)| a - b)
                    .fold(0.0, f32::max)
            };
            let default = crate::config::WorldConfig::default().planet.g_rel();
            let earth = gained(default);
            assert!(earth > 0.01, "{crust:?}: no plume, {earth} km");
            for g_rel in [0.3, 2.0] {
                let expected = earth * (g_rel / default) as f32;
                let got = gained(g_rel);
                assert!(
                    (got / expected - 1.0).abs() < 0.01,
                    "{crust:?}: {got} of {expected} km at {g_rel} g"
                );
            }
        }
    }

    /// The side of the equator (sign of y) where the two plates of `st` converge, and the
    /// convergent boundary cells.
    fn convergence(mesh: &SphereMesh, st: &SimState, params: &SimParams) -> (f64, Vec<usize>) {
        let info = classify_boundaries(mesh, st, params.radius_km);
        let convergent: Vec<usize> = (0..mesh.len())
            .filter(|&c| info.kind[c] == Boundary::Convergent as u8 && info.closing_cm[c] > 0.2)
            .collect();
        assert!(!convergent.is_empty(), "the plates do not converge");
        let side = convergent
            .iter()
            .map(|&c| mesh.points[c][1])
            .sum::<f64>()
            .signum();
        (side, convergent)
    }

    /// Cells of `plate` on the convergent `side`, `cells` cell spacings from the equator.
    fn band(
        mesh: &SphereMesh,
        st: &SimState,
        side: f64,
        plate: u16,
        cells: std::ops::Range<f64>,
    ) -> Vec<usize> {
        (0..mesh.len())
            .filter(|&c| {
                st.plate[c] == plate
                    && mesh.points[c][1] * side > 0.7
                    && cells.contains(&(math::asin(mesh.points[c][2]).abs() / mesh.spacing))
            })
            .collect()
    }

    /// Two oceanic plates converging along the equator; plate 1 is older and subducts under
    /// plate 0.
    fn ocean_ocean_subduction(mesh: &SphereMesh, speed_cm_yr: f64) -> SimState {
        let mut st = two_plate_ocean(mesh, 0.0, speed_cm_yr);
        for c in 0..mesh.len() {
            if st.plate[c] == 1 {
                st.age[c] = 80.0;
            }
        }
        st
    }

    fn params_with_step(dt: f64) -> SimParams {
        SimParams {
            dt,
            ..SimParams::from_config(&crate::config::WorldConfig::default())
        }
    }

    /// Runs `interact` alone (plates hold still) for `myr`, calling `inspect` after each step.
    fn interact_for(
        mesh: &SphereMesh,
        st: &mut SimState,
        params: &SimParams,
        myr: f64,
        mut inspect: impl FnMut(&SimState),
    ) {
        let steps = (myr / params.dt).round() as u32;
        for step in 0..steps {
            st.interact(
                mesh,
                params,
                Key::from_seed("interact").child(u64::from(step)),
            );
            st.time_myr += params.dt;
            inspect(st);
        }
    }

    #[test]
    fn island_arcs_behind_the_trench_become_and_stay_continental_at_any_step() {
        let mesh = draft_mesh();
        let cases = [(12.0, 100.0, 0.8), (8.0, 200.0, 0.5)];
        for ((speed_cm_yr, myr, min_share), dt) in cases
            .into_iter()
            .flat_map(|case| [0.5, 2.0, 5.0, 10.0].map(|dt| (case, dt)))
        {
            let params = params_with_step(dt);
            let mut st = ocean_ocean_subduction(&mesh, speed_cm_yr);
            let (side, _) = convergence(&mesh, &st, &params);
            let arc = band(&mesh, &st, side, 0, 1.5..3.5);
            let slab = band(&mesh, &st, side, 1, 1.5..3.5);
            let mut drowned = 0;
            let mut was_continental = vec![false; mesh.len()];
            interact_for(&mesh, &mut st, &params, myr, |st| {
                for &c in &arc {
                    let now = is_cont(st.crust[c]);
                    if was_continental[c] && !now {
                        drowned += 1;
                    }
                    was_continental[c] = now;
                }
            });
            let share = |cells: &[usize]| {
                cells.iter().filter(|&&c| is_cont(st.crust[c])).count() as f64 / cells.len() as f64
            };
            let case = format!("{speed_cm_yr} cm/yr for {myr} Myr, dt {dt} Myr");
            assert!(
                share(&arc) > min_share,
                "{case}: only {:.2} of the island-arc band became continental",
                share(&arc)
            );
            assert_eq!(drowned, 0, "{case}: {drowned} arc cells drowned again");
            assert_eq!(
                share(&slab),
                0.0,
                "{case}: the subducting plate grew an arc"
            );
        }
    }

    #[test]
    fn oceanic_plateaus_join_the_arc_only_in_the_forearc_at_any_step() {
        let mesh = draft_mesh();
        let plateau_km = 22.0;
        for dt in [0.5, 2.0, 5.0, 10.0] {
            let params = params_with_step(dt);
            let mut st = ocean_ocean_subduction(&mesh, 12.0);
            let (side, forearc) = convergence(&mesh, &st, &params);
            let behind = band(&mesh, &st, side, 0, 2.5..3.5);
            let downgoing = band(&mesh, &st, side, 1, 0.0..3.5);
            for &c in behind.iter().chain(&forearc).chain(&downgoing) {
                st.thick[c] = plateau_km;
            }
            let mut forearc_joined = 0;
            let mut retyped = 0;
            let mut first = true;
            interact_for(&mesh, &mut st, &params, 30.0, |st| {
                retyped += behind
                    .iter()
                    .chain(&downgoing)
                    .filter(|&&c| is_cont(st.crust[c]))
                    .count();
                if first {
                    forearc_joined = forearc
                        .iter()
                        .filter(|&&c| st.crust[c] == CrustType::VolcanicArc as u8)
                        .count();
                    first = false;
                }
            });
            assert!(
                forearc_joined * 10 > forearc.len() * 9,
                "dt {dt} Myr: {forearc_joined} of {} forearc plateau cells joined the arc",
                forearc.len()
            );
            assert_eq!(
                retyped, 0,
                "dt {dt} Myr: plateau cells behind the trench or on the downgoing plate re-typed"
            );
        }
    }

    /// A continent on plate 0 (craton where x > 0, ordinary crust elsewhere, `thick_km` thick)
    /// meets plate 1 along the equator. Plate 1 moves at `closing_cm_yr` toward plate 0 on the
    /// y < 0 side; plate 0 moves at `advance_cm_yr` toward it there.
    fn continental_margin(
        mesh: &SphereMesh,
        thick_km: f32,
        closing_cm_yr: f64,
        advance_cm_yr: f64,
        other: impl Fn(&mut SimState, usize),
    ) -> SimState {
        let mut st = two_plate_ocean(mesh, 0.0, closing_cm_yr);
        let radius_km = crate::config::WorldConfig::default().planet.radius_km();
        st.plates[0].w = [
            -cm_per_yr_to_rad_per_myr(advance_cm_yr, radius_km),
            0.0,
            0.0,
        ];
        for c in 0..mesh.len() {
            if st.plate[c] == 0 {
                st.crust[c] = if mesh.points[c][0] > 0.0 {
                    CrustType::Craton as u8
                } else {
                    CrustType::Continental as u8
                };
                st.thick[c] = thick_km;
            } else {
                other(&mut st, c);
            }
        }
        st
    }

    #[derive(Clone, Copy, Debug)]
    enum Shortening {
        FarField,
        FlatSlab,
        Retroarc,
    }

    /// A continent shortened by `kind` far behind its margin: a continental collision, young
    /// ocean floor subducting under an advancing continent (flat slab), or old floor under an
    /// advancing continent (retroarc).
    fn shortened_continent(mesh: &SphereMesh, kind: Shortening, thick_km: f32) -> SimState {
        match kind {
            Shortening::FarField => continental_margin(mesh, thick_km, 6.0, 0.0, |st, c| {
                st.crust[c] = CrustType::Continental as u8;
                st.thick[c] = 35.0;
            }),
            Shortening::FlatSlab => continental_margin(mesh, thick_km, 6.0, 3.0, |st, c| {
                st.age[c] = 3.0;
            }),
            Shortening::Retroarc => continental_margin(mesh, thick_km, 6.0, 3.0, |st, c| {
                st.age[c] = 60.0;
            }),
        }
    }

    /// Cells of the shortened continent 5.5–8.5 cells behind its margin, ordinary and craton.
    fn distal_cells(mesh: &SphereMesh, st: &SimState) -> (Vec<usize>, Vec<usize>) {
        let params = params_with_step(2.0);
        let (side, _) = convergence(mesh, st, &params);
        band(mesh, st, side, 0, 5.5..8.5)
            .into_iter()
            .partition(|&c| st.crust[c] != CrustType::Craton as u8)
    }

    #[test]
    fn cratons_take_a_small_share_of_distal_shortening() {
        let mesh = draft_mesh();
        let mut failures = Vec::new();
        let params = params_with_step(2.0);
        for kind in [
            Shortening::FarField,
            Shortening::FlatSlab,
            Shortening::Retroarc,
        ] {
            let mut st = shortened_continent(&mesh, kind, 35.0);
            let (ordinary, craton) = distal_cells(&mesh, &st);
            let before = st.thick.clone();
            st.interact(&mesh, &params, Key::from_seed("distal"));
            let gain = |cells: &[usize]| {
                cells.iter().map(|&c| st.thick[c] - before[c]).sum::<f32>() / cells.len() as f32
            };
            let (ordinary_gain, craton_gain) = (gain(&ordinary), gain(&craton));
            if ordinary_gain <= 0.05 || craton_gain >= 0.5 * ordinary_gain {
                failures.push(format!(
                    "{kind:?}: craton thickened {craton_gain:.3} km against {ordinary_gain:.3} km"
                ));
            }
        }
        assert!(failures.is_empty(), "{failures:?}");
    }

    #[test]
    fn distal_shortening_builds_belts_but_keeps_cratons() {
        let mesh = draft_mesh();
        let mut failures = Vec::new();
        let params = params_with_step(2.0);
        for kind in [
            Shortening::FarField,
            Shortening::FlatSlab,
            Shortening::Retroarc,
        ] {
            let mut st = shortened_continent(&mesh, kind, 41.0);
            let (ordinary, craton) = distal_cells(&mesh, &st);
            st.interact(&mesh, &params, Key::from_seed("distal"));
            let belts = ordinary
                .iter()
                .filter(|&&c| st.crust[c] == CrustType::Orogen as u8)
                .count();
            let reworked = craton
                .iter()
                .filter(|&&c| st.crust[c] != CrustType::Craton as u8)
                .count();
            if belts * 4 <= ordinary.len() || reworked > 0 {
                failures.push(format!(
                    "{kind:?}: {belts} of {} ordinary cells became belt crust, {reworked} of {} craton cells reworked",
                    ordinary.len(),
                    craton.len()
                ));
            }
        }
        assert!(failures.is_empty(), "{failures:?}");
    }

    /// Plate 0 (z < 0) carries `crust` `thick_km` thick and quiet for `quiet_myr`; plate 1 is
    /// ocean (or the same crust with `both`). The plates are at rest.
    fn quiet_continent(
        mesh: &SphereMesh,
        crust: CrustType,
        thick_km: f32,
        quiet_myr: f32,
        both: bool,
    ) -> SimState {
        let mut st = two_plate_ocean(mesh, 0.0, 0.0);
        for c in 0..mesh.len() {
            if st.plate[c] == 0 || both {
                st.crust[c] = crust as u8;
                st.thick[c] = thick_km;
                st.stable_myr[c] = quiet_myr;
            }
        }
        st
    }

    /// Cells 5 to 40 cell spacings from the plate boundary at the equator, on plate 0.
    fn interior(mesh: &SphereMesh, st: &SimState) -> Vec<usize> {
        (0..mesh.len())
            .filter(|&c| {
                let cells = -math::asin(mesh.points[c][2]) / mesh.spacing;
                st.plate[c] == 0 && (5.0..40.0).contains(&cells)
            })
            .collect()
    }

    fn craton_share(st: &SimState, cells: &[usize]) -> f64 {
        cells
            .iter()
            .filter(|&&c| st.crust[c] == CrustType::Craton as u8)
            .count() as f64
            / cells.len() as f64
    }

    /// Half the sphere (x > 0) is 35 km continental crust on both plates, the rest ocean;
    /// every parcel carries its own clock so a lost or swapped one shows. Plate 1 turns about
    /// the x axis, so the continent is torn on one side of the equator, collides on the other,
    /// and the ocean spreads.
    fn drifting_continent(mesh: &SphereMesh, speed_cm_yr: f64) -> SimState {
        let mut st = two_plate_ocean(mesh, 0.0, speed_cm_yr);
        for c in 0..mesh.len() {
            if mesh.points[c][0] > 0.0 {
                st.crust[c] = CrustType::Continental as u8;
                st.thick[c] = 35.0;
            }
            st.stable_myr[c] = 100.0 + (c % 1000) as f32;
        }
        st.resample();
        st
    }

    #[test]
    fn small_continental_pieces_drown_every_ten_myr_at_any_step() {
        let mesh = draft_mesh();
        let middle = mesh.nearest([0.0, 0.0, 1.0], None);
        let piece: Vec<usize> = std::iter::once(middle)
            .chain(mesh.neighbors(middle as usize).iter().copied())
            .map(|c| c as usize)
            .collect();
        for dt in [0.5, 1.0, 2.0, 3.0, 5.0, 10.0] {
            let mut st = two_plate_ocean(&mesh, 1.0, 0.0);
            st.plate.fill(0);
            let area: f64 = piece.iter().map(|&c| mesh.area[c]).sum();
            st.cont_target = area / mesh.area.iter().sum::<f64>();
            let params = params_with_step(dt);
            let mut drowned_at = Vec::new();
            for step in 1..=(24.0 / dt) as u64 {
                for &c in &piece {
                    st.crust[c] = CrustType::Continental as u8;
                }
                st.time_myr = step as f64 * dt;
                st.regularize(&mesh, &params, Key::from_seed("shard").child(step));
                if piece.iter().all(|&c| !is_cont(st.crust[c])) {
                    drowned_at.push(st.time_myr);
                }
            }
            let first_step_from = |myr: f64| (myr / dt).ceil() * dt;
            assert_eq!(
                drowned_at,
                [first_step_from(10.0), first_step_from(20.0)],
                "at {dt} Myr steps"
            );
        }
    }

    #[test]
    fn slow_crust_moves_as_far_as_its_plate_at_any_step() {
        let mesh = draft_mesh();
        for dt in [0.5, 1.0, 2.0, 5.0, 10.0] {
            let mut st = two_plate_ocean(&mesh, 0.0, 0.0);
            let params = params_with_step(dt);
            st.plate.fill(0);
            for c in 0..mesh.len() {
                if mesh.points[c][0] > 0.8 {
                    st.crust[c] = CrustType::Craton as u8;
                }
            }
            let speed = cm_per_yr_to_rad_per_myr(1.5, params.radius_km);
            st.plates.truncate(1);
            st.resample();
            for _ in 0..(200.0 / dt) as u32 {
                st.plates[0].w = [0.0, 0.0, speed];
                st.advect(&mesh, dt);
                st.resample_when_due(&mesh, dt, false);
            }
            let center = (0..mesh.len())
                .filter(|&c| st.crust[c] == CrustType::Craton as u8)
                .fold([0.0; 3], |sum, c| {
                    math::add(sum, math::scale(mesh.points[c], mesh.area[c]))
                });
            let moved = math::atan2(center[1], center[0]) / (200.0 * speed);
            assert!((moved - 1.0).abs() < 0.1, "{moved} at {dt} Myr steps");
        }
    }

    /// Cells the continent would cover if it had moved without any rounding.
    fn moved_rigidly(mesh: &SphereMesh, continent: &[bool], rotation: &Mat3) -> Vec<bool> {
        let origin = |c: usize| mesh.nearest(mat_t_vec(rotation, mesh.points[c]), None);
        (0..mesh.len())
            .map(|c| continent[origin(c) as usize])
            .collect()
    }

    /// A world of one plate with a ragged continent, turning at `speed_cm_yr`.
    fn turning_world(mesh: &SphereMesh, speed_cm_yr: f64) -> SimState {
        let mut st = two_plate_ocean(mesh, 0.0, 0.0);
        st.plate.fill(0);
        st.plates.truncate(1);
        for (crust, p) in st.crust.iter_mut().zip(&mesh.points) {
            let bearing = math::atan2(p[1], p[2]);
            if p[0] > 0.85 + 0.04 * math::sin(9.0 * bearing) {
                *crust = CrustType::Craton as u8;
            }
        }
        let speed = cm_per_yr_to_rad_per_myr(speed_cm_yr, params_with_step(2.0).radius_km);
        st.plates[0].w = math::scale(math::normalize([0.3, 0.2, 1.0]), speed);
        st.resample();
        st
    }

    /// Moves the crust of a turning world until it was resampled `resamples` times. Returns the
    /// time taken (Myr) and the largest share of parcels that no cell showed at a resample.
    fn turn(mesh: &SphereMesh, st: &mut SimState, dt: f64, resamples: u32) -> (f64, f64) {
        let (mut myr, mut most_lost, mut done) = (0.0, 0.0f64, 0);
        while done < resamples {
            st.advect(mesh, dt);
            st.show_hidden_parcels(mesh, dt);
            let shown: BTreeSet<u32> = st.src.iter().copied().collect();
            st.resample_when_due(mesh, dt, false);
            myr += dt;
            if st.since_resample_myr == 0.0 {
                most_lost = most_lost.max(1.0 - shown.len() as f64 / mesh.len() as f64);
                done += 1;
            }
        }
        (myr, most_lost)
    }

    #[test]
    fn a_drifting_continent_keeps_its_shape_through_repeated_resampling() {
        let mesh = draft_mesh();
        let area = |cells: &dyn Fn(usize) -> bool| -> f64 {
            (0..mesh.len())
                .filter(|&c| cells(c))
                .map(|c| mesh.area[c])
                .sum()
        };
        for (speed_cm_yr, dt) in [(2.0, 2.0), (5.0, 2.0), (9.0, 2.0), (5.0, 5.0), (5.0, 10.0)] {
            let mut st = turning_world(&mesh, speed_cm_yr);
            let start: Vec<bool> = st.crust.iter().map(|&crust| is_cont(crust)).collect();
            let (myr, _) = turn(&mesh, &mut st, dt, 8);
            let speed = st.plates[0].omega();
            let axis = math::scale(st.plates[0].w, 1.0 / speed);
            let expected = moved_rigidly(&mesh, &start, &rot_matrix(axis, speed * myr));
            let now = |c: usize| is_cont(st.crust[c]);
            let overlap = area(&|c| now(c) && expected[c]) / area(&|c| now(c) || expected[c]);
            let growth = area(&now) / area(&|c| start[c]) - 1.0;
            eprintln!(
                "{speed_cm_yr} cm/yr, {dt} Myr steps: overlap {overlap:.3}, area {growth:+.4}"
            );
            assert!(
                overlap >= 0.95,
                "at {speed_cm_yr} cm/yr and {dt} Myr steps {overlap:.3} of the shape is left"
            );
            assert!(growth.abs() < 0.01, "its area changes by {growth:.4}");
        }
    }

    #[test]
    fn resampling_neither_loses_nor_doubles_the_parcels_of_a_plate() {
        let mesh = draft_mesh();
        let mut st = turning_world(&mesh, 5.0);
        let (_, most_lost) = turn(&mesh, &mut st, 2.0, 8);
        assert!(
            most_lost < 0.01,
            "a resample loses {most_lost:.4} of the parcels"
        );
        let places: BTreeSet<[u32; 3]> = st
            .reference
            .position
            .iter()
            .map(|p| p.map(f32::to_bits))
            .collect();
        assert_eq!(places.len(), mesh.len(), "two parcels lie at one place");
    }

    #[test]
    fn a_step_shows_nearly_every_parcel_of_a_plate() {
        let mesh = draft_mesh();
        let params = params_with_step(2.0);
        let mut st = turning_world(&mesh, 5.0);
        let mut most_hidden = 0.0f64;
        for _ in 0..8 {
            st.step_observed(&mesh, &params, Key::from_seed("hidden"), |stage, state| {
                if stage == StepStage::Advect {
                    let shown: BTreeSet<u32> = state.src.iter().copied().collect();
                    let hidden = 1.0 - shown.len() as f64 / mesh.len() as f64;
                    most_hidden = most_hidden.max(hidden);
                }
            });
        }
        assert!(
            most_hidden < 0.01,
            "no cell shows {most_hidden:.4} of the parcels"
        );
    }

    #[test]
    fn a_parcel_too_far_from_its_cell_starts_again_at_the_center() {
        let mesh = draft_mesh();
        let mut st = turning_world(&mesh, 0.0);
        let cell = mesh.nearest([1.0, 0.0, 0.0], None) as usize;
        let spacings = |parcel: usize| mesh.dist(cell, parcel) / mesh.spacing;
        let distances = [(0.5, PARCEL_REACH, true), (PARCEL_REACH, 2.5, false)];
        for (nearer, farther, keeps_position) in distances {
            let parcel = (0..mesh.len())
                .find(|&parcel| spacings(parcel) > nearer && spacings(parcel) < farther)
                .unwrap();
            st.src.fill(u32::MAX);
            st.src[cell] = parcel as u32;
            let lies_at = st.parcel_positions(&mesh)[cell];
            let expected = mesh.points[if keeps_position { parcel } else { cell }];
            assert_eq!(lies_at, expected, "{} spacings away", spacings(parcel));
        }
    }

    /// Advances only the crust by one step of `dt` Myr, as a full step does.
    fn move_crust(mesh: &SphereMesh, st: &mut SimState, dt: f64) {
        st.advect(mesh, dt);
        st.show_hidden_parcels(mesh, dt);
        st.resample_when_due(mesh, dt, false);
    }

    #[test]
    fn a_continent_beside_a_plate_boundary_keeps_its_area_at_any_speed() {
        let mesh = draft_mesh();
        for speed_cm_yr in [0.4, 0.7, 1.0, 5.0] {
            for trailing in [false, true] {
                let mut st = two_plate_ocean(&mesh, 0.0, speed_cm_yr);
                for (c, &point) in mesh.points.iter().enumerate() {
                    let leaves = math::cross(st.plates[1].w, point)[2] > 0.0;
                    let beside = point[1].abs() > 0.8 && point[2] < 0.45;
                    if st.plate[c] == 1 && leaves == trailing && beside {
                        st.crust[c] = CrustType::Craton as u8;
                        st.thick[c] = CONT_THICKNESS;
                    }
                }
                st.start_trench(1, 0);
                st.resample();
                let area = |st: &SimState| -> f64 {
                    (0..mesh.len())
                        .filter(|&c| is_cont(st.crust[c]))
                        .map(|c| mesh.area[c])
                        .sum()
                };
                let start = area(&st);
                for _ in 0..200 {
                    move_crust(&mesh, &mut st, 2.0);
                }
                let left = area(&st) / start;
                eprintln!("{speed_cm_yr} cm/yr, trailing {trailing}: {left:.3} of the area");
                assert!(
                    (0.95..1.05).contains(&left),
                    "{speed_cm_yr} cm/yr, trailing {trailing}: {left:.3} of the area after 400 Myr"
                );
            }
        }
    }

    #[test]
    fn slow_ridges_open_as_fast_as_their_plates_part() {
        let mesh = draft_mesh();
        for speed_cm_yr in [0.4, 1.0] {
            let mut st = two_plate_ocean(&mesh, 0.0, speed_cm_yr);
            let (dt, steps) = (2.0, 100);
            for _ in 0..steps {
                move_crust(&mesh, &mut st, dt);
            }
            let new_floor: f64 = (0..mesh.len())
                .filter(|&c| st.age[c] == 0.0)
                .map(|c| mesh.area[c])
                .sum();
            // On a unit sphere a pole on the equator opens half of it at a mean of ω·2/π.
            let opened = 2.0 * st.plates[1].omega() * dt * f64::from(steps);
            let ratio = new_floor / opened;
            assert!(
                (0.9..1.1).contains(&ratio),
                "{speed_cm_yr} cm/yr: {ratio:.3} of the floor that opened"
            );
        }
    }

    #[test]
    fn floor_in_an_open_gap_keeps_its_age_while_the_plates_part() {
        let mesh = draft_mesh();
        let mut st = two_plate_ocean(&mesh, 0.0, 0.4);
        for _ in 0..44 {
            move_crust(&mesh, &mut st, 2.0);
        }
        let gaps: Vec<usize> = (0..mesh.len()).filter(|&c| st.src[c] == u32::MAX).collect();
        assert!(gaps.len() > 20, "{} gaps", gaps.len());
        for &c in &gaps {
            st.age[c] = 3.0;
        }
        st.advect(&mesh, 0.1);
        st.show_hidden_parcels(&mesh, 0.1);
        for &c in &gaps {
            assert!(
                st.src[c] != u32::MAX || st.age[c] > 0.0,
                "gap {c} opened anew"
            );
        }
    }

    #[test]
    fn a_continental_tip_stays_on_its_plate_unless_the_other_has_a_continent_there() {
        let mesh = draft_mesh();
        let tip = mesh.nearest([1.0, 0.0, 0.0], None) as usize;
        for (beside, joins) in [(CrustType::Oceanic, 1), (CrustType::Continental, 0)] {
            let mut st = two_plate_ocean(&mesh, 0.0, 1.0);
            st.plate.fill(0);
            st.plate[tip] = 1;
            st.crust[tip] = CrustType::Continental as u8;
            for &neighbor in mesh.neighbors(tip) {
                st.crust[neighbor as usize] = beside as u8;
            }
            st.smooth_plate_boundaries(&mesh);
            assert_eq!(st.plate[tip], joins, "beside {beside:?}");
        }
    }

    #[test]
    fn a_notch_is_filled_only_where_its_own_crust_lies() {
        let mesh = draft_mesh();
        let params = params_with_step(2.0);
        let notch = mesh.nearest([1.0, 0.0, 0.0], None) as usize;
        for (source, filled) in [(notch as u32, true), (mesh.neighbors(notch)[0], false)] {
            let mut st = two_plate_ocean(&mesh, 0.0, 1.0);
            st.plate.fill(0);
            st.crust.fill(CrustType::Continental as u8);
            st.crust[notch] = CrustType::Oceanic as u8;
            st.src[notch] = source;
            st.regularize(&mesh, &params, Key::from_seed("notch"));
            assert_eq!(is_cont(st.crust[notch]), filled);
        }
    }

    #[test]
    fn passing_parcels_on_keeps_them_whole_near_and_on_their_plate() {
        let mesh = draft_mesh();
        let mut st = drifting_continent(&mesh, 5.0);
        for (c, volcanic) in st.volc.iter_mut().enumerate() {
            volcanic.pile = c as f32;
        }
        st.resample();
        let mut passed_on = 0;
        for _ in 0..20 {
            st.advect(&mesh, 2.0);
            let (before, plate_before) = (st.src.clone(), st.plate.clone());
            let shown_before: BTreeSet<u32> = before.iter().copied().collect();
            st.show_hidden_parcels(&mesh, 2.0);
            for c in 0..mesh.len() {
                let source = st.src[c];
                assert!(before[c] != u32::MAX || source == u32::MAX, "cell {c}");
                if source == u32::MAX {
                    continue;
                }
                let parcel = source as usize;
                let from = &st.reference;
                assert_eq!(st.plate[c], from.plate[parcel], "plate of cell {c}");
                assert_eq!(st.volc[c], from.volc[parcel], "volcanoes of cell {c}");
                if source != before[c] {
                    passed_on += 1;
                    let at = st.moved_parcel(&mesh, parcel);
                    let spacings = math::angle(at, mesh.points[c]) / mesh.spacing;
                    assert!(spacings <= PARCEL_REACH + 1e-6, "{spacings} spacings away");
                    if !shown_before.contains(&source) {
                        let lies_in = mesh.nearest(at, None) as usize;
                        assert_eq!(plate_before[lies_in], st.plate[c], "sunk crust came up");
                    }
                }
            }
            st.resample_when_due(&mesh, 2.0, false);
        }
        assert!(passed_on > 1000, "only {passed_on}");
    }

    #[test]
    fn the_nearest_of_two_copies_keeps_the_position_of_a_parcel() {
        let mesh = draft_mesh();
        let mut st = turning_world(&mesh, 1.0);
        st.advect(&mesh, 2.0);
        let parcel = mesh.nearest([1.0, 0.0, 0.0], None) as usize;
        let lies_at = st.moved_parcel(&mesh, parcel);
        assert_ne!(lies_at, mesh.points[parcel]);
        let neighbors = mesh.neighbors(parcel).iter().map(|&c| c as usize);
        for other in neighbors {
            st.src = (0..mesh.len() as u32).collect();
            st.src[other] = parcel as u32;
            let positions = st.parcel_positions(&mesh);
            assert_eq!(positions[parcel], lies_at);
            assert_eq!(positions[other], mesh.points[other]);
        }
    }

    #[test]
    fn thinned_ocean_crust_lies_deeper() {
        let height =
            |thick: f32, g_rel: f32| isostasy(CrustType::Oceanic as u8, thick, 80.0, g_rel);
        for g_rel in [0.5, 1.0, 2.0] {
            let drop = height(OCEAN_THICKNESS, g_rel) - height(1.0, g_rel);
            let expected = (OCEAN_THICKNESS - 1.0) * 150.0 / g_rel;
            assert!((drop - expected).abs() < 0.1, "{drop} m at {g_rel} g");
        }
    }

    #[test]
    fn only_rifted_or_drowned_crust_breaks_up_into_ocean_floor() {
        let mesh = draft_mesh();
        let params = params_with_step(2.0);
        let cases = [
            (CrustType::Continental, 2000.0, false),
            (CrustType::Craton, 2000.0, false),
            (CrustType::Orogen, 2000.0, false),
            (CrustType::Continental, -500.0, true),
            (CrustType::Rift, 2000.0, true),
            (CrustType::Rift, -500.0, true),
        ];
        for (crust, height, breaks_up) in cases {
            let mut st = drifting_continent(&mesh, 0.0);
            st.plate.fill(0);
            let inland: Vec<usize> = (0..mesh.len())
                .filter(|&c| mesh.points[c][0] > 0.5)
                .collect();
            for &c in &inland {
                st.crust[c] = crust as u8;
                st.thick[c] = 10.0;
                st.surf[c] = st.sea_level + height;
            }
            st.resample();
            interact_for(&mesh, &mut st, &params, 2.0, |_| {});
            let gone = inland.iter().filter(|&&c| !is_cont(st.crust[c])).count();
            let expected = if breaks_up { inland.len() } else { 0 };
            assert_eq!(gone, expected, "{crust:?} at {height} m");
        }
    }

    #[test]
    fn the_quiet_clock_travels_with_the_crust_and_restarts_in_new_crust() {
        let mesh = draft_mesh();
        let mut st = drifting_continent(&mesh, 5.0);
        let (mut carried, mut moved, mut rifts, mut new_ocean) = (0, 0, 0, 0);
        for step in 0..60 {
            st.advect(&mesh, 2.0);
            st.show_hidden_parcels(&mesh, 2.0);
            for c in 0..mesh.len() {
                let clock = st.stable_myr[c];
                let source = st.src[c];
                if source != u32::MAX {
                    let source = source as usize;
                    assert_eq!(
                        clock, st.reference.stable_myr[source],
                        "cell {c} lost the clock of parcel {source} at step {step}"
                    );
                    carried += 1;
                    if source != c && clock > 0.0 {
                        moved += 1;
                    }
                } else if st.crust[c] == CrustType::Rift as u8 {
                    assert_eq!(clock, 0.0, "torn rift cell {c} kept a clock at step {step}");
                    rifts += 1;
                } else if st.crust[c] == CrustType::Oceanic as u8 {
                    assert_eq!(clock, 0.0, "new ocean cell {c} kept a clock at step {step}");
                    new_ocean += 1;
                }
            }
            st.write_back();
            st.resample_when_due(&mesh, 2.0, false);
        }
        assert!(
            carried > 0 && moved > 1000 && rifts > 0 && new_ocean > 0,
            "carried {carried}, moved {moved}, torn rift {rifts}, new ocean {new_ocean}"
        );
    }

    #[test]
    fn quiet_thick_crust_becomes_craton_on_time_at_any_step() {
        let mesh = draft_mesh();
        let quiet = CRATON_STABLE_MYR - 10.0;
        for dt in [0.5, 2.0, 5.0, 10.0] {
            let params = params_with_step(dt);
            let mut st = quiet_continent(&mesh, CrustType::Continental, 36.0, quiet, false);
            let cells = interior(&mesh, &st);
            let mut early = 0.0f64;
            let mut elapsed = 0.0;
            interact_for(&mesh, &mut st, &params, 20.0, |st| {
                elapsed += dt;
                if elapsed < 10.0 - 1e-6 {
                    early = early.max(craton_share(st, &cells));
                }
            });
            assert_eq!(
                early, 0.0,
                "dt {dt} Myr: craton formed before its quiet time"
            );
            let share = craton_share(&st, &cells);
            assert!(
                share > 0.9,
                "dt {dt} Myr: only {share:.2} of quiet crust became craton"
            );
        }
    }

    #[test]
    fn disturbed_or_thin_crust_does_not_become_craton() {
        let mesh = draft_mesh();
        let params = params_with_step(2.0);
        let quiet = CRATON_STABLE_MYR - 10.0;
        let mut failures = Vec::new();
        for crust in [CrustType::Orogen, CrustType::VolcanicArc, CrustType::Rift] {
            let mut st = quiet_continent(&mesh, crust, 36.0, quiet, false);
            let cells = interior(&mesh, &st);
            interact_for(&mesh, &mut st, &params, 20.0, |_| {});
            let kept = cells.iter().filter(|&&c| st.stable_myr[c] >= quiet).count();
            if craton_share(&st, &cells) > 0.0 || kept > 0 {
                failures.push(format!("{crust:?}: {kept} cells kept their quiet clock"));
            }
        }
        let mut thin = quiet_continent(&mesh, CrustType::Continental, 25.0, quiet, false);
        let cells = interior(&mesh, &thin);
        interact_for(&mesh, &mut thin, &params, 20.0, |_| {});
        if craton_share(&thin, &cells) > 0.0 {
            failures.push(format!(
                "25 km crust: {:.2} became craton",
                craton_share(&thin, &cells)
            ));
        }
        let mut split = quiet_continent(&mesh, CrustType::Continental, 36.0, quiet, true);
        let seam: Vec<usize> = (0..mesh.len())
            .filter(|&c| {
                mesh.neighbors(c)
                    .iter()
                    .any(|&nb| split.plate[nb as usize] != split.plate[c])
            })
            .collect();
        interact_for(&mesh, &mut split, &params, 20.0, |_| {});
        if craton_share(&split, &seam) > 0.0 {
            failures.push(format!(
                "plate boundary: {:.2} became craton",
                craton_share(&split, &seam)
            ));
        }
        let mut margin = shortened_continent(&mesh, Shortening::Retroarc, 36.0);
        for c in 0..mesh.len() {
            if margin.crust[c] == CrustType::Craton as u8 {
                margin.crust[c] = CrustType::Continental as u8;
            }
            margin.stable_myr[c] = quiet;
        }
        let (side, _) = convergence(&mesh, &margin, &params);
        let active = band(&mesh, &margin, side, 0, 0.5..3.5);
        interact_for(&mesh, &mut margin, &params, 20.0, |_| {});
        if craton_share(&margin, &active) > 0.0 {
            failures.push(format!(
                "active margin: {:.2} became craton",
                craton_share(&margin, &active)
            ));
        }
        assert!(failures.is_empty(), "{failures:?}");
    }

    #[test]
    fn eruptions_and_margins_are_tectonothermal_events() {
        let quiet = |crust, margin, boundary, erupted| {
            !tectonothermal_event(crust, margin, boundary, erupted)
        };
        assert!(quiet(CrustType::Continental, false, false, false));
        assert!(quiet(CrustType::Craton, false, false, false));
        assert!(
            !quiet(CrustType::Continental, false, false, true),
            "eruption"
        );
        assert!(
            !quiet(CrustType::Continental, true, false, false),
            "active margin"
        );
        assert!(
            !quiet(CrustType::Continental, false, true, false),
            "plate boundary"
        );
        assert!(!quiet(CrustType::Orogen, false, false, false), "belt crust");
    }

    #[test]
    fn back_arcs_stretch_behind_the_arc_only() {
        let mesh = draft_mesh();
        let mut st = two_plate_ocean(&mesh, 0.0, 0.0);
        for c in 0..mesh.len() {
            if st.plate[c] == 0 {
                st.crust[c] = if mesh.points[c][0] > 0.5 {
                    CrustType::Craton as u8
                } else {
                    CrustType::Continental as u8
                };
                st.thick[c] = 35.0;
            }
        }
        let trench: Vec<usize> = (0..mesh.len())
            .filter(|&c| {
                st.plate[c] == 0
                    && mesh
                        .neighbors(c)
                        .iter()
                        .any(|&nb| st.plate[nb as usize] == 1)
            })
            .collect();
        let mut extension = vec![(0f32, [0.0; 3]); mesh.len()];
        for &c in &trench {
            extension[c] = (3.0, [0.0, 0.0, -1.0]);
        }
        let before = st.clone();
        st.extend_back_arcs(&mesh, 6371.0, 2.0, &extension, Key::from_seed("back-arc"));
        let depth = |c: usize| -math::asin(mesh.points[c][2]) / mesh.spacing;
        let mut stretched = 0;
        for c in 0..mesh.len() {
            if st.thick[c] == before.thick[c] {
                continue;
            }
            stretched += 1;
            assert!(st.thick[c] < before.thick[c]);
            assert_eq!(st.crust[c], CrustType::Rift as u8);
            assert!(st.backarc[c] > 0.0);
            assert!(
                (2.5..9.0).contains(&depth(c)),
                "cell {c} stretched {:.1} cells behind the trench",
                depth(c)
            );
            assert!(mesh.points[c][0] <= 0.5, "cratons do not stretch");
        }
        assert!(stretched > trench.len(), "{stretched} cells stretched");
    }

    /// Records the slabs of `myr` at the trenches of `st`, whose plates keep their speeds.
    fn record_slabs_for(mesh: &SphereMesh, st: &mut SimState, dt: f64, myr: f64) {
        let params = params_with_step(dt);
        let speeds: Vec<Vec3> = st.plates.iter().map(|plate| plate.w).collect();
        st.boundary = classify_boundaries(mesh, st, params.radius_km).kind;
        for step in 0..(myr / dt).round() as u64 {
            st.update_kinematics(mesh, &params, Key::from_seed("slabs").child(step));
            for (plate, &w) in st.plates.iter_mut().zip(&speeds) {
                plate.w = w;
            }
        }
    }

    #[test]
    fn sinking_floor_is_recorded_where_it_sinks_in_proportion_to_its_flux() {
        let mesh = draft_mesh();
        let record = |speed_cm_yr: f64, age_myr: f32| {
            let mut st = two_plate_ocean(&mesh, 0.0, speed_cm_yr);
            for c in 0..mesh.len() {
                st.age[c] = age_myr * if st.plate[c] == 1 { 1.0 } else { 0.5 };
            }
            let (side, _) = convergence(&mesh, &st, &params_with_step(2.0));
            record_slabs_for(&mesh, &mut st, 2.0, 2.0);
            (st.slab_dipole, side)
        };
        let (slow, side) = record(3.0, 80.0);
        let [x, y, z] = math::normalize(slow);
        assert!(y * side > 0.99, "slabs lie at the trench: {x} {y} {z}");
        assert!(x.abs() < 0.05 && z.abs() < 0.05, "{x} {y} {z}");

        let (fast, _) = record(6.0, 80.0);
        assert!((math::len(fast) / math::len(slow) - 2.0).abs() < 0.05);
        let (young, _) = record(3.0, 20.0);
        assert!((math::len(young) / math::len(slow) - 0.5).abs() < 0.05);
    }

    #[test]
    fn the_slab_record_gains_the_area_of_floor_that_sinks() {
        let mesh = draft_mesh();
        let recorded = |st: &mut SimState, dt: f64| {
            record_slabs_for(&mesh, st, dt, dt);
            math::len(st.slab_dipole)
        };
        // The half ring that closes about a pole on the ring sinks ∫ ω sin θ · sin θ dθ = π ω / 2
        // toward its middle, of which the cells on the sinking side of a straight boundary
        // count some 0.7.
        let speed = cm_per_yr_to_rad_per_myr(5.0, params_with_step(2.0).radius_km);
        for dt in [1.0, 2.0] {
            let gained = recorded(&mut ocean_ocean_subduction(&mesh, 5.0), dt);
            let swept = math::FRAC_PI_2 * speed * dt;
            assert!(
                (0.6..0.8).contains(&(gained / swept)),
                "{gained} against {swept}"
            );
        }

        let mut collision = two_plate_ocean(&mesh, 0.0, 5.0);
        collision.crust.fill(CrustType::Continental as u8);
        assert!(recorded(&mut collision, 2.0).abs() < 1e-9);
        assert!(collision.boundary.contains(&(Boundary::Convergent as u8)));
    }

    #[test]
    fn convergence_at_a_triple_junction_averages_the_plates_across_it() {
        let mesh = draft_mesh();
        let mut st = two_plate_ocean(&mesh, 0.0, 0.0);
        let cell = mesh.nearest([1.0, 0.0, 0.0], None) as usize;
        let neighbors = mesh.neighbors(cell);
        let moving = neighbors.len() / 3;
        st.plate.fill(0);
        for (index, &nb) in neighbors.iter().enumerate() {
            st.plate[nb as usize] = if index < moving { 1 } else { 2 };
        }
        let speed = 0.01;
        for plate in &mut st.plates {
            plate.w = [0.0; 3];
        }
        st.plates[1].w = [0.0, speed, 0.0];
        let approach = st.plates[1].velocity(mesh.points[cell]);
        let share = moving as f64 / neighbors.len() as f64;
        let toward_it = math::scale(math::normalize(approach), -1.0);
        let closing = st.convergence_across(&mesh, cell, toward_it);
        assert!((closing - share * math::len(approach)).abs() < 1e-12);
        let away = math::scale(toward_it, -1.0);
        assert_eq!(st.convergence_across(&mesh, cell, away), 0.0);
    }

    #[test]
    fn the_slab_record_does_not_depend_on_the_step_or_a_change_of_step() {
        let mesh = draft_mesh();
        let record = |steps: &[(f64, f64)]| {
            let mut st = ocean_ocean_subduction(&mesh, 5.0);
            for &(dt, myr) in steps {
                record_slabs_for(&mesh, &mut st, dt, myr);
            }
            math::len(st.slab_dipole)
        };
        let expected = record(&[(1.0, 200.0)]);
        assert!(expected > 0.0);
        for steps in [
            &[(2.0, 200.0)][..],
            &[(5.0, 200.0)],
            &[(5.0, 100.0), (1.0, 100.0)],
        ] {
            let recorded = record(steps);
            assert!(
                (recorded / expected - 1.0).abs() < 0.02,
                "{steps:?}: {recorded}, expected {expected}"
            );
        }
    }

    #[test]
    fn slabs_fade_faster_in_a_hotter_mantle() {
        let mesh = draft_mesh();
        for heat in [0.5, 1.0, 3.0] {
            let mut st = ocean_ocean_subduction(&mesh, 5.0);
            st.boundary.fill(Boundary::None as u8);
            st.slab_dipole = [0.0, 0.0, 1.0];
            let params = SimParams {
                mantle_heat: heat,
                ..params_with_step(2.0)
            };
            for step in 0..150 {
                st.update_kinematics(&mesh, &params, Key::from_seed("fade").child(step));
            }
            let left = st.slab_dipole[2];
            assert!(
                (left / math::exp(-heat) - 1.0).abs() < 1e-6,
                "{left} at heat {heat}"
            );
        }
    }

    #[test]
    fn the_overturn_grows_toward_the_side_where_more_slabs_sank() {
        let mesh = draft_mesh();
        let after = |dt: f64, heat: f64, change: &dyn Fn(&mut SimState)| {
            let mut st = two_plate_ocean(&mesh, 0.0, 0.0);
            st.boundary.fill(Boundary::None as u8);
            change(&mut st);
            let params = SimParams {
                mantle_heat: heat,
                ..params_with_step(dt)
            };
            for step in 0..(100.0 / dt) as u64 {
                st.slab_dipole = [0.0, 0.0, 0.01];
                st.update_kinematics(&mesh, &params, Key::from_seed("overturn").child(step));
            }
            st.overturn
        };
        for dt in [1.0, 2.0, 5.0, 10.0] {
            let [x, y, z] = after(dt, 1.0, &|_| {});
            assert!(x.abs() + y.abs() < 1e-9);
            assert!((z - (1.0 - math::exp(-1.0))).abs() < 1e-3, "{z} at {dt}");
        }
        let hot = after(2.0, 2.0, &|_| {})[2];
        assert!((hot - (1.0 - math::exp(-2.0))).abs() < 1e-3, "{hot}");

        let under_supercontinent = after(2.0, 1.0, &|st| {
            st.supercontinent_since_myr = Some(0.0);
            st.overturn = [0.0, 1.0, 0.0];
        });
        assert!((under_supercontinent[1] - math::exp(-1.0)).abs() < 1e-3);
        assert_eq!(under_supercontinent[2], 0.0);

        let beside_upwelling = after(2.0, 1.0, &|st| {
            st.upwelling_center = math::normalize([1.0, 0.0, 1.0]);
            st.upwelling = 1.0;
        });
        assert!(beside_upwelling[0] < -0.3 && beside_upwelling[2] < 0.0);

        // Slabs and upwelling that nearly cancel turn the mantle over at part of its speed.
        for (upwelling, speed) in [(0.1, 1.0), (0.45, 0.5), (0.55, -0.5), (0.9, -1.0)] {
            let grown = after(2.0, 1.0, &|st| {
                st.upwelling_center = [0.0, 0.0, 1.0];
                st.upwelling = upwelling;
            })[2];
            let expected = speed * (1.0 - math::exp(-1.0));
            assert!(
                (grown - expected).abs() < 1e-3,
                "{grown} over an upwelling of {upwelling}, expected {expected}"
            );
        }
    }

    #[test]
    fn only_closely_gathered_continents_turn_the_mantle_over() {
        let mesh = draft_mesh();
        let assembled = |is_land: &dyn Fn(Vec3) -> bool| {
            let mut st = two_plate_ocean(&mesh, 0.0, 0.0);
            for c in 0..mesh.len() {
                if is_land(mesh.points[c]) {
                    st.crust[c] = CrustType::Continental as u8;
                }
            }
            let radius_km = params_with_step(2.0).radius_km;
            let girdle = st.landmass_girdle(&mesh, radius_km);
            st.track_supercontinent(&mesh, &girdle, 2.0);
            st.supercontinent_since_myr.is_some()
        };
        assert!(assembled(&|point| point[2] > 0.3));
        assert!(!assembled(&|point| point[2].abs() < 0.3));

        // Continents over 30 % of the planet: a round one and a smaller one with `share` of the
        // area, `apart` radians away.
        let with_companion = |share: f64, apart: f64| {
            let cos_radius = |share: f64| 1.0 - 2.0 * 0.3 * share;
            let companion = [math::sin(apart), 0.0, math::cos(apart)];
            assembled(&|point| {
                point[2] > cos_radius(1.0 - share)
                    || math::dot(point, companion) > cos_radius(share)
            })
        };
        assert!(with_companion(0.20, math::PI), "clustering 0.60");
        assert!(!with_companion(0.25, math::PI), "clustering 0.50");
        assert!(with_companion(0.32, 1.7), "largest landmass 68 %");
        assert!(!with_companion(0.38, 1.7), "largest landmass 62 %");
    }

    #[test]
    fn the_slab_record_and_the_overturn_survive_a_full_step() {
        let mesh = draft_mesh();
        let params = params_with_step(2.0);
        let key = Key::from_seed("survival");
        let config = crate::config::WorldConfig::default();
        let mut st = super::super::init::initial_state(&config, &mesh, key);
        st.supercontinent_since_myr = None;
        st.slab_dipole = [0.0, 0.0, 50.0];
        st.overturn = [0.0, 0.0, 1.0];
        let steps = 10;
        for _ in 0..steps {
            st.step(&mesh, &params, key);
        }
        let faded = math::exp(-2.0 * f64::from(steps) / 300.0);
        assert!(
            (st.slab_dipole[2] / 50.0 - faded).abs() < 0.05,
            "{:?}",
            st.slab_dipole
        );
        assert!(st.overturn[2] > 0.8, "{:?}", st.overturn);
    }

    /// Speed (cm/yr) at which a full overturn sinking under the north pole carries a plate of
    /// the given angular radius around the x axis, ringed by trenches or not, that carries a
    /// continent where `is_land` says.
    fn drift_of_cap(
        mesh: &SphereMesh,
        angular_radius: f64,
        ringed: bool,
        params: &SimParams,
        is_land: impl Fn(Vec3) -> bool,
    ) -> f64 {
        let velocity_with = |overturn: Vec3| {
            let mut st = two_plate_ocean(mesh, 0.0, 0.0);
            for c in 0..mesh.len() {
                let inside = mesh.points[c][0] > math::cos(angular_radius);
                st.plate[c] = u16::from(inside);
                if inside && is_land(mesh.points[c]) {
                    st.crust[c] = CrustType::Continental as u8;
                }
            }
            st.boundary.fill(Boundary::None as u8);
            for c in 0..mesh.len() {
                let rim = mesh
                    .neighbors(c)
                    .iter()
                    .any(|&nb| st.plate[nb as usize] == 0);
                if ringed && rim && st.plate[c] == 1 {
                    st.boundary[c] = Boundary::Subduction as u8;
                    st.age[c] = 0.0;
                }
            }
            for step in 0..30 {
                st.slab_dipole = overturn;
                st.overturn = overturn;
                st.update_kinematics(mesh, params, Key::from_seed("drift").child(step));
            }
            st.plates[1].velocity([1.0, 0.0, 0.0])
        };
        let extra = math::sub(velocity_with([0.0, 0.0, 1.0]), velocity_with([0.0; 3]));
        rad_per_myr_to_cm_per_yr(extra[2], params.radius_km)
    }

    #[test]
    fn a_full_overturn_carries_plates_at_five_cm_per_yr() {
        let mesh = draft_mesh();
        for (heat, radius) in [(1.0, 1.0), (0.5, 1.0), (3.0, 1.0), (1.0, 0.5), (1.0, 1.25)] {
            let earth = params_with_step(2.0);
            let params = SimParams {
                mantle_heat: heat,
                radius_km: radius * earth.radius_km,
                ..earth
            };
            let drift = drift_of_cap(&mesh, 0.7, false, &params, |_| false);
            // Mean flow over a cap of 0.7 rad that turns as one plate.
            let expected = 5.0 * heat * (1.0 + math::cos(0.7)) / 2.0;
            assert!(
                (drift / expected - 1.0).abs() < 0.005,
                "{drift} against {expected} cm/yr at heat {heat} and {radius} Earth radii"
            );
        }
    }

    #[test]
    fn trenches_and_a_small_base_slow_the_overturns_drift() {
        let mesh = draft_mesh();
        let params = params_with_step(2.0);
        let free = drift_of_cap(&mesh, 0.7, false, &params, |_| false);
        let ringed = drift_of_cap(&mesh, 0.7, true, &params, |_| false);
        let base = 2.0 * math::PI * (1.0 - math::cos(0.7));
        let trench = 2.0 * math::PI * math::sin(0.7) * TRENCH_RESISTANCE_KM / 6371.0;
        let expected = base / (base + trench);
        assert!(
            (ringed / free - expected).abs() < 0.03,
            "{ringed} against {free} cm/yr, expected a share of {expected}"
        );

        let small = drift_of_cap(&mesh, 0.15, false, &params, |_| false);
        let small_base = 2.0 * math::PI * (1.0 - math::cos(0.15));
        assert!(
            (small / OVERTURN_CM_PER_YR - small_base / 0.25).abs() < 0.03,
            "{small} cm/yr"
        );
    }

    #[test]
    fn the_overturn_drags_continents_harder_than_ocean_floor() {
        let mesh = draft_mesh();
        let params = params_with_step(2.0);
        let floor = drift_of_cap(&mesh, 0.15, false, &params, |_| false);
        let continent = drift_of_cap(&mesh, 0.15, false, &params, |_| true);
        assert!(
            (continent / floor - 2.5).abs() < 0.05,
            "{continent} against {floor} cm/yr"
        );
    }

    #[test]
    fn only_ocean_floor_pushes_away_from_a_ridge() {
        let mesh = draft_mesh();
        let pushed_by_age_of = |graded: CrustType| {
            let spin = |is_graded: bool| {
                let mut st = two_plate_ocean(&mesh, 0.0, 0.0);
                st.boundary.fill(Boundary::None as u8);
                for c in 0..mesh.len() {
                    if mesh.points[c][1] > 0.3 {
                        st.crust[c] = CrustType::Continental as u8;
                    }
                    if is_graded && st.crust[c] == graded as u8 {
                        st.age[c] = 40.0 * (1.0 + mesh.points[c][0]) as f32;
                    }
                }
                for step in 0..30 {
                    let key = Key::from_seed("push").child(step);
                    st.update_kinematics(&mesh, &params_with_step(2.0), key);
                }
                st.plates[1].w
            };
            math::len(math::sub(spin(true), spin(false)))
        };
        assert_eq!(pushed_by_age_of(CrustType::Continental), 0.0);
        let push_cm = rad_per_myr_to_cm_per_yr(pushed_by_age_of(CrustType::Oceanic), 6371.0);
        assert!(push_cm > 0.1, "ocean floor is pushed at {push_cm} cm/yr");
    }

    /// Two continental hemispheres that close along half of their boundary at `speed_cm_yr`.
    fn colliding_continents(mesh: &SphereMesh, speed_cm_yr: f64) -> SimState {
        let mut st = two_plate_ocean(mesh, 0.0, speed_cm_yr);
        st.crust.fill(CrustType::Continental as u8);
        st.contact.clear();
        st
    }

    #[test]
    fn a_collision_resists_in_proportion_to_mantle_heat() {
        let mesh = draft_mesh();
        // The front runs along half of a great circle. A unit force per length turns the plate by
        // ∫ sin θ dθ = 2 about its middle, of which the cells of a straight boundary count some 0.7.
        let hemisphere = 2.0 * math::PI * (1.0 + KEEL_DRAG);
        let expected_at_heat_1 = 0.7 * 2.75 * 2.0 / hemisphere;
        for heat in [0.7, 1.0, 2.0] {
            let params = SimParams {
                mantle_heat: heat,
                ..params_with_step(2.0)
            };
            let mut closing = colliding_continents(&mesh, 5.0);
            closing.boundary = classify_boundaries(&mesh, &closing, params.radius_km).kind;
            let mut free = closing.clone();
            free.boundary.fill(Boundary::None as u8);
            let key = Key::from_seed("resist");
            for st in [&mut closing, &mut free] {
                for step in 0..30 {
                    st.update_kinematics(&mesh, &params, key.child(step));
                }
            }
            let expected = expected_at_heat_1 * heat;
            let slowed = math::sub(free.plates[1].w, closing.plates[1].w);
            let slowed_cm = rad_per_myr_to_cm_per_yr(math::len(slowed), params.radius_km);
            assert!(
                (slowed_cm / expected - 1.0).abs() < 0.1,
                "slowed by {slowed_cm} cm/yr at heat {heat}, expected {expected}"
            );
        }
    }

    /// Myr until two continents that close at `speed_cm_yr` weld, their boundary free of ridges.
    fn time_to_weld(mesh: &SphereMesh, speed_cm_yr: f64, params: &SimParams) -> f64 {
        let mut st = colliding_continents(mesh, speed_cm_yr);
        st.boundary = classify_boundaries(mesh, &st, params.radius_km).kind;
        for kind in &mut st.boundary {
            if *kind == Boundary::Divergent as u8 {
                *kind = Boundary::Transform as u8;
            }
        }
        let girdle = st.landmass_girdle(mesh, params.radius_km);
        let mut pressed = 0.0;
        while !st
            .events
            .iter()
            .any(|event| event.kind == EventKind::Suture)
        {
            assert!(pressed < 200.0, "never welds with {params:?}");
            st.plate_events(mesh, params, Key::from_seed("weld"), &girdle);
            pressed += params.dt;
        }
        pressed
    }

    #[test]
    fn a_collision_welds_after_the_same_time_at_any_step() {
        let mesh = draft_mesh();
        for dt in [1.0, 2.0, 5.0, 10.0] {
            for speed_cm_yr in [1.0, 5.0] {
                let pressed = time_to_weld(&mesh, speed_cm_yr, &params_with_step(dt));
                assert!((pressed - 70.0).abs() < 1e-6, "{pressed} at {dt} Myr steps");
            }
        }
    }

    #[test]
    fn a_collision_is_shorter_in_a_hotter_mantle_and_on_a_smaller_planet() {
        let mesh = draft_mesh();
        for (mantle_heat, radius, expected) in [
            (2.0, 1.0, 35.0),
            (0.5, 1.0, 140.0),
            (1.0, 0.5, 35.0),
            (1.0, 1.5, 105.0),
            (2.0, 0.5, 18.0),
        ] {
            let params = SimParams {
                mantle_heat,
                radius_km: radius * EARTH_RADIUS_KM,
                ..params_with_step(1.0)
            };
            let pressed = time_to_weld(&mesh, 5.0, &params);
            assert!(
                (pressed - expected).abs() < 1e-6,
                "{pressed} Myr at mantle heat {mantle_heat} and {radius} Earth radii"
            );
        }
    }

    #[test]
    fn continents_that_meet_again_after_a_long_collision_part_first() {
        let mesh = draft_mesh();
        let mut st = colliding_continents(&mesh, 5.0);
        st.boundary = classify_boundaries(&mesh, &st, EARTH_RADIUS_KM).kind;
        let pressing = st.boundary.clone();
        for _ in 0..100 {
            st.track_collisions(&mesh, 2.0);
        }
        assert_eq!(st.contact[&(0, 1)].pressed_myr, COLLISION_MYR);
        st.boundary.fill(Boundary::None as u8);
        for _ in 0..20 {
            st.track_collisions(&mesh, 2.0);
        }
        st.boundary = pressing;
        st.track_collisions(&mesh, 2.0);
        assert_eq!(st.contact[&(0, 1)].pressed_myr, COLLISION_MYR - 38.0);
    }

    #[test]
    fn ocean_floor_sinking_under_a_continent_is_no_collision() {
        let mesh = draft_mesh();
        for ocean_plate in [0, 1] {
            let mut st = colliding_continents(&mesh, 5.0);
            for c in 0..mesh.len() {
                if st.plate[c] == ocean_plate {
                    st.crust[c] = CrustType::Oceanic as u8;
                }
            }
            st.boundary = classify_boundaries(&mesh, &st, EARTH_RADIUS_KM).kind;
            for kind in &mut st.boundary {
                if *kind != Boundary::None as u8 {
                    *kind = Boundary::Convergent as u8;
                }
            }
            assert!(st.track_collisions(&mesh, 2.0).is_empty());
            assert!(st.contact.is_empty());
        }
    }

    #[test]
    fn mantle_heat_adds_magma_but_no_shortening_when_the_plates_close_alike() {
        use super::super::ledger;
        let mesh = draft_mesh();
        let grown = |kind: Shortening, mantle_heat: f64| {
            let params = SimParams {
                mantle_heat,
                ..params_with_step(2.0)
            };
            let mut st = shortened_continent(&mesh, kind, 35.0);
            st.interact(&mesh, &params, Key::from_seed("shorten"));
            st.ledger.flux
        };
        for (kind, parts) in [
            (
                Shortening::FarField,
                &[ledger::SUTURE, ledger::FAR_FIELD][..],
            ),
            (Shortening::FlatSlab, &[ledger::FLAT_SLAB]),
            (Shortening::Retroarc, &[ledger::RETROARC]),
        ] {
            let (mild, hot) = (grown(kind, 1.0), grown(kind, 2.0));
            for &part in parts {
                assert!(mild[part] > 0.0, "{kind:?}: {mild:?}");
                let ratio = hot[part] / mild[part];
                assert!((ratio - 1.0).abs() < 1e-4, "{kind:?} grew {ratio} times");
            }
            if matches!(kind, Shortening::Retroarc) {
                let ratio = hot[ledger::ARC] / mild[ledger::ARC];
                assert!((ratio - 2.0).abs() < 0.01, "arc magma grew {ratio} times");
            }
        }
    }

    #[test]
    fn plate_events_make_the_moved_crust_the_new_reference_at_once() {
        let mesh = draft_mesh();
        let moved = |plates_changed: bool| {
            let mut st = drifting_continent(&mesh, 5.0);
            st.resample();
            st.advect(&mesh, 4.0);
            st.resample_when_due(&mesh, 4.0, plates_changed);
            (
                st.since_resample_myr,
                st.rot.iter().all(|turn| *turn == IDENTITY),
            )
        };
        assert_eq!(moved(false), (4.0, false));
        assert_eq!(moved(true), (0.0, true));
    }

    #[test]
    fn the_upwelling_follows_the_supercontinent_that_stands() {
        let mesh = draft_mesh();
        let mut st = two_plate_ocean(&mesh, 0.0, 0.0);
        let mut gather_around = |center: Vec3| {
            for c in 0..mesh.len() {
                let is_land = math::dot(mesh.points[c], center) > 0.4;
                st.crust[c] = if is_land {
                    CrustType::Continental as u8
                } else {
                    CrustType::Oceanic as u8
                };
            }
            let girdle = st.landmass_girdle(&mesh, EARTH_RADIUS_KM);
            st.track_supercontinent(&mesh, &girdle, 50.0);
            assert!(st.upwelling > 0.05);
            math::dot(st.upwelling_center, center)
        };
        for center in [[0.0, 0.0, 1.0], [1.0, 0.0, 0.0]] {
            assert!(gather_around(center) > 0.99);
        }
    }

    #[test]
    fn plates_that_still_spread_along_more_of_their_boundary_do_not_weld() {
        let mesh = draft_mesh();
        let params = params_with_step(2.0);
        let mut st = colliding_continents(&mesh, 5.0);
        st.boundary = classify_boundaries(&mesh, &st, params.radius_km).kind;
        for c in 0..mesh.len() {
            if st.boundary[c] == Boundary::Convergent as u8 && mesh.points[c][0] > 0.5 {
                st.boundary[c] = Boundary::Transform as u8;
            }
        }
        let girdle = st.landmass_girdle(&mesh, params.radius_km);
        let sutures_after = |st: &mut SimState, steps: u32| {
            for _ in 0..steps {
                st.plate_events(&mesh, &params, Key::from_seed("weld"), &girdle);
            }
            let sutures = st.events.iter().filter(|e| e.kind == EventKind::Suture);
            sutures.count()
        };
        assert_eq!(sutures_after(&mut st, 50), 0);
        assert_eq!(st.contact[&(0, 1)].pressed_myr, COLLISION_MYR);

        for kind in &mut st.boundary {
            if *kind == Boundary::Divergent as u8 {
                *kind = Boundary::Transform as u8;
            }
        }
        assert_eq!(sutures_after(&mut st, 1), 1);
    }

    #[test]
    fn the_mantle_warms_under_joined_continents_from_their_first_contact() {
        let mesh = draft_mesh();
        let params = params_with_step(2.0);
        let mut st = colliding_continents(&mesh, 5.0);
        st.boundary = classify_boundaries(&mesh, &st, params.radius_km).kind;
        for kind in &mut st.boundary {
            if *kind == Boundary::Divergent as u8 {
                *kind = Boundary::Transform as u8;
            }
        }
        st.time_myr = 100.0;
        for plate in &mut st.plates {
            plate.born_myr = -300.0;
        }
        let contact = Contact {
            pressed_myr: COLLISION_MYR,
            since_myr: 20.0,
        };
        st.contact.insert((0, 1), contact);
        let girdle = st.landmass_girdle(&mesh, params.radius_km);
        st.plate_events(&mesh, &params, Key::from_seed("weld"), &girdle);
        let joined: Vec<f64> = st
            .plates
            .iter()
            .filter(|plate| plate.alive)
            .map(|plate| plate.born_myr)
            .collect();
        assert_eq!(joined, [20.0]);
    }

    #[test]
    fn a_new_plate_does_not_inherit_the_collisions_of_the_one_whose_id_it_takes() {
        let mesh = draft_mesh();
        let mut st = two_plate_ocean(&mesh, 0.0, 0.0);
        st.plate.fill(0);
        st.plates[1].alive = false;
        let contact = Contact {
            pressed_myr: 60.0,
            since_myr: 0.0,
        };
        st.contact = BTreeMap::from([((0, 1), contact), ((0, 2), contact), ((1, 2), contact)]);
        assert_eq!(st.new_plate([0.0; 3], [0.0; 3], [0.0; 3]), 1);
        assert_eq!(st.contact, BTreeMap::from([((0, 2), contact)]));
    }

    #[test]
    fn a_collision_that_stops_runs_its_clock_back() {
        let mesh = draft_mesh();
        let mut st = colliding_continents(&mesh, 5.0);
        st.time_myr = 100.0;
        st.boundary = classify_boundaries(&mesh, &st, params_with_step(2.0).radius_km).kind;
        for _ in 0..10 {
            st.track_collisions(&mesh, 2.0);
        }
        st.boundary.fill(Boundary::None as u8);
        for _ in 0..5 {
            st.track_collisions(&mesh, 2.0);
        }
        let contact = st.contact[&(0, 1)];
        assert!((contact.pressed_myr - 10.0).abs() < 1e-9, "{contact:?}");
        assert_eq!(contact.since_myr, 100.0);
        for _ in 0..5 {
            st.track_collisions(&mesh, 2.0);
        }
        assert!(st.contact.is_empty());
    }

    #[test]
    fn a_collision_goes_on_when_one_of_its_plates_joins_a_third() {
        let mesh = draft_mesh();
        let mut st = two_plate_ocean(&mesh, 0.0, 0.0);
        let contact = |pressed_myr: f64, since_myr: f64| Contact {
            pressed_myr,
            since_myr,
        };
        st.contact = BTreeMap::from([
            ((0, 1), contact(60.0, 0.0)),
            ((0, 2), contact(10.0, 50.0)),
            ((1, 2), contact(30.0, 30.0)),
            ((1, 3), contact(5.0, 55.0)),
        ]);
        st.merge_plate(1, 0);
        let expected =
            BTreeMap::from([((0, 2), contact(30.0, 30.0)), ((0, 3), contact(5.0, 55.0))]);
        assert_eq!(st.contact, expected);
    }

    #[test]
    fn ridge_push_grows_with_the_age_of_the_flank() {
        let mesh = draft_mesh();
        let push_with_flank_age = |age_scale: f32| {
            let mut st = two_plate_ocean(&mesh, 0.0, 0.0);
            for c in 0..mesh.len() {
                let latitude = math::asin(mesh.points[c][2].abs());
                st.age[c] = age_scale * (latitude / math::FRAC_PI_2) as f32;
            }
            let torque = (0..mesh.len())
                .filter(|&c| st.plate[c] == 1 && mesh.points[c][0] > 0.0)
                .fold([0.0; 3], |sum, c| {
                    math::add(sum, ridge_push_torque(&mesh, &st, c))
                });
            math::len(torque)
        };
        // Half a ring of ridge whose flank matures 18° from it pushes like the same length
        // of boundary: ∫ cos φ dφ over the half ring = 2.
        let mature = push_with_flank_age(400.0);
        let young = push_with_flank_age(10.0);
        let boundary_push = 2.0;
        assert!(
            (mature / boundary_push - 1.0).abs() < 0.1,
            "mature flank push {mature:.3} against {boundary_push:.3}"
        );
        assert!(
            young < 0.15 * mature,
            "young flank push {young:.3} against mature {mature:.3}"
        );
    }

    #[test]
    fn old_floor_at_weak_zones_founders_in_proportion_to_its_age() {
        let cfg = crate::config::WorldConfig {
            seed: "initiation-test".into(),
            quality: crate::config::Quality::Draft,
            ..Default::default()
        };
        let h = crate::history::History::new(&cfg);
        let mesh = &h.mesh;
        let mut st = h.branches[0].head.clone();
        st.crust.fill(CrustType::Oceanic as u8);
        st.plate.fill(0);
        st.boundary.fill(Boundary::None as u8);
        st.age.fill(90.0);
        let radius = 6371.0;
        assert!(st.initiation_sites(mesh, radius).is_empty());

        let far_apart = |a: usize, b: usize| mesh.dist(a, b) > 0.5;
        let (fracture, older, margin) = (0, mesh.len() / 3, 2 * mesh.len() / 3);
        assert!(
            far_apart(fracture, older) && far_apart(older, margin) && far_apart(fracture, margin)
        );
        st.age[fracture] = 150.0;
        st.age[older] = 250.0;
        st.age[margin] = 110.0;
        let coast = mesh.neighbors(margin)[0] as usize;
        st.crust[coast] = CrustType::Continental as u8;
        let weight = |st: &SimState, c: usize| {
            st.initiation_sites(mesh, radius)
                .iter()
                .find(|s| s.0 == c)
                .map(|s| s.2 / mesh.area[c].sqrt())
        };
        let (w_fracture, w_older) = (weight(&st, fracture).unwrap(), weight(&st, older).unwrap());
        assert!((w_older / w_fracture - 27.0).abs() < 1e-9);
        assert!(weight(&st, margin).is_some());

        st.plate[coast] = 1;
        assert!(
            weight(&st, margin).is_none(),
            "another plate's continent is no passive margin"
        );
        for active in [
            Boundary::Subduction,
            Boundary::Convergent,
            Boundary::Divergent,
        ] {
            st.boundary[older] = active as u8;
            assert!(weight(&st, older).is_none(), "{active:?}");
        }
    }

    #[test]
    fn a_new_arc_matures_as_its_slab_reaches_depth() {
        let cfg = crate::config::WorldConfig {
            seed: "arc-maturity-test".into(),
            quality: crate::config::Quality::Draft,
            ..Default::default()
        };
        let h = crate::history::History::new(&cfg);
        let mesh = &h.mesh;
        let n = mesh.len();
        let mut st = h.branches[0].head.clone();
        st.plate.fill(0);
        let arc_cell = 0;
        let slab_cell = mesh.neighbors(arc_cell)[0] as usize;
        st.plate[slab_cell] = 1;
        let mut kind = vec![Boundary::None as u8; n];
        kind[arc_cell] = Boundary::Convergent as u8;
        kind[slab_cell] = Boundary::Subduction as u8;
        let info = BoundaryInfo {
            kind,
            dir: vec![[0.0; 3]; n],
            closing_cm: vec![5.0; n],
            across_cont: vec![false; n],
        };
        let mut hop = vec![u8::MAX; n];
        hop[arc_cell] = 0;
        let collide = vec![false; n];
        let dt = 2.0;
        let maturity = |st: &mut SimState| {
            let m = st.advance_subduction_zones(mesh, &info, &hop, &collide, dt)[arc_cell];
            st.step += 1;
            st.time_myr += dt;
            m
        };

        st.step = 0;
        st.subduction_zones.clear();
        assert_eq!(maturity(&mut st), 1.0, "trenches at the start are mature");

        st.subduction_zones.clear();
        let ramp: Vec<f32> = (0..6).map(|_| maturity(&mut st)).collect();
        assert_eq!(ramp[0], 0.0, "100 km of slab is too shallow to melt");
        assert!(ramp[2] > 0.0 && ramp[2] < 1.0, "{ramp:?}");
        assert!(ramp.windows(2).all(|w| w[1] >= w[0]), "{ramp:?}");
        assert_eq!(ramp[3], 1.0, "mature after 8 Myr at 5 cm/yr");

        st.inherit_subduction_zones(1, 2);
        assert!(
            st.subduction_zones.contains_key(&(0, 2)),
            "a split plate keeps its slab"
        );

        hop[arc_cell] = u8::MAX;
        for _ in 0..6 {
            st.advance_subduction_zones(mesh, &info, &hop, &collide, dt);
            st.time_myr += dt;
        }
        assert!(
            st.subduction_zones.is_empty(),
            "an idle trench loses its slab"
        );
    }

    /// A cell on the equator at longitude 0 and its eastern neighbor.
    fn site_sinking_east(mesh: &SphereMesh) -> (usize, usize) {
        let trench = mesh.nearest([1.0, 0.0, 0.0], None) as usize;
        let over = mesh
            .neighbors(trench)
            .iter()
            .map(|&nb| nb as usize)
            .max_by(|&a, &b| mesh.points[a][1].total_cmp(&mesh.points[b][1]))
            .unwrap();
        (trench, over)
    }

    /// Share of a continent's cells that sink when a trench at longitude 0 dips east, on a
    /// one-plate world whose only continent is where `is_land` says.
    fn sinking_share_of_continent(mesh: &SphereMesh, is_land: impl Fn(Vec3) -> bool) -> f64 {
        let mut st = two_plate_ocean(mesh, 0.0, 0.0);
        st.plate.fill(0);
        let land: Vec<usize> = (0..mesh.len())
            .filter(|&c| is_land(mesh.points[c]))
            .collect();
        for &c in &land {
            st.crust[c] = CrustType::Continental as u8;
        }
        let (trench, over) = site_sinking_east(mesh);
        assert!(!is_cont(st.crust[trench]));
        let sinking = st.sinking_side(mesh, trench, over, 0);
        let riding = sinking.iter().filter(|&&c| is_cont(st.crust[c])).count();
        riding as f64 / land.len() as f64
    }

    fn within(point: Vec3, latitude: f64, longitude: f64, radius: f64) -> bool {
        let center = [
            math::cos(latitude) * math::cos(longitude),
            math::cos(latitude) * math::sin(longitude),
            math::sin(latitude),
        ];
        math::dot(point, center) > math::cos(radius)
    }

    #[test]
    fn a_continent_across_a_new_trench_line_goes_whole_with_the_side_holding_most_of_it() {
        let mesh = draft_mesh();
        let share_at = |longitude: f64| {
            sinking_share_of_continent(&mesh, |point| within(point, 0.8, longitude, 0.4))
        };
        assert_eq!(share_at(-0.25), 1.0, "mostly behind the trench");
        assert_eq!(share_at(0.25), 0.0, "mostly ahead of the trench");
    }

    #[test]
    fn a_continent_that_overrides_a_new_trench_stays_even_if_most_of_it_lies_behind() {
        let mesh = draft_mesh();
        let (trench, over) = site_sinking_east(&mesh);
        let bay = mesh.nearest([math::cos(0.2), -math::sin(0.2), 0.0], None) as usize;
        let bay_radius = 0.5 * (mesh.dist(bay, trench) + mesh.dist(bay, over));
        let is_land = |point: Vec3| {
            within(point, 0.0, -0.5, 0.9)
                && math::dot(point, mesh.points[bay]) < math::cos(bay_radius)
        };
        assert!(is_land(mesh.points[over]));
        let share = sinking_share_of_continent(&mesh, is_land);
        assert_eq!(share, 0.0);
    }

    #[test]
    fn plates_split_off_by_a_rift_keep_the_slabs_of_their_parent() {
        let mesh = draft_mesh();
        let params = params_with_step(2.0);
        let mature = SubductionZone {
            slab_km: 500.0,
            seen_myr: 0.0,
            beneath_ocean: true,
            turned_myr: f64::NEG_INFINITY,
        };
        let one_plate = |mut st: SimState| {
            st.plate.fill(0);
            st.subduction_zones.clear();
            st.subduction_zones.insert((5, 0), mature);
            st
        };
        let ocean = one_plate(two_plate_ocean(&mesh, 0.0, 0.0));
        let continent = one_plate(drifting_continent(&mesh, 0.0));
        let new_plates_with_slabs = |mut st: SimState, key: Key, on_continent: bool| {
            let stats = st.plate_stats(&mesh);
            let split = if on_continent {
                st.rift_continent(&mesh, &params, key, 0, &stats, 0.0)
            } else {
                st.rift_ocean(&mesh, &params, key, 0, &stats)
            };
            assert!(split);
            let new_plates: std::collections::BTreeSet<u16> =
                st.plate.iter().copied().filter(|&p| p != 0).collect();
            assert!(!new_plates.is_empty());
            for &id in &new_plates {
                assert_eq!(
                    st.subduction_zones.get(&(5, id)),
                    Some(&mature),
                    "plate {id} of {} lost its slab",
                    new_plates.len()
                );
            }
            new_plates.len()
        };
        let keys = || (0..40).map(|trial| Key::from_seed("rift-slabs").child(trial));
        assert_eq!(
            new_plates_with_slabs(ocean, keys().next().unwrap(), false),
            1
        );
        let split_into: std::collections::BTreeSet<usize> = keys()
            .map(|key| new_plates_with_slabs(continent.clone(), key, true))
            .collect();
        assert_eq!(
            split_into.into_iter().collect::<Vec<_>>(),
            [1, 2],
            "both two- and three-armed rifts are covered"
        );
    }

    #[test]
    fn a_continent_behind_a_new_trench_rides_with_the_sinking_plate() {
        let mesh = draft_mesh();
        let mut st = two_plate_ocean(&mesh, 0.0, 0.0);
        st.plate.fill(0);
        let near = |c: usize, longitude: f64| {
            let center = [math::cos(longitude), math::sin(longitude), 0.0];
            math::dot(mesh.points[c], center) > math::cos(0.3)
        };
        for c in 0..mesh.len() {
            if near(c, 0.6) || near(c, -1.0) {
                st.crust[c] = CrustType::Continental as u8;
            }
        }
        let (trench, over) = site_sinking_east(&mesh);
        let mut sinks = vec![false; mesh.len()];
        for c in st.sinking_side(&mesh, trench, over, 0) {
            sinks[c] = true;
        }
        for c in 0..mesh.len() {
            if near(c, -1.0) {
                assert!(sinks[c], "the continent behind the trench is left behind");
            }
            if near(c, 0.6) {
                assert!(!sinks[c], "the overriding continent sinks");
            }
        }
    }

    #[test]
    fn a_slab_pulls_in_proportion_to_its_length() {
        let mesh = draft_mesh();
        let mut st = two_plate_ocean(&mesh, 0.0, 5.0);
        let cell = (0..mesh.len())
            .find(|&c| {
                st.plate[c] == 1
                    && mesh
                        .neighbors(c)
                        .iter()
                        .any(|&nb| st.plate[nb as usize] == 0)
            })
            .unwrap();
        st.subduction_zones.clear();
        assert_eq!(st.hanging_slab(&mesh, cell), 0.0);
        for (slab_km, share) in [(190.0, 0.25), (380.0, 0.5), (3000.0, 1.0)] {
            let zone = SubductionZone {
                slab_km,
                seen_myr: 0.0,
                beneath_ocean: true,
                turned_myr: f64::NEG_INFINITY,
            };
            st.subduction_zones.insert((0, 1), zone);
            assert!((st.hanging_slab(&mesh, cell) - share).abs() < 1e-12);
        }
    }

    /// One oceanic plate at rest whose floor north of the equator is `age_myr` old and south of
    /// it 50 Myr younger, so the equator is a fracture zone.
    fn fractured_basin(mesh: &SphereMesh, age_myr: f32) -> SimState {
        let mut st = two_plate_ocean(mesh, 0.0, 0.0);
        st.plate.fill(0);
        st.plates[1].alive = false;
        st.target_plates = 1;
        st.boundary.fill(Boundary::None as u8);
        st.subduction_zones.clear();
        for c in 0..mesh.len() {
            st.age[c] = if mesh.points[c][2] > 0.0 {
                age_myr
            } else {
                age_myr - 50.0
            };
        }
        st.resample();
        st
    }

    /// Runs `plate_events` alone for up to `myr`, with nothing aging, and returns the first trench
    /// that starts.
    fn first_trench(
        mesh: &SphereMesh,
        st: &mut SimState,
        params: &SimParams,
        key: Key,
        myr: f64,
    ) -> Option<TectonicEvent> {
        let girdle = st.landmass_girdle(mesh, params.radius_km);
        for step in 0..(myr / params.dt).round() as u64 {
            st.plate_events(mesh, params, key.child(step), &girdle);
            let start = st
                .events
                .iter()
                .find(|event| matches!(event.kind, EventKind::SubductionStart { .. }));
            if start.is_some() {
                return start.cloned();
            }
        }
        None
    }

    #[test]
    fn an_old_basin_gets_a_trench_and_a_young_one_does_not() {
        let mesh = draft_mesh();
        let params = params_with_step(2.0);
        for trial in 0..5 {
            let key = Key::from_seed("basin").child(trial);
            let mut old = fractured_basin(&mesh, 200.0);
            let start = first_trench(&mesh, &mut old, &params, key, 400.0)
                .expect("a 200 Myr old basin never subducts");
            assert!(start.lat.abs() < 5.0, "the trench starts off the weak zone");
            let sinking = start.plates.1;
            let sinking_old: Vec<bool> = (0..mesh.len())
                .filter(|&c| old.plate[c] == sinking)
                .map(|c| mesh.points[c][2] > 0.0)
                .collect();
            let old_share = sinking_old.iter().filter(|&&is_old| is_old).count() as f64
                / sinking_old.len() as f64;
            assert!(
                old_share > 0.9,
                "only {old_share} of the sinking floor is old"
            );
            let mut young = fractured_basin(&mesh, 95.0);
            assert!(first_trench(&mesh, &mut young, &params, key, 400.0).is_none());
        }
    }

    #[test]
    fn the_chance_of_a_new_trench_over_a_fixed_time_does_not_depend_on_the_step() {
        let mesh = draft_mesh();
        let basin = fractured_basin(&mesh, 200.0);
        let myr = 15.0;
        let radius_km = params_with_step(1.0).radius_km;
        let weak_zone_km: f64 = (0..mesh.len())
            .filter(|&c| {
                mesh.points[c][2] > 0.0
                    && mesh
                        .neighbors(c)
                        .iter()
                        .any(|&nb| mesh.points[nb as usize][2] <= 0.0)
            })
            .map(|c| mesh.area[c].sqrt() * radius_km)
            .sum();
        let starts_per_myr_per_1000_km = 0.00144;
        let expected = 1.0 - math::exp(-starts_per_myr_per_1000_km * weak_zone_km / 1000.0 * myr);
        assert!((0.3..0.8).contains(&expected), "{expected}");
        for (dt, mantle_heat) in [(1.0, 1.0), (2.0, 1.0), (5.0, 1.0), (2.0, 2.0)] {
            let params = SimParams {
                mantle_heat,
                ..params_with_step(dt)
            };
            let expected = 1.0 - math::pow(1.0 - expected, mantle_heat);
            let trials = 300;
            let started = (0..trials)
                .into_par_iter()
                .filter(|&trial| {
                    let key = Key::from_seed("step-chance").child(trial);
                    first_trench(&mesh, &mut basin.clone(), &params, key, myr).is_some()
                })
                .count();
            let share = started as f64 / trials as f64;
            assert!(
                (share - expected).abs() < 0.1,
                "dt {dt}, mantle heat {mantle_heat}: {share} of basins got a trench, expected {expected}"
            );
        }
    }

    #[test]
    fn each_site_is_picked_as_often_as_its_weight() {
        let sites = [(10, 11, 1.0), (20, 21, 2.0), (30, 31, 1.0)];
        let picks = [0.1, 0.3, 0.6, 0.9].map(|draw| pick_site(&sites, draw));
        assert_eq!(
            picks.map(Option::unwrap),
            [(10, 11), (20, 21), (20, 21), (30, 31)]
        );
        assert_eq!(pick_site(&[], 0.5), None);
    }

    /// An ocean plate with weak zones between bands of old and young floor.
    fn banded_basin(mesh: &SphereMesh) -> SimState {
        let mut st = fractured_basin(mesh, 200.0);
        for c in 0..mesh.len() {
            let north = math::asin(mesh.points[c][2]) / math::PI + 0.5;
            st.age[c] = if ((north * 10.0) as u16).is_multiple_of(2) {
                250.0
            } else {
                50.0
            };
        }
        st
    }

    #[test]
    fn starts_within_one_step_stop_at_the_largest_number_of_plates() {
        let mesh = draft_mesh();
        let params = params_with_step(200.0);
        for room in [1, 0] {
            let mut st = banded_basin(&mesh);
            while st.alive_plates() + room < MAX_PLATES {
                let mut plate = st.plates[0].clone();
                plate.alive = true;
                st.plates.push(plate);
            }
            let before = st.alive_plates();
            st.start_subduction(&mesh, &params, Key::from_seed("full"));
            assert_eq!(st.alive_plates(), MAX_PLATES, "from {before} plates");
        }
        let mut free = banded_basin(&mesh);
        let before = free.alive_plates();
        free.start_subduction(&mesh, &params, Key::from_seed("full"));
        assert!(free.alive_plates() > before + 1);
    }

    #[test]
    fn trenches_start_on_plate_boundaries_before_they_start_inside_plates() {
        let mesh = draft_mesh();
        let params = params_with_step(200.0);
        for trial in 0..5 {
            let mut st = banded_basin(&mesh);
            for c in 0..mesh.len() {
                st.plate[c] = u16::from(mesh.points[c][2] > 0.0);
            }
            st.plates[1].alive = true;
            st.start_subduction(&mesh, &params, Key::from_seed("order").child(trial));
            let splits: Vec<bool> = st
                .events
                .iter()
                .map(|event| event.plates.0.max(event.plates.1) > 1)
                .collect();
            assert!(splits.contains(&false) && splits.contains(&true));
            assert!(splits.is_sorted(), "{splits:?}");
        }
    }

    #[test]
    fn a_plate_that_cannot_split_at_one_site_is_not_tried_again_in_the_same_step() {
        let mesh = draft_mesh();
        let params = params_with_step(1000.0);
        let radius: f64 = 0.3;
        let mut basin = two_plate_ocean(&mesh, 0.0, 0.0);
        for c in 0..mesh.len() {
            let [_, y, z] = mesh.points[c];
            let from_middle = math::acos(z);
            basin.plate[c] = u16::from(from_middle > radius);
            let on_the_rim = from_middle > radius - mesh.spacing;
            basin.age[c] = match (y > 0.0, on_the_rim) {
                (true, _) => 200.0,
                (false, true) => 250.0,
                (false, false) => 60.0,
            };
            if basin.plate[c] == 1 {
                basin.crust[c] = CrustType::Craton as u8;
            }
        }
        basin.boundary.fill(Boundary::None as u8);
        basin.subduction_zones.clear();
        let trials = 60;
        let splits = (0..trials)
            .into_par_iter()
            .filter(|&trial| {
                let key = Key::from_seed("sliver").child(trial);
                basin.clone().start_subduction(&mesh, &params, key)
            })
            .count();
        assert!((1..trials as usize / 2).contains(&splits), "{splits}");
    }

    #[test]
    fn a_long_step_starts_as_many_trenches_as_short_ones() {
        let mesh = draft_mesh();
        let mut basin = fractured_basin(&mesh, 200.0);
        let bands = 10;
        for c in 0..mesh.len() {
            let north = math::asin(mesh.points[c][2]) / math::PI + 0.5;
            let band = ((north * f64::from(bands)) as u16).min(bands - 1);
            basin.plate[c] = band;
            basin.age[c] = if band.is_multiple_of(2) { 250.0 } else { 50.0 };
        }
        for plate in &mut basin.plates[..usize::from(bands)] {
            plate.alive = true;
            plate.w = [0.0; 3];
        }
        let mean_starts = |dt: f64| {
            let params = params_with_step(dt);
            let trials = 60;
            let starts: usize = (0..trials)
                .into_par_iter()
                .map(|trial| {
                    let mut st = basin.clone();
                    let girdle = st.landmass_girdle(&mesh, params.radius_km);
                    let key = Key::from_seed("many-starts").child(trial);
                    for step in 0..(10.0 / dt) as u64 {
                        st.plate_events(&mesh, &params, key.child(step), &girdle);
                    }
                    st.events
                        .iter()
                        .filter(|event| matches!(event.kind, EventKind::SubductionStart { .. }))
                        .count()
                })
                .sum();
            starts as f64 / trials as f64
        };
        let (short, long) = (mean_starts(1.0), mean_starts(10.0));
        assert!(short > 2.0, "only {short} trenches start");
        assert!(
            (long / short - 1.0).abs() < 0.2,
            "{long} starts in one step of 10 Myr against {short} in ten of 1 Myr"
        );
    }

    #[test]
    fn a_new_trench_is_pushed_shut_and_keeps_the_slabs_and_rifting_clock_of_its_plate() {
        let mesh = draft_mesh();
        let params = params_with_step(2.0);
        let mut st = fractured_basin(&mesh, 250.0);
        for c in 0..mesh.len() {
            let north = mesh.points[c][2];
            if north > 0.3 {
                st.age[c] = 250.0 - 260.0 * (north as f32 - 0.3);
            }
            if north > 0.95 {
                st.crust[c] = CrustType::Continental as u8;
            }
        }
        st.plates[0].born_myr = -20.0;
        st.plates[0].rift_prior_myr = Some(-90.0);
        let mature = SubductionZone {
            slab_km: 500.0,
            seen_myr: 0.0,
            beneath_ocean: true,
            turned_myr: f64::NEG_INFINITY,
        };
        st.subduction_zones.insert((5, 0), mature);
        let start = first_trench(&mesh, &mut st, &params, Key::from_seed("push"), 400.0).unwrap();
        let (over, sinking) = start.plates;
        assert_eq!(over, 0);
        assert_eq!(st.subduction_zones[&(5, sinking)], mature);
        assert_eq!(st.subduction_zones[&(5, 0)], mature);
        assert_eq!(st.subduction_zones[&(over, sinking)].slab_km, 0.0);

        let plate = &st.plates[sinking as usize];
        assert_eq!((plate.born_myr, plate.rift_prior_myr), (-20.0, Some(-90.0)));
        let push_cm = rad_per_myr_to_cm_per_yr(
            math::len(math::sub(plate.w, st.plates[0].w)),
            params.radius_km,
        );
        assert!((push_cm - 1.5).abs() < 0.1, "pushed at {push_cm} cm/yr");
        let info = classify_boundaries(&mesh, &st, params.radius_km);
        assert!(
            (0..mesh.len())
                .any(|c| st.plate[c] == sinking && info.kind[c] == Boundary::Subduction as u8)
        );
    }

    #[test]
    fn the_push_on_a_new_trench_scales_with_mantle_heat() {
        let mesh = draft_mesh();
        for mantle_heat in [0.5, 1.0, 2.0] {
            let params = SimParams {
                mantle_heat,
                ..params_with_step(2.0)
            };
            let mut st = fractured_basin(&mesh, 250.0);
            let key = Key::from_seed("hot-push");
            let sinking = first_trench(&mesh, &mut st, &params, key, 400.0)
                .unwrap()
                .plates
                .1;
            let boost = st.plates[sinking as usize].boost;
            let push_cm = rad_per_myr_to_cm_per_yr(math::len(boost), params.radius_km);
            assert!(
                (push_cm - 1.5 * mantle_heat).abs() < 0.05,
                "pushed at {push_cm} cm/yr at mantle heat {mantle_heat}"
            );
        }
    }

    #[test]
    fn a_new_slab_pulls_its_plate_less_than_a_mature_one() {
        let mesh = draft_mesh();
        let params = params_with_step(2.0);
        let speed_with = |slab_km: f64| {
            let mut st = ocean_ocean_subduction(&mesh, 3.0);
            st.boundary = classify_boundaries(&mesh, &st, params.radius_km).kind;
            let zone = SubductionZone {
                slab_km,
                seen_myr: 0.0,
                beneath_ocean: true,
                turned_myr: f64::NEG_INFINITY,
            };
            st.subduction_zones.clear();
            st.subduction_zones.insert((0, 1), zone);
            for step in 0..10 {
                st.update_kinematics(&mesh, &params, Key::from_seed("pull").child(step));
            }
            rad_per_myr_to_cm_per_yr(st.plates[1].w[0], params.radius_km)
        };
        let (new, half, mature) = (speed_with(0.0), speed_with(380.0), speed_with(760.0));
        assert!(
            half > new + 0.4 && mature > half + 0.4,
            "{new} {half} {mature} cm/yr"
        );
    }

    #[test]
    fn a_mature_continental_arc_adds_the_magma_earths_arcs_do_and_a_new_one_none() {
        let mesh = draft_mesh();
        let params = params_with_step(2.0);
        let closing_cm = 8.0;
        let arc_km3_per_km_myr = |slab_km: f64| {
            let mut st = continental_margin(&mesh, 38.0, closing_cm, 0.0, |st, c| st.age[c] = 80.0);
            st.step = 1;
            let zone = SubductionZone {
                slab_km,
                seen_myr: 0.0,
                beneath_ocean: true,
                turned_myr: f64::NEG_INFINITY,
            };
            st.subduction_zones.clear();
            st.subduction_zones.insert((0, 1), zone);
            let before = st.ledger.flux[super::super::ledger::ARC];
            st.interact(&mesh, &params, Key::from_seed("arc"));
            let added = st.ledger.flux[super::super::ledger::ARC] - before;
            let samples = 1000;
            let length_at_5_cm: f64 = (0..samples)
                .map(|index| math::PI * (f64::from(index) + 0.5) / f64::from(samples))
                .map(|angle| closing_cm * math::sin(angle))
                .map(|rate| math::sqrt(rate / 5.0) * math::smoothstep(1.5, 5.0, rate))
                .sum::<f64>()
                * math::PI
                / f64::from(samples);
            added * params.radius_km / length_at_5_cm / params.dt
        };
        let mature = arc_km3_per_km_myr(1000.0);
        assert!((45.0..75.0).contains(&mature), "{mature} km³/km/Myr");
        assert_eq!(arc_km3_per_km_myr(0.0), 0.0);
    }

    #[test]
    fn a_trench_sinks_one_way_along_its_length_whatever_the_floor_ages() {
        let mesh = draft_mesh();
        let params = params_with_step(2.0);
        let mut st = two_plate_ocean(&mesh, 0.0, 5.0);
        for c in 0..mesh.len() {
            let patch = math::sin(8.0 * math::atan2(mesh.points[c][1], mesh.points[c][0])) > 0.0;
            st.age[c] = if patch == (st.plate[c] == 1) {
                90.0
            } else {
                40.0
            };
        }
        let sinking = |st: &SimState| -> BTreeSet<u16> {
            let info = classify_boundaries(&mesh, st, params.radius_km);
            (0..mesh.len())
                .filter(|&c| info.kind[c] == Boundary::Subduction as u8)
                .map(|c| st.plate[c])
                .collect()
        };
        st.subduction_zones.clear();
        assert_eq!(sinking(&st), BTreeSet::from([0, 1]));
        st.interact(&mesh, &params, Key::from_seed("polarity"));
        assert_eq!(st.subduction_zones.len(), 1);
        let first = sinking(&st);
        assert_eq!(first.len(), 1);
        let sub = *first.first().unwrap();
        st.start_trench(sub, 1 - sub);
        assert_eq!(sinking(&st), BTreeSet::from([1 - sub]));
    }

    #[test]
    fn a_slab_stays_down_when_another_plate_takes_over_its_trench() {
        let mesh = draft_mesh();
        let params = params_with_step(2.0);
        let mut st = ocean_ocean_subduction(&mesh, 5.0);
        st.subduction_zones.clear();
        st.interact(&mesh, &params, Key::from_seed("handover"));
        st.step = 1;
        let slab_km = st.subduction_zones[&(0, 1)].slab_km;
        assert!(slab_km > 760.0);
        st.plates[2].alive = true;
        st.plates[2].w = st.plates[0].w;
        for c in 0..mesh.len() {
            if st.plate[c] == 0 && mesh.points[c][0] > 0.0 {
                st.plate[c] = 2;
            }
        }
        st.interact(&mesh, &params, Key::from_seed("handover"));
        assert!(st.subduction_zones[&(2, 1)].slab_km > slab_km);
    }

    #[test]
    fn a_severed_plate_becomes_two_and_its_crumbs_join_a_neighbor() {
        let mesh = draft_mesh();
        let mut st = two_plate_ocean(&mesh, 0.0, 5.0);
        let crumb = mesh.nearest([1.0, 0.0, 0.0], None);
        for c in 0..mesh.len() {
            st.plate[c] = u16::from((-0.5..0.5).contains(&mesh.points[c][2]));
        }
        st.plates[0].w = [0.0, 0.0, 0.01];
        st.plate[crumb as usize] = 0;
        st.separate_severed_plates(&mesh);
        let (north, south) = (
            mesh.nearest([0.0, 0.0, 1.0], None) as usize,
            mesh.nearest([0.0, 0.0, -1.0], None) as usize,
        );
        assert_ne!(st.plate[north], st.plate[south]);
        assert_eq!(
            st.plates[st.plate[north] as usize].w,
            st.plates[st.plate[south] as usize].w
        );
        assert_eq!(st.plate[crumb as usize], 1);
        assert_eq!(st.alive_plates(), 3);
    }

    /// Two oceanic plates at rest: plate 1, north of the equator, `age_myr` old, and plate 0,
    /// 50 Myr younger.
    fn old_plate_beside_a_younger_one(mesh: &SphereMesh, age_myr: f32) -> SimState {
        let mut st = fractured_basin(mesh, age_myr);
        for c in 0..mesh.len() {
            st.plate[c] = u16::from(mesh.points[c][2] > 0.0);
        }
        st.plates[1].alive = true;
        st.resample();
        st
    }

    #[test]
    fn old_floor_starts_a_trench_more_easily_on_a_plate_boundary_than_inside_a_plate() {
        let mesh = draft_mesh();
        let radius_km = params_with_step(2.0).radius_km;
        let weight = |st: &SimState| -> f64 {
            st.initiation_sites(&mesh, radius_km)
                .iter()
                .map(|site| site.2)
                .sum()
        };
        let inside = weight(&fractured_basin(&mesh, 200.0));
        let on_boundary = weight(&old_plate_beside_a_younger_one(&mesh, 200.0));
        assert!((on_boundary / inside - 50.0).abs() < 1e-6);
    }

    #[test]
    fn old_floor_founders_beneath_its_weakest_neighbor_in_whatever_order_they_come() {
        let mut mesh = draft_mesh();
        let radius_km = params_with_step(2.0).radius_km;
        let (old, _) = site_sinking_east(&mesh);
        let around: Vec<usize> = mesh.neighbors(old).iter().map(|&nb| nb as usize).collect();
        let (coast, own, middling, youngest, sinking) =
            (around[0], around[1], around[2], around[3], around[4]);
        let mut st = two_plate_ocean(&mesh, 0.0, 0.0);
        st.plate.fill(0);
        st.boundary.fill(Boundary::None as u8);
        st.age.fill(90.0);
        st.subduction_zones.clear();
        st.start_trench(4, 0);
        st.age[old] = 200.0;
        for &nb in &around {
            st.age[nb] = 190.0;
        }
        st.crust[coast] = CrustType::Continental as u8;
        for (cell, plate, age) in [
            (own, 0, 10.0),
            (middling, 2, 60.0),
            (youngest, 3, 40.0),
            (sinking, 4, 5.0),
        ] {
            st.plate[cell] = plate;
            st.age[cell] = age;
        }
        let mut chosen = |st: &SimState| {
            let first = st
                .initiation_sites(&mesh, radius_km)
                .iter()
                .find(|site| site.0 == old)
                .map(|site| site.1);
            let cells = mesh.off[old] as usize..mesh.off[old + 1] as usize;
            for _ in 0..around.len() {
                mesh.nbr[cells.clone()].rotate_left(1);
                assert_eq!(st.weakest_neighbor(&mesh, old, &BTreeSet::new()), first);
            }
            first
        };
        assert_eq!(chosen(&st), Some(youngest));
        st.age[youngest] = 190.0;
        assert_eq!(chosen(&st), Some(middling));
        st.age[middling] = 190.0;
        assert_eq!(chosen(&st), Some(own));
        st.age[own] = 190.0;
        assert_eq!(chosen(&st), Some(coast));
        st.crust[coast] = CrustType::Oceanic as u8;
        assert_eq!(chosen(&st), None);
    }

    #[test]
    fn a_start_beside_a_continent_is_recorded_as_a_margin_start() {
        let mesh = draft_mesh();
        let params = params_with_step(2.0);
        let mut st = fractured_basin(&mesh, 250.0);
        st.age.fill(250.0);
        for c in 0..mesh.len() {
            if mesh.points[c][2] < -0.5 {
                st.crust[c] = CrustType::Continental as u8;
            }
        }
        let start = first_trench(&mesh, &mut st, &params, Key::from_seed("margin"), 400.0)
            .expect("old floor at a passive margin never sinks");
        assert_eq!(start.kind, EventKind::SubductionStart { at_margin: true });
    }

    #[test]
    fn a_boundary_start_pushes_the_old_plate_once_and_splits_nothing() {
        let mesh = draft_mesh();
        let params = params_with_step(2.0);
        let mut st = old_plate_beside_a_younger_one(&mesh, 200.0);
        let key = Key::from_seed("boundary");
        let start = first_trench(&mesh, &mut st, &params, key, 400.0).unwrap();
        assert_eq!(start.plates, (0, 1));
        assert_eq!(start.kind, EventKind::SubductionStart { at_margin: false });
        assert_eq!(st.alive_plates(), 2);
        let pushed = st.plates[1].w;
        let push_cm = rad_per_myr_to_cm_per_yr(math::len(pushed), params.radius_km);
        assert!((push_cm - 1.5).abs() < 0.1, "pushed at {push_cm} cm/yr");
        let info = classify_boundaries(&mesh, &st, params.radius_km);
        assert!(
            (0..mesh.len()).any(|c| st.plate[c] == 1 && info.kind[c] == Boundary::Subduction as u8)
        );

        assert!(st.initiation_sites(&mesh, params.radius_km).is_empty());
        let girdle = st.landmass_girdle(&mesh, params.radius_km);
        for step in 0..200 {
            st.plate_events(&mesh, &params, key.child(1000 + step), &girdle);
        }
        assert_eq!(st.plates[1].w, pushed, "a running trench is pushed again");
        assert_eq!(st.events.len(), 1);
    }

    #[test]
    fn old_floor_on_the_overriding_side_reverses_a_running_trench() {
        let mesh = draft_mesh();
        let params = params_with_step(2.0);
        let mut st = old_plate_beside_a_younger_one(&mesh, 200.0);
        let speed = cm_per_yr_to_rad_per_myr(5.0, params.radius_km);
        st.plates[0].w = [speed, 0.0, 0.0];
        let running = SubductionZone {
            slab_km: 900.0,
            seen_myr: st.time_myr,
            beneath_ocean: true,
            turned_myr: f64::NEG_INFINITY,
        };
        st.subduction_zones.insert((1, 0), running);
        let sinking = |st: &SimState| -> Vec<u16> {
            let kind = classify_boundaries(&mesh, st, params.radius_km).kind;
            (0..=1)
                .filter(|&p| {
                    (0..mesh.len())
                        .any(|c| st.plate[c] == p && kind[c] == Boundary::Subduction as u8)
                })
                .collect()
        };
        assert_eq!(sinking(&st), [0]);
        st.boundary = classify_boundaries(&mesh, &st, params.radius_km).kind;

        let start = first_trench(&mesh, &mut st, &params, Key::from_seed("reversal"), 2000.0)
            .expect("the older plate starts to sink");

        assert_eq!(start.plates, (0, 1));
        assert_eq!(st.alive_plates(), 2);
        assert_eq!(sinking(&st), [1]);
        assert!(!st.subduction_zones[&(1, 0)].beneath_ocean);
        let reversed = st.subduction_zones[&(0, 1)];
        assert!(reversed.beneath_ocean && reversed.slab_km < 1.0);
    }

    #[test]
    fn a_trench_turns_only_if_the_plate_that_would_sink_is_mostly_the_older_one() {
        let mesh = draft_mesh();
        let radius_km = params_with_step(2.0).radius_km;
        for (old_share, turns) in [(0.2, false), (0.8, true)] {
            let mut st = two_plate_ocean(&mesh, 0.0, 0.0);
            for c in 0..mesh.len() {
                let [x, y, _] = mesh.points[c];
                let along = math::atan2(y, x).abs() / math::PI;
                st.age[c] = match st.plate[c] {
                    0 if along < old_share => 200.0,
                    0 => 20.0,
                    _ => 60.0,
                };
            }
            st.boundary = vec![Boundary::None as u8; mesh.len()];
            st.subduction_zones.clear();
            let starts_on_the_boundary = |st: &SimState| {
                let sites = st.initiation_sites(&mesh, radius_km);
                sites
                    .iter()
                    .any(|&(c, toward, _)| st.plate[c] != st.plate[toward])
            };
            assert!(starts_on_the_boundary(&st));
            st.start_trench(0, 1);
            st.time_myr += TRENCH_MEMORY_MYR;
            assert_eq!(starts_on_the_boundary(&st), turns, "{old_share}");
        }
    }

    #[test]
    fn a_trench_that_turns_a_second_time_keeps_its_direction_for_as_long() {
        let mesh = draft_mesh();
        let radius_km = params_with_step(2.0).radius_km;
        let mut st = old_plate_beside_a_younger_one(&mesh, 200.0);
        for (time_myr, over, sub) in [(0.0, 1, 0), (20.0, 0, 1), (40.0, 1, 0)] {
            st.time_myr = time_myr;
            st.start_trench(over, sub);
        }
        for (time_myr, may_turn) in [(49.0, false), (50.0, true)] {
            st.time_myr = time_myr;
            let sites = st.initiation_sites(&mesh, radius_km);
            assert_eq!(!sites.is_empty(), may_turn, "after {time_myr} Myr");
        }
    }

    #[test]
    fn a_trench_that_joins_another_in_a_merge_stays_protected_from_turning_back() {
        let mesh = draft_mesh();
        for (kept_myr, joining_myr) in [(0.0, 30.0), (30.0, 0.0)] {
            let mut st = two_plate_ocean(&mesh, 0.0, 5.0);
            st.plates[2].alive = true;
            st.subduction_zones.clear();
            for (over, turned_myr) in [(0, kept_myr), (2, joining_myr)] {
                let zone = SubductionZone {
                    turned_myr,
                    ..slab(500.0)
                };
                st.subduction_zones.insert((over, 1), zone);
            }
            st.time_myr = 35.0;
            st.merge_plate(2, 0);
            assert!(st.turned_lately(0, 1), "{kept_myr} and {joining_myr}");
        }
    }

    #[test]
    fn a_trench_that_has_just_reversed_does_not_turn_back() {
        let mesh = draft_mesh();
        let radius_km = params_with_step(2.0).radius_km;
        let mut st = old_plate_beside_a_younger_one(&mesh, 200.0);
        assert!(!st.initiation_sites(&mesh, radius_km).is_empty());
        st.start_trench(1, 0);
        for (time_myr, may_turn) in [(0.0, false), (9.0, false), (10.0, true)] {
            st.time_myr = time_myr;
            let sites = st.initiation_sites(&mesh, radius_km);
            assert_eq!(!sites.is_empty(), may_turn, "after {time_myr} Myr");
        }
    }

    #[test]
    fn a_plate_split_from_another_keeps_its_trenches_protected_from_turning_back() {
        let mesh = draft_mesh();
        for parent in [0, 1] {
            let mut st = old_plate_beside_a_younger_one(&mesh, 200.0);
            st.time_myr = 100.0;
            st.start_trench(1, 0);
            let child = st.split_plate(parent);
            let (over, sinks) = if parent == 0 { (1, child) } else { (child, 0) };
            for (time_myr, protected) in [(109.0, true), (110.0, false)] {
                st.time_myr = time_myr;
                assert_eq!(
                    st.turned_lately(over, sinks),
                    protected,
                    "plate {parent} split, at {time_myr} Myr"
                );
            }
        }
    }

    #[test]
    fn a_continental_margin_keeps_its_trench_where_the_ocean_floor_sinks_the_other_way() {
        let mesh = draft_mesh();
        let params = params_with_step(2.0);
        let mut st = two_plate_ocean(&mesh, 0.0, 5.0);
        let (side, _) = convergence(&mesh, &st, &params);
        for c in 0..mesh.len() {
            if st.plate[c] == 0 && mesh.points[c][0] > 0.1 && mesh.points[c][1] * side > 0.0 {
                st.crust[c] = CrustType::Continental as u8;
                st.thick[c] = 38.0;
            }
        }
        st.step = 1;
        st.subduction_zones.clear();
        st.start_trench(1, 0);
        interact_for(&mesh, &mut st, &params, 20.0, |_| {});
        let (margin, ocean) = (st.subduction_zones[&(0, 1)], st.subduction_zones[&(1, 0)]);
        assert!(
            margin.slab_km > 400.0 && !margin.beneath_ocean,
            "{margin:?}"
        );
        assert!(ocean.slab_km > 400.0 && ocean.beneath_ocean, "{ocean:?}");
    }

    #[test]
    fn merging_plates_leave_one_sinking_direction_that_of_the_longer_slab() {
        let mesh = draft_mesh();
        for (first_km, second_km, stays) in [(900.0, 300.0, (0, 1)), (300.0, 900.0, (1, 0))] {
            let mut st = two_plate_ocean(&mesh, 0.0, 5.0);
            st.plates[2].alive = true;
            st.subduction_zones.clear();
            for (pair, slab_km) in [((0, 1), first_km), ((1, 2), second_km)] {
                let zone = SubductionZone {
                    slab_km,
                    seen_myr: 0.0,
                    beneath_ocean: true,
                    turned_myr: f64::NEG_INFINITY,
                };
                st.subduction_zones.insert(pair, zone);
            }
            st.merge_plate(2, 0);
            let directions: Vec<(u16, u16)> = st
                .subduction_zones
                .iter()
                .filter(|(_, zone)| zone.beneath_ocean)
                .map(|(&pair, _)| pair)
                .collect();
            assert_eq!(directions, [stays]);
            assert_eq!(st.subduction_zones.len(), 2);
        }
    }

    #[test]
    fn a_margin_trench_left_alone_on_its_boundary_sets_the_direction() {
        let mesh = draft_mesh();
        let params = params_with_step(2.0);
        let mut st = ocean_ocean_subduction(&mesh, 5.0);
        let zone = SubductionZone {
            slab_km: 500.0,
            seen_myr: 0.0,
            beneath_ocean: false,
            turned_myr: f64::NEG_INFINITY,
        };
        st.subduction_zones.clear();
        st.subduction_zones.insert((0, 1), zone);
        st.interact(&mesh, &params, Key::from_seed("alone"));
        assert!(st.subduction_zones[&(0, 1)].beneath_ocean);
    }

    #[test]
    fn a_trench_keeps_its_slab_through_a_pause_shorter_than_its_memory() {
        let mesh = draft_mesh();
        let params = params_with_step(2.0);
        let slab_after_pause = |pause_myr: f64| {
            let mut st = ocean_ocean_subduction(&mesh, 0.0);
            st.step = 1;
            st.subduction_zones.clear();
            st.subduction_zones.insert((0, 1), slab(500.0));
            st.time_myr = pause_myr;
            st.interact(&mesh, &params, Key::from_seed("pause"));
            st.subduction_zones.get(&(0, 1)).map(|zone| zone.slab_km)
        };
        assert_eq!(slab_after_pause(9.0), Some(500.0));
        assert_eq!(slab_after_pause(11.0), None);
    }

    /// Drives two ocean plates together for 20 Myr, with plate `older` carrying the older floor and
    /// plate `sinking` going down at a trench, or without a trench. Returns the share of the ground
    /// both plates claim that plate 1 covers.
    fn overlap_covered_by_plate_1(mesh: &SphereMesh, sinking: Option<u16>, older: u16) -> f64 {
        let mut st = two_plate_ocean(mesh, 0.0, 5.0);
        for c in 0..mesh.len() {
            st.age[c] = if st.plate[c] == older { 90.0 } else { 40.0 };
        }
        st.subduction_zones.clear();
        if let Some(sinking) = sinking {
            st.start_trench(1 - sinking, sinking);
        }
        st.resample();
        let (side, _) = convergence(mesh, &st, &params_with_step(2.0));
        let advanced_km = 5.0 * KM_PER_MYR_PER_CM_PER_YR * 20.0;
        for _ in 0..20 {
            st.advect(mesh, 1.0);
        }
        let reach = advanced_km / params_with_step(2.0).radius_km;
        let overrun: Vec<bool> = (0..mesh.len())
            .filter(|&c| mesh.points[c][1] * side > 0.9)
            .filter(|&c| (-reach + mesh.spacing..-mesh.spacing).contains(&mesh.points[c][2]))
            .map(|c| st.plate[c] == 1)
            .collect();
        overrun.iter().filter(|&&taken| taken).count() as f64 / overrun.len() as f64
    }

    #[test]
    fn a_trench_consumes_only_the_plate_that_sinks_whatever_the_floor_ages() {
        let mesh = draft_mesh();
        for (sinking, older) in [(0, 0), (0, 1), (1, 0), (1, 1)] {
            let share = overlap_covered_by_plate_1(&mesh, Some(sinking), older);
            let expected = f64::from(u8::from(sinking == 0));
            assert!(
                (share - expected).abs() < 0.05,
                "plate {sinking} sinks, plate {older} is older: plate 1 covers {share} of its path"
            );
        }
    }

    #[test]
    fn plates_that_meet_without_a_trench_consume_the_older_floor() {
        let mesh = draft_mesh();
        for older in [0, 1] {
            let share = overlap_covered_by_plate_1(&mesh, None, older);
            let expected = f64::from(u8::from(older == 0));
            assert!(
                (share - expected).abs() < 0.05,
                "plate {older} is older: plate 1 covers {share} of its path"
            );
        }
    }

    #[test]
    fn a_continent_stays_on_top_where_its_plate_sinks_beneath_ocean_floor() {
        let mesh = draft_mesh();
        for carrier in [0, 1] {
            let mut st = two_plate_ocean(&mesh, 0.0, 5.0);
            let (side, _) = convergence(&mesh, &st, &params_with_step(2.0));
            for c in 0..mesh.len() {
                let [_, y, z] = mesh.points[c];
                if st.plate[c] == carrier && y * side > 0.5 && z.abs() < 0.3 {
                    st.crust[c] = CrustType::Craton as u8;
                    st.thick[c] = CONT_THICKNESS;
                }
            }
            st.subduction_zones.clear();
            st.start_trench(1 - carrier, carrier);
            st.resample();
            let continent = |st: &SimState| -> f64 {
                (0..mesh.len())
                    .filter(|&c| is_cont(st.crust[c]))
                    .map(|c| mesh.area[c])
                    .sum()
            };
            let before = continent(&st);
            for _ in 0..20 {
                st.advect(&mesh, 1.0);
            }
            let kept = continent(&st) / before;
            assert!(
                (kept - 1.0).abs() < 0.03,
                "plate {carrier} keeps {kept} of its continent"
            );
        }
    }

    /// The slab of a trench that sinks beneath ocean floor and was last active at the start.
    fn slab(slab_km: f64) -> SubductionZone {
        SubductionZone {
            slab_km,
            seen_myr: 0.0,
            beneath_ocean: true,
            turned_myr: f64::NEG_INFINITY,
        }
    }

    /// `st` after one step of `interact` alone, with `slab_km` of slab down the trench where
    /// plate 1 sinks beneath plate 0.
    fn after_a_step_above_slab(mesh: &SphereMesh, mut st: SimState, slab_km: f64) -> SimState {
        st.step = 1;
        st.volc = vec![Volc::NONE; mesh.len()];
        st.subduction_zones.clear();
        st.subduction_zones.insert((0, 1), slab(slab_km));
        st.interact(mesh, &params_with_step(2.0), Key::from_seed("above-slab"));
        st
    }

    /// Slab lengths under a new, a half-mature and a mature arc, one step of convergence short.
    const SLABS_KM: [f64; 3] = [0.0, 215.0, 1000.0];

    fn assert_grows_with_maturity(amounts: [f64; 3]) {
        let [new, half, mature] = amounts;
        assert_eq!(new, 0.0, "a new arc is already active");
        assert!(
            (0.2..0.8).contains(&(half / mature)),
            "half-mature {half} against mature {mature}"
        );
    }

    #[test]
    fn arc_eruptions_grow_with_the_maturity_of_the_arc() {
        let mesh = draft_mesh();
        for on_land in [true, false] {
            assert_grows_with_maturity(SLABS_KM.map(|slab_km| {
                let st = if on_land {
                    continental_margin(&mesh, 38.0, 6.0, 0.0, |st, c| st.age[c] = 80.0)
                } else {
                    ocean_ocean_subduction(&mesh, 6.0)
                };
                after_a_step_above_slab(&mesh, st, slab_km)
                    .volc
                    .iter()
                    .filter(|volc| volc.source == volcanism::Source::Arc as u8)
                    .map(|volc| f64::from(volc.flux))
                    .sum()
            }));
        }
    }

    #[test]
    fn island_arcs_thicken_with_their_maturity() {
        let mesh = draft_mesh();
        let thickness_at = |closing_cm: f64, slab_km: f64| {
            after_a_step_above_slab(&mesh, ocean_ocean_subduction(&mesh, closing_cm), slab_km).thick
        };
        let at_rest = thickness_at(0.0, 0.0);
        assert_grows_with_maturity(
            SLABS_KM.map(|slab_km| band_growth(&mesh, &thickness_at(6.0, slab_km), &at_rest)),
        );
    }

    /// Volume by which `after` is thicker than `before` south of the equator, within 8° of it.
    fn band_growth(mesh: &SphereMesh, after: &[f32], before: &[f32]) -> f64 {
        (0..mesh.len())
            .filter(|&c| (-0.14..0.0).contains(&mesh.points[c][2]))
            .map(|c| f64::from(after[c] - before[c]) * mesh.area[c])
            .sum()
    }

    /// Splits `st` with a trench that starts on the equator and returns the plate that sinks.
    fn split_at_the_equator(mesh: &SphereMesh, st: &mut SimState) -> Option<PlateState> {
        let radius_km = params_with_step(2.0).radius_km;
        let (seed, toward, _) = *st
            .initiation_sites(mesh, radius_km)
            .iter()
            .max_by(|a, b| mesh.points[a.0][0].total_cmp(&mesh.points[b.0][0]))
            .expect("no weak zone on the equator");
        st.initiate_subduction(mesh, &params_with_step(2.0), seed, toward)
            .then(|| st.plates[st.plate[seed] as usize].clone())
    }

    #[test]
    fn a_plate_that_starts_to_sink_drops_the_rift_push_of_its_parent() {
        let mesh = draft_mesh();
        let mut st = fractured_basin(&mesh, 200.0);
        let radius_km = params_with_step(2.0).radius_km;
        st.plates[0].boost = [0.0, 0.0, cm_per_yr_to_rad_per_myr(4.0, radius_km)];
        let sinking = split_at_the_equator(&mesh, &mut st).unwrap();
        let push_cm = rad_per_myr_to_cm_per_yr(math::len(sinking.boost), radius_km);
        assert!((push_cm - 1.5).abs() < 0.01, "pushed at {push_cm} cm/yr");
    }

    #[test]
    fn a_sinking_plate_without_a_continent_starts_its_rifting_clock_anew() {
        let mesh = draft_mesh();
        let mut st = fractured_basin(&mesh, 200.0);
        st.time_myr = 300.0;
        st.plates[0].born_myr = 100.0;
        st.plates[0].rift_prior_myr = Some(40.0);
        let sinking = split_at_the_equator(&mesh, &mut st).unwrap();
        assert_eq!((sinking.born_myr, sinking.rift_prior_myr), (300.0, None));
    }

    #[test]
    fn no_trench_starts_that_would_leave_a_sliver_of_a_plate() {
        let mesh = draft_mesh();
        for (latitude, splits) in [(0.13, false), (0.05, true)] {
            let mut st = fractured_basin(&mesh, 200.0);
            for c in 0..mesh.len() {
                if !within(mesh.points[c], latitude, 0.0, 0.22) {
                    st.plate[c] = 1;
                    st.age[c] = 50.0;
                }
            }
            st.plates[1].alive = true;
            let before = st.plate.clone();
            assert_eq!(split_at_the_equator(&mesh, &mut st).is_some(), splits);
            assert_eq!(st.plate != before, splits);
        }
    }

    #[test]
    fn a_plate_splits_only_where_enough_old_floor_would_sink() {
        let mesh = draft_mesh();
        for (old_share, splits) in [(0.0, false), (0.003, false), (0.006, true)] {
            let mut st = fractured_basin(&mesh, 200.0);
            for c in 0..mesh.len() {
                let [x, _, z] = mesh.points[c];
                if z <= 0.0 {
                    st.age[c] = 90.0;
                } else if x < 1.0 - 4.0 * old_share {
                    st.age[c] = 140.0;
                }
            }
            assert_eq!(
                split_at_the_equator(&mesh, &mut st.clone()).is_some(),
                splits
            );
            for c in (0..mesh.len()).filter(|&c| mesh.points[c][2] > 0.9) {
                st.crust[c] = CrustType::Craton as u8;
                st.age[c] = 1000.0;
            }
            assert_eq!(split_at_the_equator(&mesh, &mut st).is_some(), splits);
        }
    }

    #[test]
    fn a_slab_passes_only_to_a_plate_above_the_same_sinking_plate() {
        let mesh = draft_mesh();
        let mut st = two_plate_ocean(&mesh, 0.0, 0.0);
        st.subduction_zones.clear();
        st.subduction_zones.insert((0, 1), slab(500.0));
        let (running, beside) = site_sinking_east(&mesh);
        let handed_to = |new_trench: (u16, u16)| {
            let mut pair = vec![None; mesh.len()];
            pair[running] = Some((0, 1));
            pair[beside] = Some(new_trench);
            st.slabs_changing_overriding_plate(&mesh, &pair)
        };
        assert_eq!(handed_to((2, 1)), BTreeMap::from([((2, 1), 500.0)]));
        assert_eq!(handed_to((0, 2)), BTreeMap::new());
        assert_eq!(handed_to((2, 3)), BTreeMap::new());
    }

    /// Mean of `per_trench` over a trench whose convergence rises from 0 to `closing_cm` and
    /// falls again along half a great circle, times that half circle's length (rad).
    fn along_trench(closing_cm: f64, per_trench: impl Fn(f64) -> f64) -> f64 {
        let samples = 1000;
        (0..samples)
            .map(|index| math::PI * (f64::from(index) + 0.5) / f64::from(samples))
            .map(|angle| per_trench(closing_cm * math::sin(angle)))
            .sum::<f64>()
            * math::PI
            / f64::from(samples)
    }

    #[test]
    fn a_fast_margin_grows_its_arc_with_the_square_root_of_convergence() {
        let mesh = draft_mesh();
        let growth = |closing_cm: f64| {
            let st = continental_margin(&mesh, 38.0, closing_cm, 0.0, |st, c| st.age[c] = 80.0);
            let before = st.ledger.flux[super::super::ledger::ARC];
            let after = after_a_step_above_slab(&mesh, st, 1000.0);
            after.ledger.flux[super::super::ledger::ARC] - before
        };
        let expected = |closing_cm: f64| {
            along_trench(closing_cm, |rate| {
                math::sqrt(rate) * math::smoothstep(1.5, 5.0, rate)
            })
        };
        let ratio = growth(14.0) / growth(6.0) / (expected(14.0) / expected(6.0));
        assert!((ratio - 1.0).abs() < 0.25, "{ratio}");
    }

    /// An ocean trench where plate 1 sinks beneath plate 0, with a continent on plate 1 along
    /// `share` of the closing half of their boundary. Returns the state and the ocean cells of
    /// plate 0 in front of the continent.
    fn continent_in_a_trench(mesh: &SphereMesh, share: f64) -> (SimState, Vec<usize>) {
        let mut st = ocean_ocean_subduction(mesh, 5.0);
        st.step = 1;
        st.volc = vec![Volc::NONE; mesh.len()];
        st.subduction_zones.clear();
        st.subduction_zones.insert((0, 1), slab(1000.0));
        let (side, _) = convergence(mesh, &st, &params_with_step(2.0));
        for c in 0..mesh.len() {
            let [x, y, _] = mesh.points[c];
            let from_middle = math::atan2(x.abs(), y * side) / (0.5 * math::PI);
            if st.plate[c] == 1 && from_middle < share {
                st.crust[c] = CrustType::Craton as u8;
                st.thick[c] = CONT_THICKNESS;
            }
        }
        let faces_a_continent = |c: usize| {
            mesh.neighbors(c)
                .iter()
                .any(|&nb| st.plate[nb as usize] == 1 && is_cont(st.crust[nb as usize]))
        };
        let front: Vec<usize> = (0..mesh.len())
            .filter(|&c| st.plate[c] == 0 && faces_a_continent(c))
            .collect();
        (st, front)
    }

    /// Whether most of `front` sinks after each step of `dt` in 20 Myr in which the plates do not
    /// move.
    fn sinking_after_steps(
        mesh: &SphereMesh,
        st: &mut SimState,
        front: &[usize],
        dt: f64,
    ) -> Vec<bool> {
        (0..(20.0 / dt) as usize)
            .map(|_| {
                st.track_jams(mesh, dt);
                let info = classify_boundaries(mesh, st, params_with_step(dt).radius_km);
                st.time_myr += dt;
                let sinks = |c: &&usize| info.kind[**c] == Boundary::Subduction as u8;
                2 * front.iter().filter(sinks).count() > front.len()
            })
            .collect()
    }

    #[test]
    fn a_continent_blocks_an_ocean_trench_for_four_myr_rounded_up_to_whole_steps() {
        let mesh = draft_mesh();
        for (dt, blocked_myr) in [(0.5, 4.0), (1.0, 4.0), (2.0, 4.0), (5.0, 5.0), (10.0, 10.0)] {
            let (mut st, front) = continent_in_a_trench(&mesh, 0.2);
            assert!(front.len() > 5);
            let sinks = sinking_after_steps(&mesh, &mut st, &front, dt);
            let blocked = sinks.iter().take_while(|&&sinks| !sinks).count();
            assert_eq!(blocked as f64 * dt, blocked_myr);
            assert!(sinks[blocked..].iter().all(|&sinks| sinks), "{sinks:?}");
        }
    }

    #[test]
    fn a_trench_turns_as_a_whole_only_where_continents_hold_most_of_it() {
        let mesh = draft_mesh();
        for (share, turns) in [(0.3, false), (0.7, true)] {
            let (mut st, front) = continent_in_a_trench(&mesh, share);
            sinking_after_steps(&mesh, &mut st, &front, 2.0);
            assert_eq!(st.ocean_trench_side(1, 0), Some(turns), "{share}");
        }
    }

    #[test]
    fn a_continent_that_arrives_after_the_clock_has_run_out_neither_blocks_nor_turns_the_trench() {
        let mesh = draft_mesh();
        let (mut st, first) = continent_in_a_trench(&mesh, 0.2);
        let (wider, wider_front) = continent_in_a_trench(&mesh, 0.7);
        sinking_after_steps(&mesh, &mut st, &first, 2.0);
        assert!(!st.is_jammed(0, 1));

        st.crust = wider.crust;
        st.thick = wider.thick;
        let late: Vec<usize> = wider_front
            .into_iter()
            .filter(|c| !first.contains(c))
            .collect();
        assert!(late.len() > first.len());
        let sinks = sinking_after_steps(&mesh, &mut st, &late, 2.0);
        assert!(sinks.iter().all(|&sinks| sinks), "{sinks:?}");
        assert_eq!(st.ocean_trench_side(1, 0), Some(false));
    }

    #[test]
    fn a_margin_with_a_trench_of_its_own_does_not_jam() {
        let mesh = draft_mesh();
        let (mut st, front) = continent_in_a_trench(&mesh, 0.2);
        let own = SubductionZone {
            beneath_ocean: false,
            ..slab(1000.0)
        };
        st.subduction_zones.insert((1, 0), own);
        let sinks = sinking_after_steps(&mesh, &mut st, &front, 2.0);
        assert!(sinks.iter().all(|&sinks| sinks), "{sinks:?}");
    }

    #[test]
    fn a_continent_that_leaves_its_trench_starts_the_next_jam_anew() {
        let mesh = draft_mesh();
        let (mut st, _) = continent_in_a_trench(&mesh, 0.2);
        st.track_jams(&mesh, 2.0);
        st.track_jams(&mesh, 2.0);
        assert_eq!(st.jams[&(0, 1)], 2.0);
        st.inherit_subduction_zones(1, 2);
        assert_eq!(st.jams[&(0, 2)], 2.0);
        let crust = std::mem::replace(&mut st.crust, vec![CrustType::Oceanic as u8; mesh.len()]);
        st.track_jams(&mesh, 2.0);
        assert!(st.jams.is_empty());
        st.crust = crust;
        st.track_jams(&mesh, 2.0);
        assert!(st.is_jammed(0, 1));
    }

    #[test]
    fn a_continent_stuck_in_a_trench_resists_like_a_collision() {
        let mesh = draft_mesh();
        let (mut st, _) = continent_in_a_trench(&mesh, 0.2);
        let stuck = |st: &SimState| {
            (0..mesh.len())
                .filter(|&c| st.sticks_in_a_trench(&mesh, c))
                .count()
        };
        assert_eq!(stuck(&st), 0);
        st.track_jams(&mesh, 2.0);
        assert!(stuck(&st) > 5);
        let sutured = |st: &SimState| st.ledger.flux[super::super::ledger::SUTURE];
        let mut free = st.clone();
        free.jams.insert((0, 1), JAM_MYR);
        for state in [&mut st, &mut free] {
            state.interact(&mesh, &params_with_step(2.0), Key::from_seed("stuck"));
        }
        assert!(sutured(&st) > 0.0);
        assert_eq!(sutured(&free), 0.0);
    }

    #[test]
    fn a_continent_stuck_in_a_trench_slows_its_plate() {
        let mesh = draft_mesh();
        let (mut stuck, _) = continent_in_a_trench(&mesh, 0.2);
        let params = params_with_step(2.0);
        stuck.track_jams(&mesh, params.dt);
        stuck.boundary = classify_boundaries(&mesh, &stuck, params.radius_km).kind;
        let mut free = stuck.clone();
        free.jams.insert((0, 1), JAM_MYR);
        let toward_trench = stuck.plates[1].w;
        let speed_after = |st: &mut SimState| {
            st.update_kinematics(&mesh, &params, Key::from_seed("stuck"));
            math::dot(st.plates[1].w, math::normalize(toward_trench))
        };
        let (stuck, free) = (speed_after(&mut stuck), speed_after(&mut free));
        assert!(stuck < free, "{stuck} against {free}");
    }

    #[test]
    fn a_new_plate_starts_without_the_jams_of_the_plate_whose_number_it_takes() {
        let mesh = draft_mesh();
        let mut st = two_plate_ocean(&mesh, 0.0, 5.0);
        st.plates[2].alive = false;
        st.jams = [((0, 1), 1.0), ((0, 2), 2.0), ((2, 1), 3.0)].into();
        assert_eq!(st.new_plate([0.0; 3], [0.0; 3], [0.0; 3]), 2);
        assert_eq!(st.jams, [((0, 1), 1.0)].into());
    }

    #[test]
    fn a_merged_plate_keeps_the_longest_jam_on_its_boundary() {
        let mesh = draft_mesh();
        let mut st = two_plate_ocean(&mesh, 0.0, 5.0);
        st.jams = [((0, 1), 1.0), ((0, 2), 2.0), ((2, 1), 3.0), ((1, 2), 0.5)].into();
        st.merge_plate(2, 0);
        assert_eq!(st.jams, [((0, 1), 3.0), ((1, 0), 0.5)].into());
    }

    #[test]
    fn motion_along_a_trench_does_not_shorten_the_overriding_plate() {
        let mesh = draft_mesh();
        let radius_km = params_with_step(2.0).radius_km;
        let shortening_when_slipping = || {
            let mut st = continental_margin(&mesh, 38.0, 0.0, 0.0, |st, c| st.age[c] = 60.0);
            st.plates[0].w = [0.0, 0.0, cm_per_yr_to_rad_per_myr(5.0, radius_km)];
            let trenches: Vec<f64> = (0..mesh.len())
                .filter(|&c| st.plate[c] == 0)
                .filter_map(|c| st.trench_kinematics(&mesh, c, radius_km))
                .map(|trench| trench.shortening_cm)
                .collect();
            trenches.iter().sum::<f64>() / trenches.len() as f64
        };
        let still = TrenchMotion::of(0.0, 0.0, 60.0).shortening_cm;
        let along = shortening_when_slipping();
        assert!((along - still).abs() < 0.1, "{along} against {still}");
    }

    /// Volume (km³ per Myr) by which one step thickens the crust behind the arc of a plate that
    /// moves toward its trench at `advance_cm`, while floor of `slab_age` Myr moves in at
    /// `closing_cm`, and the volume that the trench's own shortening rate beyond the yield would
    /// add where the slab is not flat.
    fn retroarc_volume(closing_cm: f64, advance_cm: f64, slab_age: f32) -> (f64, f64) {
        const THICK_KM: f32 = 38.0;
        let mesh = draft_mesh();
        let params = params_with_step(2.0);
        let mut st = continental_margin(&mesh, THICK_KM, closing_cm, advance_cm, |st, c| {
            st.age[c] = slab_age;
        });
        for c in 0..mesh.len() {
            if st.plate[c] == 0 {
                st.crust[c] = CrustType::Orogen as u8;
            }
        }
        let before = st.ledger.flux[super::super::ledger::RETROARC];
        let after = after_a_step_above_slab(&mesh, st, 1000.0);
        let added = after.ledger.flux[super::super::ledger::RETROARC] - before;
        let whole = closing_cm + advance_cm;
        let expected = along_trench(whole, |rate| {
            let along = rate / whole;
            let motion = TrenchMotion::of(closing_cm * along, advance_cm * along, slab_age);
            let beyond = (motion.shortening_cm - UPPER_PLATE_YIELD_CM).max(0.0);
            let [flat_from, flat_at] = FLAT_SLAB_SHORTENING_CM;
            let steep = 1.0
                - math::smoothstep(FLAT_SLAB_AGE_MYR, FLAT_SLAB_FULL_AGE_MYR, slab_age.into())
                    * math::smoothstep(flat_from, flat_at, motion.shortening_cm)
                    * math::smoothstep(2.0, 6.0, rate);
            steep * beyond * KM_PER_MYR_PER_CM_PER_YR * f64::from(THICK_KM)
        });
        (added * params.radius_km / params.dt, expected)
    }

    /// The outermost ring (cells from the trench) of the retroarc belt on [`draft_mesh`].
    const RETROARC_HOPS: u8 = 7;

    /// Shortening on [`draft_mesh`] of cells `hop` from a trench, on a planet of Earth's radius.
    fn strain_on_earth(
        st: &SimState,
        mesh: &SphereMesh,
        hop: &[u8],
        shortening: &[Option<f32>],
    ) -> Vec<f32> {
        let shares = retroarc_shares(mesh.spacing * EARTH_RADIUS_KM);
        st.retroarc_strain(mesh, hop, shortening, &shares)
    }

    #[test]
    fn a_retroarc_belt_is_as_wide_on_any_planet() {
        let mesh = draft_mesh();
        let on_earth = retroarc_shares(mesh.spacing * EARTH_RADIUS_KM);
        assert_eq!(on_earth, [0.0, 0.0, 0.0, 0.04, 0.20, 0.32, 0.28, 0.16]);
        let middle_and_width = |radius_earths: f64| {
            let cell_km = mesh.spacing * radius_earths * EARTH_RADIUS_KM;
            let shares = retroarc_shares(cell_km);
            assert!((shares.iter().sum::<f32>() - 1.0).abs() < 1e-5);
            let mean = |of: &dyn Fn(f64) -> f64| {
                let rings = shares.iter().enumerate();
                rings
                    .map(|(ring, &share)| of(ring as f64 * cell_km) * f64::from(share))
                    .sum::<f64>()
            };
            let middle = mean(&|distance| distance);
            let within_cells = cell_km * cell_km / 12.0;
            let between_cells = mean(&|distance| (distance - middle) * (distance - middle));
            (middle, math::sqrt(between_cells + within_cells))
        };
        let (middle, width) = middle_and_width(1.0);
        for radius_earths in [0.3, 0.5, 2.0] {
            let other = middle_and_width(radius_earths);
            assert!((other.0 / middle - 1.0).abs() < 0.01, "{other:?}");
            let coarse_cells = radius_earths > 1.0;
            assert!(coarse_cells || (other.1 / width - 1.0).abs() < 0.03);
        }
    }

    #[test]
    fn a_retroarc_takes_up_all_its_shortening_on_any_planet() {
        const PARTLY_FLAT_MYR: f32 = 10.0;
        let mesh = draft_mesh();
        let volume_per_km = |radius_earths: f64, slab_age: f32| {
            let mut config = crate::config::WorldConfig::default();
            config.planet.radius_earths = radius_earths;
            config.planet.gravity_override = Some(crate::config::PlanetConfig::default().gravity());
            let params = SimParams {
                dt: 2.0,
                ..SimParams::from_config(&config)
            };
            let mut st = continental_margin(&mesh, 38.0, 6.0, 6.0, |st, c| st.age[c] = slab_age);
            for c in 0..mesh.len() {
                if st.plate[c] == 0 {
                    st.crust[c] = CrustType::Orogen as u8;
                }
            }
            for plate in &mut st.plates {
                plate.w = math::scale(plate.w, 1.0 / radius_earths);
            }
            let before = st.ledger.flux;
            st.interact(&mesh, &params, Key::from_seed("slab"));
            let added = |flux: usize| (st.ledger.flux[flux] - before[flux]) * radius_earths;
            let flat_slab = added(super::super::ledger::FLAT_SLAB);
            assert_eq!(flat_slab > 0.0, slab_age == PARTLY_FLAT_MYR, "{flat_slab}");
            added(super::super::ledger::RETROARC)
        };
        for slab_age in [60.0, PARTLY_FLAT_MYR] {
            let earth = volume_per_km(1.0, slab_age);
            for radius_earths in [0.3, 0.5, 2.0] {
                let ratio = volume_per_km(radius_earths, slab_age) / earth;
                assert!(
                    (0.8..1.25).contains(&ratio),
                    "{ratio} at {radius_earths} above a slab of {slab_age} Myr"
                );
            }
        }
    }

    /// A belt of weak crust on plate 0, `thick_km(hop)` thick at each distance (cells) from the
    /// trench along the equator, with those distances.
    fn belt_behind_a_trench(
        mesh: &SphereMesh,
        thick_km: impl Fn(u8) -> f32,
    ) -> (SimState, Vec<u8>) {
        let mut st = continental_margin(mesh, 38.0, 0.0, 0.0, |_, _| {});
        let mut hop = vec![u8::MAX; mesh.len()];
        let beside = |c: usize, inside: &dyn Fn(usize) -> bool| {
            mesh.neighbors(c).iter().any(|&nb| inside(nb as usize))
        };
        for distance in 0..=RETROARC_HOPS + 2 {
            let ring: Vec<usize> = (0..mesh.len())
                .filter(|&c| st.plate[c] == 0 && hop[c] == u8::MAX)
                .filter(|&c| match distance {
                    0 => beside(c, &|nb| st.plate[nb] == 1),
                    _ => beside(c, &|nb| hop[nb] == distance - 1),
                })
                .collect();
            for c in ring {
                hop[c] = distance;
                st.crust[c] = CrustType::Orogen as u8;
                st.thick[c] = thick_km(distance);
            }
        }
        (st, hop)
    }

    #[test]
    fn a_plateau_passes_its_shortening_on_to_thinner_crust_inland() {
        let mesh = draft_mesh();
        let shortening = vec![Some(0.1); mesh.len()];
        let shortened = |thick_km: &dyn Fn(u8) -> f32| {
            let (st, hop) = belt_behind_a_trench(&mesh, thick_km);
            let strain = strain_on_earth(&st, &mesh, &hop, &shortening);
            let mut by_hop = [0.0; 10];
            for c in (0..mesh.len()).filter(|&c| hop[c] < 10) {
                by_hop[usize::from(hop[c])] += f64::from(strain[c]) * mesh.area[c];
            }
            by_hop
        };
        let total = |by_hop: [f64; 10]| by_hop.iter().sum::<f64>();
        let plain = shortened(&|_| 40.0);
        let plateau = shortened(&|hop| {
            if (3..=5).contains(&hop) {
                COLLAPSE_KM
            } else {
                40.0
            }
        });
        assert_eq!(plateau[3..=5], [0.0; 3]);
        assert!(plateau[6] > plain[6] + plain[3..=5].iter().sum::<f64>() * 0.95);
        assert!((total(plateau) / total(plain) - 1.0).abs() < 1e-5);
        assert!((plateau[7] / plain[7] - 1.0).abs() < 0.1);
        assert_eq!(plain[8..], [0.0; 2]);
        assert_eq!(total(shortened(&|_| COLLAPSE_KM)), 0.0);
        assert_eq!(total(shortened(&|_| COLLAPSE_KM + 5.0)), 0.0);
        let edge = shortened(&|hop| {
            if hop == RETROARC_HOPS {
                COLLAPSE_KM
            } else {
                40.0
            }
        });
        assert!((total(edge) - (total(plain) - plain[7])).abs() < 1e-6);
    }

    #[test]
    fn shortening_fills_a_column_up_to_the_height_of_a_plateau_and_no_further() {
        let mesh = draft_mesh();
        let (st, hop) = belt_behind_a_trench(&mesh, |_| COLLAPSE_KM - 0.5);
        let strain = strain_on_earth(&st, &mesh, &hop, &vec![Some(1.0); mesh.len()]);
        for c in (0..mesh.len()).filter(|&c| (3..=RETROARC_HOPS).contains(&hop[c])) {
            let filled = st.thick[c] * (1.0 + strain[c]);
            assert!((filled - COLLAPSE_KM).abs() < 1e-3, "{filled}");
        }
    }

    #[test]
    fn shortening_does_not_depend_on_the_order_of_the_cells() {
        let mesh = draft_mesh();
        let (st, hop) = belt_behind_a_trench(&mesh, |hop| if hop < 5 { 64.5 } else { 40.0 });
        let shortening = vec![Some(0.1); mesh.len()];
        let strain = strain_on_earth(&st, &mesh, &hop, &shortening);
        let last = mesh.len() - 1;
        let mut reversed = mesh.clone();
        reversed.points.reverse();
        reversed.area.reverse();
        reversed.off = vec![0];
        reversed.nbr.clear();
        for c in (0..mesh.len()).rev() {
            let neighbors = mesh.neighbors(c).iter().rev();
            reversed
                .nbr
                .extend(neighbors.map(|&nb| (last - nb as usize) as u32));
            reversed.off.push(reversed.nbr.len() as u32);
        }
        let mut turned = st.clone();
        turned.plate.reverse();
        turned.crust.reverse();
        turned.thick.reverse();
        let hop: Vec<u8> = hop.into_iter().rev().collect();
        let other = strain_on_earth(&turned, &reversed, &hop, &shortening);
        let below_the_cap = |c: &usize| hop[last - c] == 5 && strain[*c] > 0.0;
        assert!((0..mesh.len()).filter(below_the_cap).count() > 20);
        for c in 0..mesh.len() {
            assert!((strain[c] - other[last - c]).abs() < 1e-6);
        }
    }

    #[test]
    fn shortening_does_not_pass_to_another_plate() {
        let mesh = draft_mesh();
        let (mut st, hop) = belt_behind_a_trench(&mesh, |hop| if hop < 4 { 65.0 } else { 40.0 });
        let mut shortening = vec![Some(0.1); mesh.len()];
        for c in (0..mesh.len()).filter(|&c| (4..=RETROARC_HOPS).contains(&hop[c])) {
            if mesh.points[c][0] > 0.0 {
                st.plate[c] = 2;
                shortening[c] = Some(0.0);
            }
        }
        let strain = strain_on_earth(&st, &mesh, &hop, &shortening);
        let most_on = |plate: u16| {
            (0..mesh.len())
                .filter(|&c| st.plate[c] == plate)
                .map(|c| strain[c])
                .fold(0.0, f32::max)
        };
        assert!(most_on(0) > 0.0);
        assert_eq!(most_on(2), 0.0);
    }

    #[test]
    fn a_craton_takes_little_of_the_shortening_that_a_plateau_passes_on() {
        let mesh = draft_mesh();
        let shortened = |crust: CrustType| {
            let (mut st, hop) =
                belt_behind_a_trench(&mesh, |hop| if hop < 6 { 65.0 } else { 40.0 });
            let ring = |c: &usize| hop[*c] == 6;
            for c in (0..mesh.len()).filter(ring) {
                st.crust[c] = crust as u8;
            }
            let strain = strain_on_earth(&st, &mesh, &hop, &vec![Some(0.1); mesh.len()]);
            (0..mesh.len()).filter(ring).map(|c| strain[c]).sum::<f32>()
        };
        let ratio = shortened(CrustType::Craton) / shortened(CrustType::Orogen);
        assert!((ratio / CRATON_WEAKNESS - 1.0).abs() < 0.01, "{ratio}");
    }

    #[test]
    fn a_plateau_grows_alike_at_short_and_long_steps() {
        let mesh = draft_mesh();
        let grown = |dt: f64| {
            let (mut st, hop) =
                belt_behind_a_trench(&mesh, |hop| 66.0 - 3.0 * f32::from(hop - hop.min(3)));
            let shortening = vec![Some(0.02 * dt as f32); mesh.len()];
            for _ in 0..(40.0 / dt) as usize {
                let strain = strain_on_earth(&st, &mesh, &hop, &shortening);
                for c in 0..mesh.len() {
                    st.thick[c] *= 1.0 + strain[c];
                }
            }
            (3..=RETROARC_HOPS)
                .map(|ring| {
                    let cells = (0..mesh.len()).filter(|&c| hop[c] == ring);
                    let (sum, count) = cells.fold((0.0, 0.0), |(sum, count), c| {
                        (sum + f64::from(st.thick[c]), count + 1.0)
                    });
                    sum / count
                })
                .collect::<Vec<f64>>()
        };
        let (short, long) = (grown(1.0), grown(5.0));
        assert!(short[4] > 56.0, "{short:?}");
        for (short, long) in short.iter().zip(&long) {
            assert!((short / long - 1.0).abs() < 0.01, "{short} against {long}");
        }
    }

    #[test]
    fn an_advancing_plate_shortens_its_retroarc_at_the_rate_of_its_trench() {
        for (closing_cm, advance_cm) in [(6.0, 3.0), (6.0, 6.0)] {
            let (added, expected) = retroarc_volume(closing_cm, advance_cm, 60.0);
            assert!(
                (0.75..1.25).contains(&(added / expected)),
                "{closing_cm} and {advance_cm} cm/yr: {added} against {expected}"
            );
        }
    }

    #[test]
    fn a_partly_flat_slab_takes_its_share_of_the_shortening_from_the_retroarc() {
        let (added, expected) = retroarc_volume(6.0, 6.0, 9.0);
        assert!(
            (0.75..1.25).contains(&(added / expected)),
            "{added} against {expected}"
        );
    }

    /// A continent `STRETCHED_KM` thick before and after one step in which it moves away from its
    /// trench at `retreat_cm`, while floor of `slab_age` Myr moves in at `closing_cm`.
    fn retreating_margin(
        mesh: &SphereMesh,
        closing_cm: f64,
        retreat_cm: f64,
        slab_age: f32,
    ) -> (SimState, SimState) {
        let mut before =
            continental_margin(mesh, STRETCHED_KM, closing_cm, -retreat_cm, |st, c| {
                st.age[c] = slab_age
            });
        for c in 0..mesh.len() {
            if before.plate[c] == 0 {
                before.crust[c] = CrustType::Continental as u8;
            }
        }
        let after = after_a_step_above_slab(mesh, before.clone(), 1000.0);
        (before, after)
    }

    const STRETCHED_KM: f32 = 38.0;

    #[test]
    fn a_retreating_plate_stretches_behind_its_arc_at_the_rate_of_its_trench() {
        let mesh = draft_mesh();
        let params = params_with_step(2.0);
        for (closing_cm, retreat_cm) in [(8.0, 5.0), (4.0, 2.0)] {
            let (before, after) = retreating_margin(&mesh, closing_cm, retreat_cm, 60.0);
            let thinned: f64 = (0..mesh.len())
                .filter(|&c| after.backarc[c] > 0.0)
                .map(|c| f64::from(before.thick[c] - after.thick[c]) * mesh.area[c])
                .sum();
            let thinned_km3_per_myr = thinned * params.radius_km / params.dt;
            let whole = closing_cm - retreat_cm;
            let expected = along_trench(whole, |rate| {
                let along = rate / whole;
                let motion = TrenchMotion::of(closing_cm * along, -retreat_cm * along, 60.0);
                let beyond = (-motion.shortening_cm - UPPER_PLATE_YIELD_CM).max(0.0);
                beyond * KM_PER_MYR_PER_CM_PER_YR * f64::from(STRETCHED_KM)
            });
            assert!(
                (0.75..1.25).contains(&(thinned_km3_per_myr / expected)),
                "{closing_cm} and {retreat_cm} cm/yr: {thinned_km3_per_myr} against {expected}"
            );
        }
    }

    #[test]
    fn a_plate_that_retreats_slower_than_the_yield_does_not_stretch() {
        let mesh = draft_mesh();
        let motion = TrenchMotion::of(4.0, -2.5, 2.0);
        assert!((-UPPER_PLATE_YIELD_CM..-0.4).contains(&motion.shortening_cm));
        let (_, after) = retreating_margin(&mesh, 4.0, 2.5, 2.0);
        assert!(after.ledger.trench_area > 0.0);
        assert_eq!(after.ledger.extending_area, 0.0);
        assert!(after.backarc.iter().all(|&rate| rate == 0.0));
    }

    #[test]
    fn a_plate_shortens_only_beyond_the_strength_it_shares_with_back_arcs() {
        let shortening = |advance_cm| TrenchMotion::of(4.0, advance_cm, 60.0).shortening_cm;
        assert!(shortening(1.0) > 0.0 && shortening(1.0) < UPPER_PLATE_YIELD_CM);
        assert_eq!(retroarc_volume(4.0, 1.0, 60.0).0, 0.0);
        assert!(retroarc_volume(4.0, 2.5, 60.0).0 > 0.0);
    }

    #[test]
    fn severed_pieces_the_size_of_nazca_become_plates_and_their_crumbs_follow() {
        let mesh = draft_mesh();
        let params = params_with_step(2.0);
        let share_south_of = |z: f64| (1.0 + z) / 2.0;
        let (nazca, crumb) = (-0.94, 0.99);
        assert!((share_south_of(nazca) - 0.03).abs() < 1e-9);
        let mut st = two_plate_ocean(&mesh, 0.0, 0.0);
        for c in 0..mesh.len() {
            let north = mesh.points[c][2];
            st.plate[c] = u16::from((nazca..0.0).contains(&north) || (0.9..crumb).contains(&north));
        }
        st.target_plates = 1;
        st.age.fill(50.0);
        st.resample();
        for step in 0..5 {
            assert_eq!(st.step, step);
            st.step(&mesh, &params, Key::from_seed("severed"));
        }
        let plate_at = |z: f64| st.plate[mesh.nearest([0.0, 0.0, z], None) as usize];
        let middle = st.plate[mesh.nearest([0.9, 0.0, 0.43], None) as usize];
        assert_ne!(
            plate_at(-1.0),
            middle,
            "the severed piece still moves along"
        );
        assert_ne!(
            plate_at(-1.0),
            st.plate[mesh.nearest([1.0, 0.0, -0.3], None) as usize]
        );
        assert_eq!(
            plate_at(1.0),
            st.plate[mesh.nearest([0.3, 0.0, 0.95], None) as usize],
            "a crumb stays a plate of its own"
        );
    }
}
