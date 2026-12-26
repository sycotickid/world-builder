//! Continental mass budget of a history (diagnostic only; nothing reads it back into the
//! simulation). Volumes are cumulative since the start of the timeline in metres ×
//! steradians (multiply by r² · 1e-3 for km³ at radius r km), summed in cell order so they
//! are deterministic. Sediment and eroded rock are true metres. Crust volumes and fluxes
//! (km·sr) are counted by load at the default gravity, like the crust itself (`units`).

use crate::mesh::SphereMesh;

use super::sim::SimState;
use super::{CrustType, is_cont};

/// Surface uplift rate (m/Myr) above which land counts as an active orogen (0.5 mm/yr).
pub const ACTIVE_UPLIFT: f32 = 500.0;

/// Cumulative continental mass budget (m·sr; `*_area` terms in sr·Myr).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Ledger {
    /// Crustal rock removed from continental crust by erosion and wave cutting.
    pub rock_eroded: f64,
    /// Sediment removed from continental crust.
    pub sed_eroded: f64,
    /// Sediment deposited on continental crust.
    pub sed_deposited: f64,
    /// Sediment deposited on oceanic crust (delivered off the continents).
    pub sed_to_ocean: f64,
    /// Crust added by the continental relaxation rule (km·sr).
    pub relax_added: f64,
    /// Crust removed by the continental relaxation rule (km·sr).
    pub relax_removed: f64,
    /// Buried sediment converted to crust (m of sediment).
    pub buried: f64,
    /// Column removed on land (rock + sediment + pile), and land area × time.
    pub land_removed: f64,
    pub land_area: f64,
    /// The same on craton land.
    pub craton_removed: f64,
    pub craton_area: f64,
    /// The same on land rising faster than [`ACTIVE_UPLIFT`].
    pub active_removed: f64,
    pub active_area: f64,
    /// Net change of continental crust volume (km·sr) by stage of the step: plate motion
    /// (overlap stacking, consumed and torn crust), convergent growth, the relaxation rule,
    /// area regulation, surface processes, crust loss at margins and roots, and plate
    /// events with resampling.
    pub stage: [f64; STAGES],
    /// Gross continental crust volume fluxes (km·sr, see [`FLUX_NAMES`]).
    pub flux: [f64; FLUXES],
    /// Area × time (sr·Myr) of ocean–continent subduction margins, and of those over a
    /// flat slab.
    pub margin_area: f64,
    pub flat_area: f64,
    /// Area × time (sr·Myr) of every non-collisional trench (overriding side), of those
    /// whose trench retreats from the overriding plate, and the sum of trench velocity ×
    /// area × time (cm/yr·sr·Myr, positive toward the overriding plate).
    pub trench_area: f64,
    pub retreat_area: f64,
    pub trench_velocity: f64,
    /// Area × time (sr·Myr) of trenches whose overriding plate extends, and of those whose
    /// overriding plate shortens.
    pub extending_area: f64,
    pub shortening_area: f64,
    /// Ocean floor made by back-arc spreading (sr) and continental crust stretched behind
    /// arcs (km·sr of thickness removed).
    pub backarc_floor: f64,
    pub backarc_thinned: f64,
}

/// Gross fluxes of [`Ledger::flux`]: thickening of continental crust at collision sutures
/// and in their far field, by arcs, by flat-slab shortening and by retroarc shortening
/// inland of ocean–continent margins; crust created and destroyed by area regulation;
/// crust removed by subduction erosion and by root foundering.
pub const FLUXES: usize = 9;
pub const FLUX_NAMES: [&str; FLUXES] = [
    "suture", "far", "arc", "flat", "accrete", "drown", "suberode", "founder", "retro",
];
pub const SUTURE: usize = 0;
pub const FAR_FIELD: usize = 1;
pub const ARC: usize = 2;
pub const FLAT_SLAB: usize = 3;
pub const ACCRETE: usize = 4;
pub const DROWN: usize = 5;
pub const SUBDUCTION_EROSION: usize = 6;
pub const FOUNDERING: usize = 7;
pub const RETROARC: usize = 8;

/// Stages of [`Ledger::stage`].
pub const STAGES: usize = 7;
pub const STAGE_NAMES: [&str; STAGES] = [
    "advect", "growth", "relax", "regular", "surface", "loss", "events",
];

/// Area-weighted continental crust volume of a state (km·sr).
pub fn cont_volume(mesh: &SphereMesh, crust: &[u8], thick: &[f32]) -> f64 {
    (0..mesh.len())
        .filter(|&c| is_cont(crust[c]))
        .map(|c| f64::from(thick[c]) * mesh.area[c])
        .sum()
}

/// Continental column statistics of one state.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Budget {
    pub ledger: Ledger,
    /// Continental crust area (sr).
    pub cont_area: f64,
    /// Area-weighted mean continental crust thickness (km).
    pub mean_thick_km: f64,
    /// Area-weighted mean sediment cover on continental crust (m).
    pub mean_sed_m: f64,
    /// Share of continental area with less than 100 m of sediment cover.
    pub bare_frac: f64,
}

impl Budget {
    pub fn of(mesh: &SphereMesh, st: &SimState) -> Self {
        let (mut a, mut th, mut sd, mut bare) = (0.0, 0.0, 0.0, 0.0);
        for c in 0..mesh.len() {
            if !is_cont(st.crust[c]) {
                continue;
            }
            let w = mesh.area[c];
            let sed = st.sed.get(c).copied().unwrap_or(0.0);
            a += w;
            th += f64::from(st.thick[c]) * w;
            sd += f64::from(sed) * w;
            if sed < 100.0 {
                bare += w;
            }
        }
        let k = 1.0 / a.max(1e-12);
        Self {
            ledger: st.ledger,
            cont_area: a,
            mean_thick_km: th * k,
            mean_sed_m: sd * k,
            bare_frac: bare * k,
        }
    }
}

/// Per-Myr rates between two budgets, in km³/Myr at radius `radius_km` (denudation in m/Myr).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rates {
    pub rock_eroded: f64,
    pub sed_eroded: f64,
    pub sed_deposited: f64,
    pub sed_to_ocean: f64,
    pub relax_added: f64,
    pub relax_removed: f64,
    pub buried: f64,
    pub land_denudation: f64,
    pub craton_denudation: f64,
    pub active_denudation: f64,
    /// Net continental crust volume change by stage (km³/Myr).
    pub stage: [f64; STAGES],
    /// Gross fluxes (km³/Myr).
    pub flux: [f64; FLUXES],
    /// Share of ocean–continent margin length over a flat slab.
    pub flat_share: f64,
    /// Share of trench length retreating from its overriding plate, the length-weighted mean
    /// trench velocity (cm/yr, positive toward the overriding plate), and the shares of
    /// trench length above an extending and a shortening overriding plate.
    pub retreat_share: f64,
    pub trench_velocity_cm: f64,
    pub extending_share: f64,
    pub shortening_share: f64,
    /// Back-arc ocean floor made (km²/yr) and continental crust thinned behind arcs
    /// (km³/Myr).
    pub backarc_floor: f64,
    pub backarc_thinned: f64,
}

impl Rates {
    pub fn between(a: &Ledger, b: &Ledger, myr: f64, radius_km: f64) -> Self {
        let km3 = radius_km * radius_km * 1e-3 / myr.max(1e-9);
        let rate = |removed: f64, area: f64| if area > 0.0 { removed / area } else { 0.0 };
        Self {
            rock_eroded: (b.rock_eroded - a.rock_eroded) * km3,
            sed_eroded: (b.sed_eroded - a.sed_eroded) * km3,
            sed_deposited: (b.sed_deposited - a.sed_deposited) * km3,
            sed_to_ocean: (b.sed_to_ocean - a.sed_to_ocean) * km3,
            relax_added: (b.relax_added - a.relax_added) * 1000.0 * km3,
            relax_removed: (b.relax_removed - a.relax_removed) * 1000.0 * km3,
            buried: (b.buried - a.buried) * km3,
            land_denudation: rate(b.land_removed - a.land_removed, b.land_area - a.land_area),
            craton_denudation: rate(
                b.craton_removed - a.craton_removed,
                b.craton_area - a.craton_area,
            ),
            active_denudation: rate(
                b.active_removed - a.active_removed,
                b.active_area - a.active_area,
            ),
            stage: std::array::from_fn(|i| (b.stage[i] - a.stage[i]) * 1000.0 * km3),
            flux: std::array::from_fn(|i| (b.flux[i] - a.flux[i]) * 1000.0 * km3),
            flat_share: rate(b.flat_area - a.flat_area, b.margin_area - a.margin_area),
            retreat_share: rate(
                b.retreat_area - a.retreat_area,
                b.trench_area - a.trench_area,
            ),
            trench_velocity_cm: rate(
                b.trench_velocity - a.trench_velocity,
                b.trench_area - a.trench_area,
            ),
            extending_share: rate(
                b.extending_area - a.extending_area,
                b.trench_area - a.trench_area,
            ),
            shortening_share: rate(
                b.shortening_area - a.shortening_area,
                b.trench_area - a.trench_area,
            ),
            backarc_floor: (b.backarc_floor - a.backarc_floor) * km3 * 1e-3,
            backarc_thinned: (b.backarc_thinned - a.backarc_thinned) * 1000.0 * km3,
        }
    }
}

/// Adds one parcel's surface-process exchange to `l` (`removed`/`deposited` m of column,
/// `rock` m of crustal rock among `removed`, `sed` m of sediment among it, `buried` m of
/// sediment turned to crust).
#[allow(clippy::too_many_arguments)]
pub(crate) fn record_surface(
    l: &mut Ledger,
    crust: u8,
    land: bool,
    uplift: f32,
    area: f64,
    dt: f64,
    removed: f32,
    rock: f32,
    sed: f32,
    deposited: f32,
    buried: f32,
) {
    l.buried += f64::from(buried) * area;
    if is_cont(crust) {
        l.rock_eroded += f64::from(rock) * area;
        l.sed_eroded += f64::from(sed) * area;
        l.sed_deposited += f64::from(deposited) * area;
    } else {
        l.sed_to_ocean += f64::from(deposited) * area;
    }
    if land {
        let r = f64::from(removed) * area;
        let at = area * dt;
        l.land_removed += r;
        l.land_area += at;
        if crust == CrustType::Craton as u8 {
            l.craton_removed += r;
            l.craton_area += at;
        }
        if uplift > ACTIVE_UPLIFT {
            l.active_removed += r;
            l.active_area += at;
        }
    }
}
