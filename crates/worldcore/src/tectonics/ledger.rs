//! Continental mass budget of a history (diagnostic only; nothing reads it back into the
//! simulation). Volumes are cumulative since the start of the timeline in metres ×
//! steradians (multiply by r² · 1e-3 for km³ at radius r km), summed in cell order so they
//! are deterministic.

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
