//! Deep-time surface evolution (SPEC §6.8b), run every history step on the Draft mesh.
//!
//! The surface of each crust parcel is its isostatic equilibrium (Airy isostasy of crust
//! thickness plus a lighter sediment layer), depressed regionally beside thick loads
//! (flexural foreland basins), and lifted or lowered by slowly drifting mantle swells and
//! hotspot plumes (dynamic topography). Erosion and deposition move mass between parcels:
//! * **Fluvial erosion:** stream-power law `E = K·A^m·S^n` (`m = 0.5`, `n = 2`), solved
//!   implicitly along a priority-flood drainage stack (Braun & Willett 2013), with `K` set by
//!   rock erodibility and a latitude/continentality precipitation proxy.
//! * **Hillslope diffusion** between land parcels.
//! * **Sediment routing:** eroded volume travels down the drainage network, filling closed
//!   depressions (intracratonic and foreland basins), dropping on low-gradient plains
//!   only up to their graded profile, and building shelves and continental rises where
//!   rivers reach the sea. What the shelf has no room for runs on downhill (`seabed`).
//! * **Wave planation:** the sea bevels coastal land toward sea level (fast on soft
//!   cover, slow on basement), so coasts retreat into low coastal plains.
//! * **Stratigraphy** (`strata`): each deposit is recorded by its environment (shale,
//!   dry-climate sand that cements into sandstone under burial, evaporite in dry closed
//!   basins); carbonate grows on warm shallow continental seas; flood basalt erupts over
//!   plumes under continents; exposed carbonate dissolves with rain and warmth (removed in
//!   solution). The top units set the cover's erodibility, so resistant caps over weak
//!   strata erode differentially.
//!
//! Eroded rock thins the crust (so the surface rebounds isostatically and old ranges wear
//! down slowly); deposits thicken a sediment layer that is advected with the parcel.
//! Sea level conserves ocean water volume (eustasy), within bounds around the configured
//! ocean fraction, so sediment and young ridges flood continental interiors at times.

use std::collections::BinaryHeap;

use rayon::prelude::*;

use crate::math::{self, Vec3};
use crate::mesh::SphereMesh;
use crate::rng::Key;

use super::seabed;
use super::sim::{SimParams, SimState, coast_hops, isostasy};
use super::strata::{Column, Lith};
use super::units::Units;
use super::volcanism::{self, Volc};
use super::{CrustType, DEFAULT_GRAVITY, is_cont};

/// Surface lift per metre of sediment (light sediment over mantle).
pub const SED_LIFT: f32 = 0.30;
/// Surface lift per metre of sediment on oceanic crust, which lies under water: the
/// column displaces water, not air, so it lifts the floor by (ρm − ρs)/(ρm − ρw) =
/// (3300 − 2310)/(3300 − 1030) ≈ 0.44.
pub const SED_LIFT_SUBMARINE: f32 = 0.44;
/// Surface lift per metre of crustal rock (matches `isostasy`).
pub const ROCK_LIFT: f32 = 0.15;
/// Pelagic rain on oceanic floor (m of sediment per Myr): red clay everywhere, plus
/// carbonate ooze above the carbonate compensation depth (blended between `CCD_TOP` and
/// `CCD_BOTTOM` m below sea level). Earth: clay ≈ 1 mm/kyr, ooze ≈ 10–50 m/Myr.
const PELAGIC_CLAY: f64 = 1.0;
const PELAGIC_OOZE: f64 = 9.0;
const CCD_TOP: f64 = 4200.0;
const CCD_BOTTOM: f64 = 4800.0;
/// E-folding time of the recent-uplift memory (Myr).
const RECENT_MYR: f64 = 20.0;
/// Fluvial erodibility in physical units (1/Myr) at erodibility 1, for the n = 2 stream
/// power law E [m/Myr] = K · k · √A [m²] · S². On the history mesh (spacing Δx) this is
/// E = F · k · √(A/ā) · d² / `DROP_REF` per step with F = K · `DROP_REF` / Δx [m], so the
/// same physical erosion holds at any planet radius. 7.25 gives F = 0.065 at Earth's
/// radius (0.05 before the R18 calibration).
const K_PHYS: f64 = 7.25;
/// Slope exponent n = 2: erosion per unit drop grows with the drop (≈ slope at the
/// history mesh's spacing), so steep ranges wear fast while plains and old, worn-down
/// belts linger.
const DROP_REF: f64 = 1000.0;
/// Hillslope diffusivity (m²/yr) standing in for landsliding at the history mesh scale;
/// the mesh diffusion per Myr is κ · 10⁶ / Δx² of the neighbour differences (0.006 at
/// Earth's radius).
const KAPPA_M2_PER_YR: f64 = 74.7128;
/// Depth (m) below which continental sediment cover starts to compact and cement into crust:
/// porosity is ≈ 37 % at 1 km and ≈ 12 % by ≈ 3 km (Sclater & Christie 1980), which the slow
/// conversion below spreads over. Compaction follows the pressure of the cover, so this is a
/// depth at the default gravity.
const BURIAL_DEPTH_M: f32 = 1000.0;
/// E-folding time (Myr) of the conversion of cover below `BURIAL_DEPTH_M` into crust.
const BURIAL_MYR: f64 = 150.0;
/// Mass of buried, compacted sediment per unit volume relative to crustal rock
/// (≈ 2500 / 2800 kg/m³): a metre of it becomes this many metres of crust.
const BURIED_ROCK: f32 = 0.893;
/// Crust (km) that erosion leaves: it cannot dig up the mantle.
const UNERODED_CRUST_KM: f32 = 1.0;
/// Graded slope of an alluvial plain (m/m): rivers aggrade no higher above their outlet.
const GRADE: f64 = 0.0002;
/// Wave planation of coastal land: share of its height above sea level cut per Myr at
/// erodibility 1 (soft cover); hard basement retreats ≈ 5× slower.
const WAVE: f64 = 0.08;
/// Share of a regional load deficit expressed as flexural depression.
const FLEX: f32 = 0.25;
/// Swell over fully blanketed mantle (m): ≈ 100 K of warming under a
/// supercontinent (Coltice et al. 2007) over a ≈ 150 km layer at α ≈ 3 × 10⁻⁵ K⁻¹.
const BLANKET_M: f64 = 450.0;
/// Time for the mantle under a stationary continent to warm (or cool once it leaves).
const BLANKET_MYR: f64 = 70.0;

/// Insulation target per cell: grows with depth into a continent, saturating ≈ 1600 km
/// from the sea, so only large continents (supercontinents) blanket the mantle fully.
fn blanket_target(st: &SimState, hops: &[u8], c: usize) -> f32 {
    if is_cont(st.crust[c]) {
        math::smoothstep(4.0, 15.0, f64::from(hops[c])) as f32
    } else {
        0.0
    }
}

/// Advances thermal blanketing by `dt`: relaxes toward the insulation target, then
/// spreads laterally (the warm mantle domes broadly, ≈ 1000 km).
fn update_blanket(st: &mut SimState, mesh: &SphereMesh, dt: f64) {
    let n = mesh.len();
    let hops = coast_hops(mesh, &st.crust);
    if st.blanket.len() != n {
        st.blanket = (0..n).map(|c| blanket_target(st, &hops, c)).collect();
    }
    let e = (1.0 - math::exp(-dt / BLANKET_MYR)) as f32;
    for c in 0..n {
        let t = blanket_target(st, &hops, c);
        st.blanket[c] += (t - st.blanket[c]) * e;
    }
    for _ in 0..3 {
        let b = &st.blanket;
        let next: Vec<f32> = (0..n)
            .into_par_iter()
            .map(|c| {
                let nb = mesh.neighbors(c);
                let m: f32 = nb.iter().map(|&j| b[j as usize]).sum::<f32>() / nb.len() as f32;
                0.5 * b[c] + 0.5 * m
            })
            .collect();
        st.blanket = next;
    }
}

/// Rock erodibility: 0.2 (old hard basement) … 0.6 (volcanic) … 1 (soft sediment cover),
/// for an all-shale cover (no stratigraphy).
pub fn erodibility(crust: u8, age: f32, sed: f32, exhum: f32) -> f32 {
    erodibility_layered(crust, age, sed, exhum, 1.0)
}

/// Rock erodibility with a layered cover whose own erodibility is `cover_k`
/// (`strata::Column::cover_k`: 1 for shale, ≈ 0.35–0.45 under a resistant cap).
pub fn erodibility_layered(crust: u8, age: f32, sed: f32, exhum: f32, cover_k: f32) -> f32 {
    let base = match CrustType::from_u8(crust) {
        CrustType::Craton => 0.2,
        CrustType::Continental => {
            0.28 + 0.14 * (1.0 - math::smoothstep(300.0, 1500.0, f64::from(age)) as f32)
        }
        CrustType::Orogen => 0.38,
        CrustType::Rift => 0.45,
        CrustType::VolcanicArc | CrustType::Oceanic => 0.6,
    };
    // Deeply exhumed crystalline cores are harder than the cover they shed.
    let base = if is_cont(crust) && crust != CrustType::VolcanicArc as u8 {
        base - 0.08 * math::smoothstep(3000.0, 15000.0, f64::from(exhum)) as f32
    } else {
        base
    };
    let cover = math::smoothstep(0.0, 1500.0, f64::from(sed)) as f32;
    base + (cover_k - base) * cover
}

/// Erodibility of a parcel including its volcanic pile: basalt flows and shields are
/// harder than the average volcanic arc (0.42), poorly welded tuff and ash much softer
/// (0.85). Sediment cover still blends on top.
/// The layered cover (erodibility `cover_k`, see [`erodibility_layered`]) still blends
/// on top.
pub fn erodibility_volc(crust: u8, age: f32, sed: f32, exhum: f32, cover_k: f32, v: &Volc) -> f32 {
    let rock = erodibility(crust, age, 0.0, exhum);
    let pile = math::smoothstep(0.0, 800.0, f64::from(v.pile)) as f32;
    let volc = 0.42 + 0.43 * volcanism::silicic_share(v);
    let base = rock + (volc - rock) * pile;
    let cover = math::smoothstep(0.0, 1500.0, f64::from(sed)) as f32;
    base + (cover_k - base) * cover
}

/// Erodibility of parcel `c` of a simulation state (volcanic pile and layered cover).
pub fn erodibility_of(st: &SimState, c: usize) -> f32 {
    let v = st.volc.get(c).copied().unwrap_or(Volc::NONE);
    let cover_k = st.strata.get(c).map_or(1.0, Column::cover_k);
    erodibility_volc(st.crust[c], st.age[c], st.sed[c], st.exhum[c], cover_k, &v)
}

/// `max(0, 1 − x²)²`: a cheap compact bell for blob-shaped fields (`x2` = x²).
#[inline]
fn bell(x2: f64) -> f64 {
    let t = (1.0 - x2).max(0.0);
    t * t
}

/// A mantle upwelling (+) or downwelling (−) under the moving plates.
struct Blob {
    center: Vec3,
    /// Angular radius, squared (chord² ≈ angle² for small angles).
    r2: f64,
    amp: f64,
}

/// Dynamic-topography sources at time `t`: twenty broad mantle swells (up to 1 km, plume
/// heads and superswells) and sags (to −0.9 km, over sinking slabs) that drift slowly in
/// the mantle frame and wax and wane over 150–400 Myr. Residual ocean depths peak at
/// ≈ ±1 km over ~10³ km (Hoggard et al. 2016).
fn blobs(seed: u64, t: f64) -> Vec<Blob> {
    let k = Key(seed);
    (0..20u64)
        .map(|i| {
            let p0 = math::normalize([k.signed(i, 1, 0), k.signed(i, 1, 1), k.signed(i, 1, 2)]);
            let axis = math::normalize([k.signed(i, 2, 0), k.signed(i, 2, 1), k.signed(i, 2, 2)]);
            let omega = (0.0015 + 0.0035 * k.unit(i, 3, 0)) * k.signed(i, 3, 1).signum();
            let r = 0.12 + 0.16 * k.unit(i, 4, 0);
            let period = 150.0 + 250.0 * k.unit(i, 5, 0);
            let phase = k.unit(i, 6, 0) * math::TAU;
            let u = k.unit(i, 7, 0);
            let cycle = 0.5 + 0.5 * math::sin(math::TAU * t / period + phase);
            let amp = if i % 5 < 4 {
                (400.0 + 600.0 * u) * (0.4 + 0.6 * cycle)
            } else {
                -(400.0 + 500.0 * u) * cycle
            };
            Blob {
                center: math::rotate(p0, axis, omega * t),
                r2: r * r,
                amp,
            }
        })
        .collect()
}

/// The sub-lithospheric mantle flow at one time: the swell and sag sources plus their
/// global mean, removed so the field neither lifts nor drowns the planet as a whole
/// (dynamic topography changes basin volume by < 100 m of sea level; Conrad & Husson 2009).
pub struct MantleField {
    blobs: Vec<Blob>,
    mean: f64,
}

impl MantleField {
    /// The field of timeline `dyn_seed` at time `t` (Myr).
    pub fn at(dyn_seed: u64, t: f64) -> Self {
        let blobs = blobs(dyn_seed, t);
        // A bell (1 − d²/r²)² in chord distance d covers π r²/3 of the unit sphere
        // exactly (a cap of chord d has area π d²), so its global mean is amp · r²/12.
        let mean = blobs.iter().map(|b| b.amp * b.r2 / 12.0).sum();
        Self { blobs, mean }
    }

    /// Mean-zero mantle swell (m) under a bare mantle at `p`, before
    /// the lithosphere filters it. Overlapping sources saturate at ±1 km, the largest
    /// residual depths measured on the ocean floor.
    pub fn swell(&self, p: Vec3) -> f64 {
        let mut v = -self.mean;
        for b in &self.blobs {
            // chord² = 2(1 − cos θ) ≈ θ².
            let d2 = 2.0 * (1.0 - math::dot(p, b.center));
            if d2 < b.r2 {
                v += b.amp * bell(d2 / b.r2);
            }
        }
        v.clamp(-SWELL_MAX_M, SWELL_MAX_M)
    }
}

/// Largest mantle swell or sag under a bare mantle (m).
const SWELL_MAX_M: f64 = 1000.0;

/// Share of the mantle swell a column expresses at the surface. Thick, cold continental
/// lithosphere filters the flow, while oceanic residual depth shows it in full. The continental
/// shares are chosen values: they allow 250–500 m of relief, more than the ≈ 100 m that
/// Molnar, England & Jones (2015) argue for.
fn swell_expression(crust: u8) -> f64 {
    match CrustType::from_u8(crust) {
        CrustType::Oceanic => 1.0,
        CrustType::Continental | CrustType::Rift | CrustType::VolcanicArc => 0.4,
        CrustType::Orogen => 0.5,
        CrustType::Craton => 0.25,
    }
}

/// Share of a hotspot swell a column expresses: plume heads lift continents too (the
/// Hoggar, Tibesti), less than an oceanic plate.
fn hotspot_expression(crust: u8) -> f64 {
    if is_cont(crust) { 0.6 } else { 1.0 }
}

/// Height of a hotspot swell (m) over a plume of present relative buoyancy
/// flux `flux` (`Plume::envelope`): ≈ 1 km for Hawaii, scaling weakly with flux (Crough
/// 1983; Sleep 1990), so the swell rises with a new plume and subsides as the plume wanes.
fn hotspot_height(flux: f64) -> f64 {
    (900.0 * math::cbrt(flux)).min(1500.0)
}

/// Hotspot swells (m) at `p`, for plumes given as (position, swell
/// height).
fn hotspot_swell(plumes: &[(Vec3, f64)], p: Vec3) -> f64 {
    const R2: f64 = 0.075 * 0.075;
    let mut v = 0.0;
    for &(h, height) in plumes {
        let d2 = 2.0 * (1.0 - math::dot(p, h));
        if d2 < R2 {
            v += height * bell(d2 / R2);
        }
    }
    v
}

/// Surface lift per metre of sediment on a parcel of crust type `crust`: chosen by crust type
/// (oceanic crust is submarine) rather than by sea level, because the equilibrium is computed
/// before this step's sea level is solved.
#[inline]
pub fn sediment_lift(crust: u8) -> f32 {
    if is_cont(crust) {
        SED_LIFT / DEFAULT_GRAVITY
    } else {
        SED_LIFT_SUBMARINE / DEFAULT_GRAVITY
    }
}

/// Non-isostatic relief per cell at time `t` (m): the mean-zero mantle
/// swell filtered by the lithosphere, hotspot swells and supercontinent blanketing.
pub fn dynamic_topography(st: &SimState, mesh: &SphereMesh, t: f64) -> Vec<f64> {
    let field = MantleField::at(st.dyn_seed, t);
    let hot: Vec<(Vec3, f64)> = volcanism::plumes(st, t)
        .into_iter()
        .map(|p| (p.pos_at(t), hotspot_height(p.envelope(t))))
        .filter(|&(_, height)| height > 0.0)
        .collect();
    (0..mesh.len())
        .into_par_iter()
        .map(|c| {
            let p = mesh.points[c];
            let crust = st.crust[c];
            // Convex in the insulation: the swell is a broad dome peaking over the
            // deepest interior rather than a uniform lift.
            let blanket = st
                .blanket
                .get(c)
                .map_or(0.0, |&b| BLANKET_M * f64::from(b) * f64::from(b));
            swell_expression(crust) * field.swell(p)
                + hotspot_expression(crust) * hotspot_swell(&hot, p)
                + blanket
        })
        .collect()
}

/// Per-parcel local equilibrium surface (raw datum, m): crust and sediment isostasy.
#[inline]
fn local_eq(st: &SimState, c: usize) -> f32 {
    isostasy(st.crust[c], st.thick[c], st.age[c]) + sediment_lift(st.crust[c]) * st.sed[c]
}

/// Equilibrium surface of the current crust (raw datum, m): local isostasy, flexural
/// depression beside thick loads, and mantle-driven topography at time `t`.
pub fn equilibrium(st: &SimState, mesh: &SphereMesh, t: f64) -> Vec<f32> {
    let n = mesh.len();
    let local: Vec<f32> = (0..n).into_par_iter().map(|c| local_eq(st, c)).collect();
    // Load: continental topography standing well above the lowland level.
    let load: Vec<f32> = (0..n)
        .into_par_iter()
        .map(|c| {
            if is_cont(st.crust[c]) {
                (local[c] - 1100.0).max(0.0)
            } else {
                0.0
            }
        })
        .collect();
    // Volcanic piles are loads too (`volcanism`): smoothed together with the topographic
    // load, they stand inside their own flexural deflection.
    let pile = |c: usize| st.volc.get(c).map_or(0.0, |v| v.pile);
    let mut s: Vec<[f32; 2]> = (0..n).map(|c| [load[c], pile(c)]).collect();
    for _ in 0..4 {
        s = (0..n)
            .into_par_iter()
            .map(|c| {
                let nb = mesh.neighbors(c);
                let mut m = [0.0f32; 2];
                for &j in nb {
                    let v = s[j as usize];
                    m[0] += v[0];
                    m[1] += v[1];
                }
                let k = 0.6 / nb.len() as f32;
                [0.4 * s[c][0] + k * m[0], 0.4 * s[c][1] + k * m[1]]
            })
            .collect();
    }
    let dynamic = dynamic_topography(st, mesh, t);
    let lift = 1.0 / f64::from(DEFAULT_GRAVITY);
    (0..n)
        .into_par_iter()
        .map(|c| {
            let flex = if is_cont(st.crust[c]) {
                -FLEX * (s[c][0] - load[c]).max(0.0)
            } else {
                0.0
            } + pile(c)
                - VOLC_COMP * s[c][1];
            local[c] + flex + (dynamic[c] * lift) as f32
        })
        .collect()
}

/// Share of a volcanic load compensated by lithospheric flexure (1 − ρ_load/ρ_mantle):
/// the deflection spreads over a few hundred km, so a narrow edifice stands nearly its
/// full height inside a flexural moat while a broad plateau is compensated Airy-like.
const VOLC_COMP: f32 = 0.85;
/// Surface lowering per metre of volcanic pile eroded (local share of the load).
const VOLC_LIFT: f32 = 0.8;

/// Sets up the surface of a fresh state and the ocean water volume it conserves, which fills
/// the starting basins to `ocean_fraction`.
pub fn init(st: &mut SimState, mesh: &SphereMesh, ocean_fraction: f64) {
    let n = mesh.len();
    st.sed = vec![0.0; n];
    st.exhum = vec![0.0; n];
    st.upl = vec![0.0; n];
    if st.volc.len() != n {
        st.volc = vec![Volc::NONE; n];
    }
    st.blanket = Vec::new();
    update_blanket(st, mesh, 0.0);
    // Old continental interiors start with a thin veneer of platform strata.
    st.strata = vec![Column::default(); n];
    for c in 0..n {
        if is_cont(st.crust[c]) && st.crust[c] != CrustType::VolcanicArc as u8 {
            st.sed[c] = 150.0;
            st.strata[c] = Column::of(Lith::Shale, 150.0);
        }
    }
    st.surf = equilibrium(st, mesh, st.time_myr);
    let sl = crate::sealevel::solve(&st.surf, &mesh.area, ocean_fraction);
    st.sea_level = sl;
    st.water_volume = water_volume(&st.surf, &mesh.area, sl);
}

/// Water (m times the unit of `area`) below the level `sl`.
pub(crate) fn water_volume(h: &[f32], area: &[f64], sl: f32) -> f64 {
    h.iter()
        .zip(area)
        .map(|(&e, &a)| f64::from((sl - e).max(0.0)) * a)
        .sum()
}

/// Hypsometry of the cells within a window of levels: sorted heights with cumulative
/// area and area·height (including everything below the window), so ocean area and
/// water volume at any level in the window are exact and cheap.
struct Hyps {
    lo: f32,
    hi: f32,
    h: Vec<f32>,
    /// `a[k]`, `ha[k]`: totals over cells below the window plus window cells `0..k`.
    a: Vec<f64>,
    ha: Vec<f64>,
}

impl Hyps {
    fn new(h: &[f32], area: &[f64], lo: f32, hi: f32) -> Self {
        let (mut a0, mut ha0) = (0.0, 0.0);
        let mut win: Vec<(f32, u32)> = Vec::new();
        for (c, (&e, &ar)) in h.iter().zip(area).enumerate() {
            if e < lo {
                a0 += ar;
                ha0 += f64::from(e) * ar;
            } else if e < hi {
                win.push((e, c as u32));
            }
        }
        win.sort_unstable_by(|x, y| x.0.total_cmp(&y.0).then(x.1.cmp(&y.1)));
        let mut s = Self {
            lo,
            hi,
            h: Vec::with_capacity(win.len()),
            a: vec![a0],
            ha: vec![ha0],
        };
        for (e, c) in win {
            let ar = area[c as usize];
            s.h.push(e);
            s.a.push(s.a[s.a.len() - 1] + ar);
            s.ha.push(s.ha[s.ha.len() - 1] + f64::from(e) * ar);
        }
        s
    }

    /// Water volume below `sl` (must lie in the window).
    fn volume(&self, sl: f32) -> f64 {
        let k = self.h.partition_point(|&x| x < sl);
        f64::from(sl) * self.a[k] - self.ha[k]
    }

    /// Level holding water volume `v`.
    fn level_for_volume(&self, v: f64) -> Option<f32> {
        if self.volume(self.lo) > v || self.volume(self.hi) < v {
            return None;
        }
        // Segment k: exactly k window cells lie below levels in [h[k-1], h[k]].
        let k = self.h.partition_point(|&x| self.volume(x) < v);
        let sl = ((v + self.ha[k]) / self.a[k]) as f32;
        Some(sl.clamp(self.lo, self.hi))
    }
}

/// Eustatic sea level (SPEC §6.8b): the level that holds the ocean's water volume, fixed
/// at the start. Young ridges, sediment and continental collisions raise or lower it as they
/// change the basins' shape, so the ocean area follows the tectonics as on Earth. A planet
/// without ocean water has its level below its lowest ground.
fn solve_sea_level(h: &[f32], area: &[f64], volume: f64, prev: f32) -> f32 {
    if volume <= 0.0 {
        return crate::sealevel::solve(h, area, 0.0);
    }
    Hyps::new(h, area, prev - 1200.0, prev + 1200.0)
        .level_for_volume(volume)
        .unwrap_or_else(|| level_for_volume(h, area, volume))
}

/// Level holding water volume `volume` anywhere on the surface (bisection).
pub(crate) fn level_for_volume(h: &[f32], area: &[f64], volume: f64) -> f32 {
    let (mut low, mut high) = h
        .iter()
        .fold((f32::INFINITY, f32::NEG_INFINITY), |(a, b), &e| {
            (a.min(e), b.max(e))
        });
    for _ in 0..60 {
        let middle = 0.5 * (low + high);
        if water_volume(h, area, middle) < volume {
            low = middle;
        } else {
            high = middle;
        }
    }
    0.5 * (low + high)
}

/// Priority-flood key: order-preserving bits of the level, then the cell id (so ties
/// break by id), complemented for a min-heap.
#[inline]
pub(super) fn heap_key(level: f32, cell: u32) -> u64 {
    let b = level.to_bits();
    let ord = if b >> 31 == 1 { !b } else { b | 0x8000_0000 };
    !((u64::from(ord) << 32) | u64::from(cell))
}

/// The cell of a [`heap_key`].
#[inline]
pub(super) fn heap_cell(key: u64) -> usize {
    (!key & 0xFFFF_FFFF) as usize
}

/// Drainage from the sea inward: receivers, the land stack (receivers first) and the
/// depression-filled surface.
fn route(mesh: &SphereMesh, h: &[f32], sl: f32) -> (Vec<u32>, Vec<u32>, Vec<f32>) {
    let n = mesh.len();
    let mut rcv: Vec<u32> = (0..n as u32).collect();
    let mut fill = h.to_vec();
    let mut seen: Vec<bool> = h.iter().map(|&e| e < sl).collect();
    let mut heap = BinaryHeap::new();
    for (c, &wet) in seen.iter().enumerate() {
        if wet && mesh.neighbors(c).iter().any(|&j| h[j as usize] >= sl) {
            heap.push(heap_key(sl, c as u32));
        }
    }
    let mut stack = Vec::with_capacity(n);
    while let Some(k) = heap.pop() {
        let c = heap_cell(k);
        let level = if h[c] < sl { sl } else { fill[c] };
        if h[c] >= sl {
            stack.push(c as u32);
        }
        for &j in mesh.neighbors(c) {
            let j = j as usize;
            if seen[j] {
                continue;
            }
            seen[j] = true;
            fill[j] = h[j].max(level);
            rcv[j] = c as u32;
            heap.push(heap_key(fill[j], j as u32));
        }
    }
    (rcv, stack, fill)
}

/// Precipitation proxy (≈ 0.2 … 1.8): wet tropics and storm tracks, dry subtropics,
/// cold poles, drier continental interiors, wetter high ground.
fn wetness(p: Vec3, hops: u8, height: f32) -> f64 {
    // Bands in z = sin(latitude): ITCZ within ≈ 16°, storm tracks ≈ 35–65°, polar cold.
    let z = p[2].abs();
    let itcz = bell((z / 0.28) * (z / 0.28));
    let storm = bell(((z - 0.77) / 0.24) * ((z - 0.77) / 0.24));
    let cold = 1.0 - 0.6 * math::smoothstep(0.82, 0.996, z);
    // Moisture rains out inland: deep interiors are dry and erode slowly.
    let inland = 1.0 - 0.65 * math::smoothstep(2.0, 10.0, f64::from(hops));
    let oro = 1.0 + 0.4 * math::smoothstep(300.0, 2500.0, f64::from(height));
    (0.28 + 1.1 * itcz + 0.65 * storm) * cold * inland * oro
}

/// One step of surface processes after the tectonic update of `st` (which has already
/// changed crust thickness, type and position).
pub fn step(st: &mut SimState, mesh: &SphereMesh, p: &SimParams) {
    let n = mesh.len();
    let dt = p.dt;
    let units = p.units();
    let t = st.time_myr + dt;
    update_blanket(st, mesh, dt);
    let mut h = equilibrium(st, mesh, t);

    // Tectonic and mantle-driven surface uplift since the last step (exponentially
    // weighted). Jumps from crust-type changes (accretion, drowning) are not uplift.
    let decay = math::exp(-dt / RECENT_MYR) as f32;
    let jump = 300.0 * dt as f32;
    for c in 0..n {
        let u = h[c] - st.surf[c];
        let u = if u.abs() > jump { 0.0 } else { u };
        st.upl[c] = st.upl[c] * decay + u;
    }

    let sl = solve_sea_level(&h, &mesh.area, st.water_volume, st.sea_level);
    let (rcv, stack, fill) = route(mesh, &h, sl);
    let hops = coast_hops(mesh, &st.crust);
    let mean_area = 4.0 * math::PI / n as f64;

    // Precipitation proxy per land cell (also sets deposition environments and karst
    // dissolution) and the erodibility of each parcel's layered cover.
    let wx: Vec<f64> = (0..n)
        .into_par_iter()
        .map(|c| {
            if h[c] < sl {
                0.0
            } else {
                wetness(mesh.points[c], hops[c], h[c] - sl)
            }
        })
        .collect();
    // States from before stratigraphy was tracked: an all-shale cover.
    if st.strata.len() != n {
        st.strata = st.sed.iter().map(|&s| Column::of(Lith::Shale, s)).collect();
    }
    let erod = |st: &SimState, c: usize| f64::from(erodibility_of(st, c));

    // Discharge (cell-area equivalents) accumulated downstream.
    let wet: Vec<f64> = (0..n)
        .into_par_iter()
        .map(|c| {
            if h[c] < sl {
                0.0
            } else {
                mesh.area[c] / mean_area * wx[c]
            }
        })
        .collect();
    let mut q = wet;
    for &c in stack.iter().rev() {
        let c = c as usize;
        let r = rcv[c] as usize;
        if r != c {
            q[r] += q[c];
        }
    }

    // Hillslope diffusion between land parcels (symmetric, mass-conserving).
    let kd = diffusion_k(mesh.spacing, p.radius_km) * dt as f32;
    let stock: Vec<f32> = (0..n).map(|c| erodible(st, c)).collect();
    let diff = hillslope(mesh, &h, sl, kd, &stock);

    // Implicit stream power, receivers first.
    let in_dep = |c: usize| fill[c] > h[c] + 0.5;
    let mut hn = h.clone();
    let mut erosion = vec![0.0f32; n];
    let k_fluvial = fluvial_k(mesh.spacing, p.radius_km);
    for &c in &stack {
        let c = c as usize;
        let r = rcv[c] as usize;
        let base = if h[r] < sl {
            sl
        } else if in_dep(r) {
            fill[r]
        } else {
            hn[r]
        };
        if in_dep(c) || h[c] <= base {
            continue;
        }
        // n = 2: E = F·d²/D₀ for the drop d to the receiver. Implicit in the new drop d′:
        // d′ + (F/D₀)·d′² = d  ⇒  d′ = (√(1 + 4Gd) − 1) / 2G.
        let k = erod(st, c);
        let gq = k_fluvial * k * math::sqrt(q[c]) * dt / DROP_REF;
        let d = f64::from(h[c] - base);
        let dn = (math::sqrt(1.0 + 4.0 * gq * d) - 1.0) / (2.0 * gq);
        hn[c] = base + dn as f32;
        erosion[c] = h[c] - hn[c];
        let left = (stock[c] + diff[c].min(0.0)).max(0.0);
        if erosion[c] > left {
            erosion[c] = left;
            hn[c] = h[c] - left;
        }
    }

    // True metres of the column removed and deposited per parcel.
    let mut removed = vec![0.0f32; n];
    let mut dep = vec![0.0f32; n];
    for c in 0..n {
        removed[c] = erosion[c] + (-diff[c]).max(0.0);
        dep[c] = diff[c].max(0.0);
    }

    let sed_lift = units.sediment_lift(CrustType::Continental as u8);
    let rock_lift = units.rock_lift();
    let spacing_m = mesh.spacing * p.radius_km * 1000.0;
    let mut qs = vec![0.0f64; n];
    let mut sea_in = vec![0.0f64; n];

    // Wave planation: the sea cuts back cliffs and headlands, bevelling coastal land
    // toward sea level (soft cover retreats fast, hard basement slowly). The debris goes
    // to the deepest adjacent sea cell and builds the shelf with the river load.
    for c in 0..n {
        if h[c] < sl {
            continue;
        }
        let mut sink: Option<usize> = None;
        for &j in mesh.neighbors(c) {
            let j = j as usize;
            if h[j] < sl && sink.is_none_or(|s| h[j] < h[s]) {
                sink = Some(j);
            }
        }
        let Some(s) = sink else { continue };
        let k = erod(st, c);
        let lower = ((WAVE * k * dt).min(0.5) * f64::from(h[c] - sl)) as f32;
        let sed_left = (st.sed[c] - removed[c]).max(0.0);
        let pile = st.volc.get(c).map_or(0.0, |v| v.pile);
        let left = (stock[c] - removed[c]).max(0.0);
        let cut = cut_to_lower(lower, sed_left, pile, st.crust[c], units).min(left);
        if cut > 0.0 {
            removed[c] += cut;
            sea_in[s] += f64::from(cut) * mesh.area[c];
        }
    }

    // Sediment routing, upstream first.
    let mut dep_basin = vec![0.0f32; n];
    for &c in stack.iter().rev() {
        let c = c as usize;
        let a = mesh.area[c];
        let mut vol = qs[c] + f64::from(erosion[c]) * a;
        if vol > 0.0 {
            let r = rcv[c] as usize;
            let take = if in_dep(c) {
                // Closed basin: fill toward the spill level.
                let room = fill[c] - h[c];
                let cap = f64::from(fill_to_raise(room, CrustType::Continental as u8, units)) * a;
                vol.min(cap)
            } else {
                // Low-gradient plains keep part of the load (alluvial and foreland fill),
                // but a river aggrades only up to its graded profile above its outlet:
                // beyond that it bypasses the plain and the load goes on to the sea.
                let s = f64::from(h[c] - h[r].max(sl)) / spacing_m;
                let graded = h[r].max(sl) + (GRADE * spacing_m) as f32;
                let room = (graded - h[c] - dep[c] * sed_lift).max(0.0);
                let cap = f64::from(fill_to_raise(room, CrustType::Continental as u8, units)) * a;
                (vol * 0.2 * (1.0 - math::smoothstep(0.0003, 0.003, s))).min(cap)
            };
            dep[c] += (take / a) as f32;
            if in_dep(c) {
                dep_basin[c] += (take / a) as f32;
            }
            vol -= take;
            if h[r] < sl {
                sea_in[r] += vol;
            } else if r != c {
                qs[r] += vol;
            }
        }
    }

    let plain = sl + (GRADE * spacing_m) as f32;
    let hm = seabed::deposit(mesh, &h, sl, plain, &sea_in, &st.crust, units, &mut dep);

    // Apply, per parcel: erosion strips sediment first, then rock (thinning the crust);
    // deposits add to the sediment layer; the surface follows isostatically. The
    // stratigraphy records each deposit by environment, grows carbonate on warm shallow
    // seas, erupts flood basalt over plumes and dissolves exposed carbonate (removed in
    // solution, not routed as sediment).
    let burial = (1.0 - math::exp(-dt / BURIAL_MYR)) as f32;
    if st.volc.len() != n {
        st.volc = vec![Volc::NONE; n];
    }
    // Continental basalt erupted this step (`volcanism`) is laid down as a strata unit.
    let basalt_in = std::mem::take(&mut st.basalt_pending);
    let crust = &st.crust;
    let exchange: Vec<[f32; 5]> = st
        .sed
        .par_iter_mut()
        .zip(st.volc.par_iter_mut())
        .zip(st.thick.par_iter_mut())
        .zip(st.exhum.par_iter_mut())
        .zip(h.par_iter_mut())
        .zip(st.strata.par_iter_mut())
        .enumerate()
        .map(|(c, (((((sed, volc), thick), exhum), hc), col))| {
            let land = *hc >= sl;
            let lift = units.sediment_lift(crust[c]);
            let under_water = hm[c] < sl;
            let (clay, ooze) = if !under_water || is_cont(crust[c]) {
                (0.0, 0.0)
            } else {
                pelagic(sl - hm[c], dt)
            };
            let (carb, basalt, diss) = if is_cont(crust[c]) {
                strata_sources(
                    col,
                    mesh.points[c],
                    basalt_in.get(c).copied().unwrap_or(0.0),
                    land,
                    sl - hm[c],
                    dep[c],
                    wx[c],
                    sed_lift,
                    dt,
                )
            } else {
                (0.0, 0.0, 0.0)
            };
            let r = removed[c] + diss;
            let d = dep[c] + carb + basalt + clay + ooze;
            let sed0 = *sed;
            let mut dz = 0.0f32;
            let mut ex = [r.max(0.0), 0.0, 0.0, d.max(0.0), 0.0];
            if r > 0.0 {
                let from_sed = r.min(*sed);
                *sed -= from_sed;
                // Then the volcanic pile, then the crust beneath.
                let from_pile = volcanism::erode(volc, r - from_sed);
                let from_rock = r - from_sed - from_pile;
                ex[1] = from_rock;
                ex[2] = from_sed;
                *thick = (*thick - from_rock / 1000.0).max(0.0);
                *exhum += from_rock;
                dz -= from_sed * lift + from_pile * VOLC_LIFT + from_rock * rock_lift;
            }
            if d > 0.0 {
                *sed += d;
                dz += d * lift;
            }
            if is_cont(crust[c]) {
                let x = bury_deep_cover(sed, thick, burial, units);
                if x > 0.0 {
                    dz -= x * (sed_lift - rock_lift * BURIED_ROCK);
                    col.bury(x);
                    ex[4] = x;
                }
            }
            *hc += dz;
            if col.n == 0 && d <= 0.0 {
                col.exposed_myr = 0.0;
                return ex;
            }
            if r > 0.0 || d > 0.0 {
                col.erode(r.min(sed0));
                // Clastics by environment: warm dry closed basins → evaporite, other warm dry
                // land → loose sand (sandstone once buried); humid or cold land and the sea →
                // shale (mud, till).
                let clastic = dep[c];
                if land && wx[c] < ARID && mesh.points[c][2].abs() < 0.8 {
                    let ev = dep_basin[c].min(clastic);
                    col.deposit(Lith::Evaporite, ev);
                    col.deposit(Lith::Sand, clastic - ev);
                } else {
                    col.deposit(Lith::Shale, clastic);
                }
                col.deposit(Lith::Shale, clay);
                col.deposit(Lith::Carbonate, ooze);
                col.deposit(Lith::Carbonate, carb);
                col.deposit(Lith::Basalt, basalt);
                col.fit(*sed);
                if d > 0.0 {
                    col.lithify();
                }
            }
            // Karst age: how long the top carbonate has been exposed to rain.
            if *hc >= sl && col.top() == Lith::Carbonate {
                col.exposed_myr += dt as f32;
            } else {
                col.exposed_myr = 0.0;
            }
            ex
        })
        .collect();
    for (c, ex) in exchange.iter().enumerate() {
        super::ledger::record_surface(
            &mut st.ledger,
            st.crust[c],
            h[c] >= sl,
            st.uplift[c],
            mesh.area[c],
            dt,
            ex[0],
            ex[1],
            ex[2],
            ex[3],
            ex[4],
        );
    }
    st.surf = h;
    // Sediment has taken room in the sea since `sl` was solved, and the water rises over it.
    st.sea_level = if st.water_volume > 0.0 {
        solve_sea_level(&st.surf, &mesh.area, st.water_volume, sl)
    } else {
        sl
    };
}

/// Metres of the column that erosion can still remove.
fn erodible(st: &SimState, c: usize) -> f32 {
    let pile = st.volc.get(c).map_or(0.0, |v| v.pile);
    let rock = (st.thick[c] - UNERODED_CRUST_KM).max(0.0) * 1000.0;
    st.sed[c] + pile + rock
}

/// Metres of the column that must go to lower the surface by `lower` m: sediment first, then
/// the volcanic pile (islands become guyots), then rock. Each rebounds isostatically.
fn cut_to_lower(lower: f32, sed: f32, pile: f32, crust: u8, units: Units) -> f32 {
    let lift = units.sediment_lift(crust);
    let from_sed = (lower / lift).min(sed);
    let rest = lower - from_sed * lift;
    let from_pile = (rest / VOLC_LIFT).min(pile);
    let from_rock = (rest - from_pile * VOLC_LIFT) / units.rock_lift();
    from_sed + from_pile + from_rock
}

/// Metres of sediment that raise the floor by `room` m, as it sinks under them.
pub(super) fn fill_to_raise(room: f32, crust: u8, units: Units) -> f32 {
    room / units.sediment_lift(crust)
}

/// [`lithify_deep_cover`] at the planet's gravity, which sets the depth where it starts.
fn bury_deep_cover(sed: &mut f32, thick: &mut f32, rate: f32, units: Units) -> f32 {
    lithify_below(units.same_pressure(BURIAL_DEPTH_M), sed, thick, rate)
}

/// Converts continental cover deeper than `BURIAL_DEPTH_M` into crust of the same mass
/// (step fraction `rate`); returns the metres of sediment converted. The lithified rock lifts
/// the surface like crust rather than like loose sediment.
pub fn lithify_deep_cover(sed: &mut f32, thick: &mut f32, rate: f32) -> f32 {
    lithify_below(BURIAL_DEPTH_M, sed, thick, rate)
}

fn lithify_below(depth: f32, sed: &mut f32, thick: &mut f32, rate: f32) -> f32 {
    if *sed <= depth {
        return 0.0;
    }
    let x = (*sed - depth) * rate;
    *sed -= x;
    *thick += x * BURIED_ROCK / 1000.0;
    x
}

/// Fluvial erodibility per history step (per Myr per √(cell-equivalent discharge), for a
/// drop of `DROP_REF`) that gives the physical erosion of `K_PHYS` on a mesh of angular
/// spacing `spacing` (radians) at `radius_km`.
pub fn fluvial_k(spacing: f64, radius_km: f64) -> f64 {
    K_PHYS * DROP_REF / (spacing * radius_km * 1000.0)
}

/// Hillslope diffusion (fraction of neighbour differences per Myr) for the physical
/// diffusivity `KAPPA_M2_PER_YR` on a mesh of angular spacing `spacing` at `radius_km`.
pub fn diffusion_k(spacing: f64, radius_km: f64) -> f32 {
    let dx = spacing * radius_km * 1000.0;
    (KAPPA_M2_PER_YR * 1.0e6 / (dx * dx)) as f32
}

/// Height change (m) of each land cell by hillslope diffusion over one step, where `k` is the
/// share of each neighbour difference that moves. Water cells take no part. One pass moves
/// at most the whole difference to the neighbours' mean only while `k` times the neighbour
/// count stays below 1. Where the cells are small (small planets) or the steps long, more
/// passes keep it so: a single pass would overshoot and grow into a sawtooth. A cell
/// loses no more than its `stock` (m).
fn hillslope(mesh: &SphereMesh, h: &[f32], sl: f32, k: f32, stock: &[f32]) -> Vec<f32> {
    let n = mesh.len();
    let most = (0..n).map(|c| mesh.neighbors(c).len()).max().unwrap_or(0);
    let passes = (k * most as f32).ceil().max(1.0);
    let k = k / passes;
    let mut total = vec![0.0f32; n];
    for pass in 0..passes as usize {
        let step = |c: usize, j: usize| (h[j] + total[j]) - (h[c] + total[c]);
        // Share of its creep that each cell still has the stock for.
        let share: Vec<f32> = (0..n)
            .into_par_iter()
            .map(|c| {
                if h[c] < sl {
                    return 0.0;
                }
                let creep: f32 = mesh
                    .neighbors(c)
                    .iter()
                    .map(|&j| j as usize)
                    .filter(|&j| h[j] >= sl)
                    .map(|j| -step(c, j).min(0.0))
                    .sum();
                let left = (stock[c] + total[c]).max(0.0);
                if k * creep > left {
                    left / (k * creep)
                } else {
                    1.0
                }
            })
            .collect();
        let change: Vec<f32> = (0..n)
            .into_par_iter()
            .map(|c| {
                if h[c] < sl {
                    return 0.0;
                }
                let mut d = 0.0;
                for &j in mesh.neighbors(c) {
                    let j = j as usize;
                    if h[j] >= sl {
                        let step = step(c, j);
                        d += step * share[if step > 0.0 { j } else { c }];
                    }
                }
                k * d
            })
            .collect();
        if pass == 0 {
            total = change;
        } else {
            total.iter_mut().zip(change).for_each(|(t, d)| *t += d);
        }
    }
    total
}

/// Pelagic sediment (clay, carbonate ooze) settling this step on oceanic floor `depth`
/// m below sea level: ooze only above the carbonate compensation depth.
fn pelagic(depth: f32, dt: f64) -> (f32, f32) {
    let above_ccd = math::smoothstep(CCD_BOTTOM, CCD_TOP, f64::from(depth));
    (
        (PELAGIC_CLAY * dt) as f32,
        (PELAGIC_OOZE * above_ccd * dt) as f32,
    )
}

/// Precipitation proxy below which land deposits are dry-climate facies.
const ARID: f64 = 0.45;
/// Carbonate production on warm shallow continental seas (m of rock per Myr), up to
/// this depth below sea level (m), on seas no deeper than `CARB_DEEP` (m).
const CARB_RATE: f64 = 30.0;
const CARB_TOP: f32 = 15.0;
const CARB_DEEP: f32 = 250.0;
/// Thickest flood-basalt unit (m) laid in the strata; further continental basalt piles
/// up as volcanic edifice (`volcanism`).
pub(super) const BASALT_MAX: f32 = 1500.0;
/// Chemical denudation of exposed carbonate (m per Myr per unit of the precipitation
/// proxy, ≈ 60–80 m/Myr in the wet tropics, ≈ 10 m/Myr in dry interiors).
const DISSOLVE: f64 = 45.0;

/// Carbonate production, flood basalt (`basalt_in`, from `volcanism`) and carbonate
/// dissolution (m) this step on a
/// continental parcel at `p` (`depth` below sea level after this step's marine
/// deposition; `mud` = clastic deposit this step).
#[allow(clippy::too_many_arguments)]
fn strata_sources(
    col: &Column,
    p: Vec3,
    basalt_in: f32,
    land: bool,
    depth: f32,
    mud: f32,
    wet: f64,
    sed_lift: f32,
    dt: f64,
) -> (f32, f32, f32) {
    let z = p[2].abs();
    // Carbonate factories: tropical and subtropical shallow seas (≲ 30° latitude),
    // smothered where rivers bring mud.
    let mut carb = 0.0;
    if !land && depth > CARB_TOP && depth < CARB_DEEP {
        let warm = 1.0 - math::smoothstep(0.4, 0.6, z);
        let smother = math::smoothstep(0.0, 10.0, f64::from(mud));
        let room = f64::from((depth - CARB_TOP) / sed_lift);
        carb = (CARB_RATE * warm * (1.0 - smother) * dt).min(room).max(0.0) as f32;
    }
    // Continental basalt erupted this step (plume tracks, traps, rifts: `volcanism`).
    let basalt = basalt_in;
    // Exposed carbonate dissolves with rain and warmth (soil CO₂).
    let mut diss = 0.0;
    if land && col.top() == Lith::Carbonate {
        let warm = 1.3 - 0.8 * math::smoothstep(0.3, 0.9, z);
        diss = ((DISSOLVE * wet * warm * dt) as f32).min(col.top_m());
    }
    (carb, basalt, diss)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::{Quality, WorldConfig};
    use crate::history::History;
    use crate::progress::Ctx;
    use crate::tectonics::OCEAN_THICKNESS;

    fn cfg() -> WorldConfig {
        WorldConfig {
            seed: "surface-test".into(),
            quality: Quality::Draft,
            ..Default::default()
        }
    }

    #[test]
    fn gdh1_depth_age_curve() {
        use super::super::sim::ocean_depth_gdh1;
        assert!((ocean_depth_gdh1(0.0) - 2600.0).abs() < 1e-3);
        let before = ocean_depth_gdh1(19.999);
        let after = ocean_depth_gdh1(20.0);
        assert!((before - after).abs() < 5.0, "{before} vs {after}");
        let mut last = 0.0;
        for t in 0..400 {
            let d = ocean_depth_gdh1(t as f32);
            assert!(d >= last, "not monotonic at {t} Myr");
            last = d;
        }
        assert!((ocean_depth_gdh1(1000.0) - 5651.0).abs() < 1.0);
        // Old floor flattens: 180 Myr floor is within 20 m of the asymptote.
        assert!(5651.0 - ocean_depth_gdh1(180.0) < 20.0);
        let oceanic = CrustType::Oceanic as u8;
        assert_eq!(
            isostasy(oceanic, OCEAN_THICKNESS, 100.0),
            -ocean_depth_gdh1(100.0)
        );
    }

    #[test]
    fn sediment_lift_by_crust_type() {
        let ocean = sediment_lift(CrustType::Oceanic as u8);
        let cont = sediment_lift(CrustType::Continental as u8);
        assert!((ocean - 0.44 / DEFAULT_GRAVITY).abs() < 1e-6);
        assert!((cont - 0.30 / DEFAULT_GRAVITY).abs() < 1e-6);
        assert!((sediment_lift(CrustType::Oceanic as u8) - 0.44 / DEFAULT_GRAVITY).abs() < 1e-6);
    }

    #[test]
    fn pelagic_rain_on_old_floor() {
        use super::super::sim::ocean_depth_gdh1;
        let mut sed = 0.0f32;
        for t in 0..150 {
            let depth = ocean_depth_gdh1(t as f32) - SED_LIFT_SUBMARINE * sed;
            let (clay, ooze) = pelagic(depth, 1.0);
            sed += clay + ooze;
        }
        assert!(
            (200.0..=600.0).contains(&sed),
            "150 Myr floor carries {sed} m"
        );
        // Below the compensation depth only clay settles.
        assert_eq!(pelagic(5500.0, 1.0), (1.0, 0.0));
    }

    #[test]
    fn erodibility_spans_basement_to_sediment() {
        let craton = erodibility(CrustType::Craton as u8, 2500.0, 0.0, 0.0);
        let volcanic = erodibility(CrustType::VolcanicArc as u8, 10.0, 0.0, 0.0);
        let basin = erodibility(CrustType::Continental as u8, 800.0, 4000.0, 0.0);
        assert!((craton - 0.2).abs() < 1e-6);
        assert!((volcanic - 0.6).abs() < 1e-6);
        assert!((basin - 1.0).abs() < 1e-6);
    }

    #[test]
    fn surface_processes_move_mass() {
        let c = cfg();
        let mut h = History::new(&c);
        h.run(0, 80.0, &Ctx::silent()).unwrap();
        let st = &h.branches[0].head;
        assert!(st.surf.iter().all(|v| v.is_finite()));
        assert!(st.sed.iter().all(|&v| v.is_finite() && v >= 0.0));
        assert!(st.exhum.iter().all(|&v| v.is_finite() && v >= 0.0));
        let land = |i: usize| st.surf[i] >= st.sea_level;
        let n = st.surf.len();
        // Ranges are being eroded and basins / margins receive the sediment.
        assert!((0..n).any(|i| land(i) && st.exhum[i] > 1500.0));
        assert!((0..n).any(|i| land(i) && st.sed[i] > 1500.0));
        assert!((0..n).any(|i| !land(i) && st.sed[i] > 1500.0));
        // Recent uplift is concentrated where crust is thickening.
        assert!((0..n).any(|i| st.upl[i] > 200.0));
        // The stratigraphy tracks the cover and records several environments.
        assert_eq!(st.strata.len(), n);
        for i in 0..n {
            assert!(
                (st.strata[i].total() - st.sed[i]).abs() < 0.5,
                "column {i} off cover"
            );
        }
        let has = |k: Lith| {
            (0..n).any(|i| st.strata[i].kind[..st.strata[i].n as usize].contains(&(k as u8)))
        };
        assert!(has(Lith::Shale) && has(Lith::Carbonate) && has(Lith::Sand));
        // Carbonate grows on warm shallow continental seas, not on land.
        assert!((0..n).any(|i| !land(i) && st.strata[i].top() == Lith::Carbonate));
    }

    #[test]
    fn erosion_constants_are_physical() {
        let spacing = math::sqrt(4.0 * math::PI / 40_962.0);
        let earth = crate::config::EARTH_RADIUS_KM;
        // At Earth's radius on the history mesh the per-step constants are the calibrated
        // values (fluvial 0.065, diffusion 0.006 per Myr).
        assert!((fluvial_k(spacing, earth) / 0.065 - 1.0).abs() < 1e-3);
        assert!((f64::from(diffusion_k(spacing, earth)) / 0.006 - 1.0).abs() < 1e-5);
        // On a planet twice as large the mesh cells are twice as wide: the per-step
        // constants shrink so the physical erodibility and diffusivity stay the same.
        let dx = |r: f64| spacing * r * 1000.0;
        let k_phys = |r: f64| fluvial_k(spacing, r) * dx(r) / DROP_REF;
        let kappa = |r: f64| f64::from(diffusion_k(spacing, r)) * dx(r) * dx(r) / 1.0e6;
        assert!((k_phys(2.0 * earth) / k_phys(earth) - 1.0).abs() < 1e-12);
        assert!((kappa(2.0 * earth) / kappa(earth) - 1.0).abs() < 1e-6);
    }

    /// One surface step at each of a low, the default and a high gravity, from the same state.
    fn steps_by_gravity(start: &SimState, mesh: &SphereMesh) -> Vec<(f64, SimState)> {
        [0.3, cfg().planet.g_rel(), 2.0]
            .into_iter()
            .map(|g_rel| {
                let mut st = start.clone();
                let params = SimParams {
                    g_rel,
                    ..SimParams::from_config(&cfg())
                };
                step(&mut st, mesh, &params);
                (g_rel, st)
            })
            .collect()
    }

    fn young_world() -> (std::sync::Arc<SphereMesh>, SimState) {
        grown_with(&cfg())
    }

    fn grown_with(config: &WorldConfig) -> (std::sync::Arc<SphereMesh>, SimState) {
        let mut h = History::new(config);
        h.run(0, 30.0, &Ctx::silent()).unwrap();
        (h.mesh.clone(), h.branches[0].head.clone())
    }

    fn median(mut values: Vec<f32>) -> f32 {
        assert!(values.len() > 20, "only {} cells", values.len());
        values.sort_by(f32::total_cmp);
        values[values.len() / 2]
    }

    #[test]
    fn the_sea_lays_down_the_same_sediment_at_any_gravity() {
        for g in [0.3, 1.0, 2.0] {
            let mut config = cfg();
            // A world with thousands of cells of abyss and of ridge at each of these gravities.
            config.seed = "basalt1".into();
            config.planet.gravity_override = Some(g * 9.81);
            let params = SimParams::from_config(&config);
            let dt = params.dt as f32;
            let (mesh, mut start) = grown_with(&config);
            // Mud under the reefs, so that the carbonate on top is this step's.
            for c in (0..mesh.len()).filter(|&c| is_cont(start.crust[c])) {
                start.sed[c] = 100.0;
                start.strata[c] = Column::of(Lith::Shale, 100.0);
            }
            let mut st = start.clone();
            step(&mut st, &mesh, &params);
            let gain = |c: usize| st.sed[c] - start.sed[c];
            let abyss = (0..mesh.len()).filter(|&c| {
                !is_cont(st.crust[c]) && st.sea_level - st.surf[c] > CCD_BOTTOM as f32 + 100.0
            });
            let clay = median(abyss.map(gain).collect());
            assert!(
                (clay - PELAGIC_CLAY as f32 * dt).abs() < 0.01,
                "{clay} m of clay at {g} g"
            );
            let ridge = (0..mesh.len()).filter(|&c| {
                !is_cont(st.crust[c])
                    && (2000.0..CCD_TOP as f32 - 100.0).contains(&(st.sea_level - st.surf[c]))
            });
            let ooze = median(ridge.map(gain).collect());
            let expected = (PELAGIC_CLAY + PELAGIC_OOZE) as f32 * dt;
            assert!((ooze - expected).abs() < 0.01, "{ooze} m of ooze at {g} g");
            // Reefs grow at full speed where no river brings mud.
            let reef = (0..mesh.len())
                .filter(|&c| is_cont(st.crust[c]) && st.strata[c].top() == Lith::Carbonate)
                .map(|c| st.strata[c].top_m())
                .fold(0.0, f32::max);
            let expected = CARB_RATE as f32 * dt;
            assert!((reef - expected).abs() < 1.0, "{reef} m of reef at {g} g");
        }
    }

    #[test]
    fn flood_basalt_buries_and_raises_the_same_at_any_gravity() {
        let (mesh, mut start) = young_world();
        start.basalt_pending = vec![0.0; mesh.len()];
        let mut flooded = start.clone();
        flooded.basalt_pending = vec![100.0; mesh.len()];
        let pairs = steps_by_gravity(&start, &mesh)
            .into_iter()
            .zip(steps_by_gravity(&flooded, &mesh));
        for ((g, bare), (_, flooded)) in pairs {
            // Thin cover: none of it is deep enough to turn to crust.
            let cells =
                || (0..mesh.len()).filter(|&c| is_cont(bare.crust[c]) && bare.sed[c] < 300.0);
            assert!(cells().count() > 100);
            for c in cells() {
                let cover = flooded.sed[c] - bare.sed[c];
                let raised = flooded.surf[c] - bare.surf[c];
                assert!((cover - 100.0).abs() < 0.1, "{cover} m at {g} g");
                assert!((raised - 30.0).abs() < 0.1, "raised {raised} m at {g} g");
            }
        }
    }

    #[test]
    fn rain_dissolves_the_same_limestone_at_any_gravity() {
        let (mesh, mut start) = young_world();
        for c in (0..mesh.len()).filter(|&c| is_cont(start.crust[c])) {
            start.sed[c] = 600.0;
            start.strata[c] = Column::of(Lith::Carbonate, 600.0);
        }
        let lost: Vec<f32> = steps_by_gravity(&start, &mesh)
            .iter()
            .map(|(_, st)| {
                let land = (0..mesh.len())
                    .filter(|&c| is_cont(st.crust[c]) && st.surf[c] > st.sea_level + 50.0);
                median(land.map(|c| start.sed[c] - st.sed[c]).collect())
            })
            .collect();
        assert!(lost[1] > 10.0, "{lost:?}");
        for loss in [lost[0], lost[2]] {
            assert!((loss / lost[1] - 1.0).abs() < 0.2, "lost {lost:?} m");
        }
    }

    /// Eroded rock and crust are both true thicknesses: the crust loses what is worn off.
    #[test]
    fn eroded_rock_leaves_the_crust_at_any_gravity() {
        let (mesh, mut start) = young_world();
        start.sed.fill(0.0);
        start.strata.fill(Column::default());
        for (g, st) in steps_by_gravity(&start, &mesh) {
            let worn = |c: &usize| st.exhum[*c] - start.exhum[*c] > 20.0;
            let cells: Vec<usize> = (0..mesh.len())
                .filter(|&c| is_cont(st.crust[c]))
                .filter(worn)
                .collect();
            assert!(cells.len() > 20);
            for c in cells {
                let rock = st.exhum[c] - start.exhum[c];
                let lost = (start.thick[c] - st.thick[c]) * 1000.0;
                assert!((lost - rock).abs() < 0.1, "{lost} of {rock} m at {g} g");
            }
        }
    }

    /// Ocean floor above the sea wears down for good: the rock the rivers carry off is gone
    /// from the crust, down to a thin rest, so no floor feeds the sea without end.
    #[test]
    fn exposed_ocean_floor_loses_the_rock_it_sheds() {
        let config = WorldConfig {
            planet: crate::config::PlanetConfig {
                ocean_fraction: 0.4,
                ..Default::default()
            },
            ..cfg()
        };
        let (mesh, start) = grown_with(&config);
        let mut worn = 0;
        for (g, st) in steps_by_gravity(&start, &mesh) {
            for c in (0..mesh.len()).filter(|&c| !is_cont(st.crust[c])) {
                let rock = st.exhum[c] - start.exhum[c];
                let lost = (start.thick[c] - st.thick[c]) * 1000.0;
                assert!((lost - rock).abs() < 0.1, "{lost} of {rock} m at {g} g");
                worn += usize::from(rock > 20.0);
            }
        }
        assert!(worn > 100, "{worn}");
    }

    #[test]
    fn a_small_sea_silts_up_to_a_coastal_plain_and_no_higher() {
        let config = cfg();
        let params = SimParams::from_config(&config);
        let (mesh, mut start) = grown_with(&config);
        start.water_volume *= 0.1;
        let mut st = start.clone();
        step(&mut st, &mesh, &params);
        update_blanket(&mut start, &mesh, params.dt);
        let time = start.time_myr + params.dt;
        let before = equilibrium(&start, &mesh, time);
        let sea_level = solve_sea_level(&before, &mesh.area, start.water_volume, start.sea_level);
        let highest = (0..mesh.len())
            .filter(|&c| before[c] < sea_level)
            .map(|c| st.surf[c] - sea_level)
            .fold(f32::MIN, f32::max);
        let plain = (GRADE * mesh.spacing * params.radius_km * 1000.0) as f32;
        assert!(
            (highest - plain).abs() < 0.5,
            "{highest} m, plain {plain} m"
        );
    }

    #[test]
    fn the_sea_level_holds_the_water_over_new_sediment() {
        let mut config = cfg();
        config.planet.ocean_fraction = 0.2;
        config.timeline.step_myr = 10.0;
        let (mesh, st) = grown_with(&config);
        let held = water_volume(&st.surf, &mesh.area, st.sea_level) / st.water_volume;
        assert!((held - 1.0).abs() < 1e-3, "{held} of the water");
    }

    #[test]
    fn hillslopes_lose_no_more_than_their_stock() {
        let mesh = SphereMesh::build(2_000, Key::from_seed("hillslope"), 0.5, 1);
        let h: Vec<f32> = (0..mesh.len())
            .map(|c| if c % 3 == 0 { 900.0 } else { 100.0 })
            .collect();
        let stock: Vec<f32> = (0..mesh.len()).map(|c| (c % 5) as f32 * 10.0).collect();
        for k in [0.01, 0.13, 0.7, 4.0] {
            let change = hillslope(&mesh, &h, 0.0, k, &stock);
            let moved: f64 = change.iter().map(|&d| f64::from(d)).sum();
            assert!(moved.abs() < 1.0, "{moved} m made at k = {k}");
            for (c, (&d, &left)) in change.iter().zip(&stock).enumerate() {
                assert!(d >= -left - 1e-3, "cell {c}: {d} m of {left} m, k = {k}");
            }
        }
    }

    /// Bare ocean floor, already worn to its last crust, above a sea that has almost gone.
    #[test]
    fn erosion_does_not_dig_up_the_mantle() {
        let (mesh, mut start) = young_world();
        start.sed.fill(0.0);
        start.strata.fill(Column::default());
        start.volc.fill(Volc::NONE);
        start.water_volume *= 0.1;
        let floor: Vec<usize> = (0..mesh.len())
            .filter(|&c| !is_cont(start.crust[c]))
            .collect();
        for &c in &floor {
            start.thick[c] = UNERODED_CRUST_KM;
        }
        for (g, st) in steps_by_gravity(&start, &mesh) {
            let dry = floor.iter().filter(|&&c| st.surf[c] > st.sea_level + 500.0);
            assert!(dry.count() > 1000);
            for &c in &floor {
                let left = st.thick[c];
                assert!(left >= UNERODED_CRUST_KM, "{left} km of crust at {g} g");
            }
        }
        // With a little more crust, just that much goes, whatever it weighs.
        for &c in &floor {
            start.thick[c] = UNERODED_CRUST_KM + 0.05;
        }
        for (g, st) in steps_by_gravity(&start, &mesh) {
            let thinnest = floor.iter().map(|&c| st.thick[c]).fold(f32::MAX, f32::min);
            let excess = thinnest - UNERODED_CRUST_KM;
            assert!(excess.abs() < 1e-4, "{thinnest} km of crust at {g} g");
        }
    }

    /// Thick floor drains onto floor worn to its last crust, which rivers cannot lower.
    #[test]
    fn rivers_do_not_cut_below_worn_out_ground() {
        let config = cfg();
        let (mesh, mut start) = grown_with(&config);
        start.sed.fill(0.0);
        start.strata.fill(Column::default());
        start.volc.fill(Volc::NONE);
        start.water_volume *= 0.1;
        for c in (0..mesh.len()).filter(|&c| !is_cont(start.crust[c])) {
            let fresh = if c.is_multiple_of(4) { 12.0 } else { 0.0 };
            start.thick[c] = UNERODED_CRUST_KM + fresh;
        }
        let params = SimParams {
            dt: 50.0,
            ..SimParams::from_config(&config)
        };
        let mut st = start.clone();
        step(&mut st, &mesh, &params);

        update_blanket(&mut start, &mesh, params.dt);
        let time = start.time_myr + params.dt;
        let height = equilibrium(&start, &mesh, time);
        let sea_level = solve_sea_level(&height, &mesh.area, start.water_volume, start.sea_level);
        let (receiver, _, _) = route(&mesh, &height, sea_level);
        let stock: Vec<f32> = (0..mesh.len()).map(|c| erodible(&start, c)).collect();
        let k = diffusion_k(mesh.spacing, params.radius_km) * params.dt as f32;
        let creep = hillslope(&mesh, &height, sea_level, k, &stock);
        let dry = |c: usize| height[c] >= sea_level;
        let (mut seen, mut deepest) = (0, f32::MIN);
        for c in (0..mesh.len()).filter(|&c| !is_cont(start.crust[c]) && stock[c] > 0.0) {
            let r = receiver[c] as usize;
            let inland = dry(c) && mesh.neighbors(c).iter().all(|&j| dry(j as usize));
            if inland && r != c && stock[r] <= 0.0 {
                let cut = st.exhum[c] - start.exhum[c] - (-creep[c]).max(0.0);
                deepest = deepest.max(cut - (height[c] - height[r]).max(0.0));
                seen += 1;
            }
        }
        assert!(seen > 100, "only {seen} cells");
        assert!(deepest < 0.1, "cut {deepest} m below the worn ground");
    }

    /// Waves cut and rivers fill to a level, which takes the same metres at any gravity.
    #[test]
    fn cutting_and_filling_to_a_level_take_the_same_metres_at_any_gravity() {
        for g in [0.3, 1.0, 2.0] {
            let units = Units::new(g);
            for (crust, lift) in [
                (CrustType::Continental as u8, SED_LIFT),
                (CrustType::Oceanic as u8, SED_LIFT_SUBMARINE),
            ] {
                let near = |metres: f32, expected: f32| {
                    assert!(
                        (metres / expected - 1.0).abs() < 1e-3,
                        "{metres} m, not {expected} m, at {g} g"
                    );
                };
                near(fill_to_raise(12.0, crust, units), 12.0 / lift);
                near(cut_to_lower(12.0, 1e4, 0.0, crust, units), 12.0 / lift);
                // Through 10 m of sediment and 5 m of lava into rock.
                let rock = (12.0 - 10.0 * lift - 5.0 * VOLC_LIFT) / ROCK_LIFT;
                near(cut_to_lower(12.0, 10.0, 5.0, crust, units), 15.0 + rock);
            }
        }
    }

    /// Cover compacts under its own pressure, which a metre of it builds up with gravity.
    #[test]
    fn cover_turns_to_crust_by_pressure() {
        for g in [0.3, 2.0] {
            let units = Units::new(g);
            let depth = units.same_pressure(BURIAL_DEPTH_M);
            let (mut sed, mut thick) = (0.99 * depth, 36.0);
            assert_eq!(bury_deep_cover(&mut sed, &mut thick, 0.2, units), 0.0);
            sed = depth + 500.0;
            let buried = bury_deep_cover(&mut sed, &mut thick, 0.2, units);
            assert!((buried - 100.0).abs() < 0.1, "{buried} m at {g} g");
            assert!((sed - depth - 400.0).abs() < 0.1);
            let crust = (thick - 36.0) * 1000.0;
            assert!((crust - buried * BURIED_ROCK).abs() < 0.1);
        }
    }

    /// Cover turns to rock below 1,000 m at 1 g; the same pressure lies deeper on weak gravity.
    #[test]
    fn cover_turns_to_crust_deeper_on_weak_gravity() {
        for (g, depth) in [(0.3, 3_335.0), (2.0, 500.0)] {
            let buried = |cover: f32| {
                let (mut sed, mut thick) = (cover, 36.0);
                bury_deep_cover(&mut sed, &mut thick, 0.2, Units::new(g))
            };
            assert_eq!(buried(depth - 5.0), 0.0, "above {depth} m at {g} g");
            let below = buried(depth + 500.0);
            assert!((below - 100.0).abs() < 0.2, "{below} m at {g} g");
        }
    }

    /// Cover on land stays too thin to turn to rock, the one thing that gravity decides in a step.
    #[test]
    fn a_step_leaves_the_same_ground_at_any_gravity() {
        let (mesh, mut start) = young_world();
        start.sed.fill(0.0);
        start.strata.fill(Column::default());
        start.water_volume *= 0.1;
        for c in (0..mesh.len()).filter(|&c| !is_cont(start.crust[c])) {
            start.thick[c] = UNERODED_CRUST_KM + 0.05;
        }
        let steps = steps_by_gravity(&start, &mesh);
        let (_, earth) = &steps[1];
        let worn = (0..mesh.len()).filter(|&c| start.thick[c] - earth.thick[c] > 0.04);
        assert!(worn.count() > 1000);
        for (g, st) in &steps {
            assert!(st.surf == earth.surf, "another surface at {g} g");
            assert!(st.thick == earth.thick, "other crust at {g} g");
            assert!(st.sed == earth.sed, "other cover at {g} g");
        }
    }

    #[test]
    fn hillslopes_smooth_without_overshooting() {
        let mesh = SphereMesh::build(2_000, Key::from_seed("hillslope"), 0.5, 1);
        let h: Vec<f32> = (0..mesh.len())
            .map(|c| if c % 3 == 0 { 900.0 } else { 100.0 })
            .collect();
        for k in [0.01, 0.13, 0.7, 4.0] {
            let change = hillslope(&mesh, &h, 0.0, k, &vec![f32::INFINITY; h.len()]);
            let moved: f64 = change.iter().map(|&d| f64::from(d)).sum();
            assert!(moved.abs() < 1.0, "{moved} m made at k = {k}");
            for (c, (&height, &d)) in h.iter().zip(&change).enumerate() {
                let after = height + d;
                assert!(
                    (99.9..=900.1).contains(&after),
                    "cell {c} at {after} m, k = {k}"
                );
            }
        }
    }

    #[test]
    fn hillslopes_leave_the_sea_floor_alone() {
        let mesh = SphereMesh::build(2_000, Key::from_seed("hillslope"), 0.5, 1);
        let h: Vec<f32> = (0..mesh.len()).map(|c| (c % 7) as f32 * 100.0).collect();
        let change = hillslope(&mesh, &h, 250.0, 2.0, &vec![f32::INFINITY; h.len()]);
        assert!((0..mesh.len()).all(|c| h[c] >= 250.0 || change[c] == 0.0));
    }

    #[test]
    fn a_planet_without_water_has_no_sea() {
        let (h, area) = ([-5000.0, 20.0, 300.0], [1.0; 3]);
        for previous in [-5001.0, 9000.0] {
            let level = solve_sea_level(&h, &area, 0.0, previous);
            assert!(level.is_finite() && level < -5000.0, "level {level}");
        }
    }

    #[test]
    fn deep_cover_lithifies_with_mass_conserved() {
        let (mut sed, mut thick) = (3000.0f32, 36.0f32);
        let mass = |sed: f32, thick: f32| {
            f64::from(sed) * f64::from(BURIED_ROCK) + f64::from(thick) * 1000.0
        };
        let m0 = mass(sed, thick);
        let mut surface = 0.0f64;
        for _ in 0..1000 {
            let x = lithify_deep_cover(&mut sed, &mut thick, 0.01);
            surface -= f64::from(x * (SED_LIFT - ROCK_LIFT * BURIED_ROCK));
        }
        assert!((mass(sed, thick) / m0 - 1.0).abs() < 1e-4);
        assert!((sed - BURIAL_DEPTH_M).abs() < 1.0, "cover left {sed}");
        // ≈ 2 km of loose cover turned to 1.8 km of crust: the surface drops ≈ 330 m.
        assert!(
            (-360.0..-300.0).contains(&surface),
            "surface change {surface}"
        );
        // Shallow cover is untouched.
        let (mut s, mut t) = (BURIAL_DEPTH_M - 1.0, 35.0f32);
        assert_eq!(lithify_deep_cover(&mut s, &mut t, 1.0), 0.0);
        assert_eq!((s, t), (BURIAL_DEPTH_M - 1.0, 35.0));
    }

    #[test]
    fn finished_geology_carries_surface_fields() {
        let c = cfg();
        let mut h = History::new(&c);
        h.run(0, 30.0, &Ctx::silent()).unwrap();
        let w = h.finish_terrain(0, 30.0, &c);
        let g = w.geology.as_ref().unwrap();
        let n = w.mesh.len();
        for f in [
            &g.relief_m,
            &g.sediment_m,
            &g.erodibility,
            &g.uplift_recent_m,
            &g.exhumation_m,
            &g.lith_top_m,
            &g.weak_below_m,
            &g.karst_myr,
        ] {
            assert_eq!(f.len(), n);
            assert!(f.iter().all(|v| v.is_finite()));
        }
        assert!(g.erodibility.iter().all(|&e| (0.1..=1.0).contains(&e)));
        // Noise-only worlds get defaults for the same fields.
        let nw = crate::terrain::noise_world(&c);
        let ng = nw.geology.as_ref().unwrap();
        assert_eq!(ng.erodibility.len(), nw.mesh.len());
        assert_eq!(ng.relief_m.len(), nw.mesh.len());
    }

    #[test]
    fn mantle_sources_keep_their_height() {
        let (swells, sags): (Vec<f64>, Vec<f64>) = (0..500u64)
            .flat_map(|seed| blobs(seed, 100.0 * (seed % 20) as f64))
            .map(|source| source.amp)
            .partition(|&height| height > 0.0);
        let mean = |heights: &[f64]| heights.iter().sum::<f64>() / heights.len() as f64;
        let highest = swells.iter().copied().fold(0.0, f64::max);
        let deepest = sags.iter().copied().fold(0.0, f64::min);
        assert!((950.0..=1000.0).contains(&highest), "{highest:.0} m");
        assert!((-900.0..=-850.0).contains(&deepest), "{deepest:.0} m");
        assert!((mean(&swells) - 490.0).abs() < 15.0, "{:.0}", mean(&swells));
        assert!((mean(&sags) + 325.0).abs() < 20.0, "{:.0}", mean(&sags));
    }

    #[test]
    fn mantle_swell_is_mean_zero() {
        let points = crate::mesh::fibonacci(20_000, Key(7), 0.0);
        for seed in [1u64, 42, 9001] {
            for t in [0.0, 500.0, 1500.0] {
                let field = MantleField::at(seed, t);
                let mean = points.iter().map(|&p| field.swell(p)).sum::<f64>() / 20_000.0;
                assert!(
                    mean.abs() < 20.0,
                    "seed {seed} at {t} Myr: mean {mean:.1} m"
                );
            }
        }
    }

    #[test]
    fn hotspot_swell_rises_and_subsides_with_the_plume() {
        let h = History::new(&cfg());
        let st = &h.branches[0].head;
        let height = |p: &volcanism::Plume, t: f64| hotspot_height(p.envelope(t));
        for p in volcanism::plumes(st, 1000.0) {
            let death = p.born_myr + p.life_myr;
            let samples = (p.life_myr / 2.0) as usize;
            let peak = (0..samples)
                .map(|k| height(&p, p.born_myr + 2.0 * k as f64))
                .fold(0.0, f64::max);
            assert!(peak > 300.0 && peak <= 1500.0, "peak {peak:.0} m");
            assert_eq!(height(&p, p.born_myr - 1.0), 0.0);
            assert_eq!(height(&p, death + 1.0), 0.0);
            let last = height(&p, death - 2.0);
            assert!(
                last < 0.35 * peak,
                "a swell of {peak:.0} m still stands {last:.0} m high when its plume dies"
            );
            let steepest = (0..=(0.4 * p.life_myr * 4.0) as usize)
                .map(|k| death - 0.25 * k as f64)
                .map(|t| height(&p, t - 2.0) - height(&p, t))
                .fold(0.0, f64::max);
            assert!(
                steepest < 450.0,
                "a swell of {peak:.0} m sinks {steepest:.0} m in one step while its plume wanes"
            );
        }
    }

    #[test]
    fn each_source_of_dynamic_topography_shows_at_its_own_strength() {
        let h = History::new(&cfg());
        let mesh = &h.mesh;
        let mut st = h.branches[0].head.clone();
        let t = 300.0;
        let field = MantleField::at(st.dyn_seed, t);
        let plumes = volcanism::plumes(&st, t);
        assert!(
            plumes
                .iter()
                .any(|p| p.envelope(t) > 0.0 && p.envelope(t) < 0.5 * p.strength),
            "needs a plume well below its full strength"
        );
        let hot: Vec<(Vec3, f64)> = plumes
            .iter()
            .map(|p| {
                let height = (900.0 * math::cbrt(p.envelope(t))).min(1500.0);
                (p.pos_at(t), height)
            })
            .collect();
        for (crust, mantle_share, hotspot_share) in [
            (CrustType::Oceanic, 1.0, 1.0),
            (CrustType::Continental, 0.4, 0.6),
            (CrustType::Rift, 0.4, 0.6),
            (CrustType::VolcanicArc, 0.4, 0.6),
            (CrustType::Orogen, 0.5, 0.6),
            (CrustType::Craton, 0.25, 0.6),
        ] {
            st.crust.fill(crust as u8);
            for insulation in [0.0f32, 0.5, 1.0] {
                st.blanket = vec![insulation; mesh.len()];
                let blanket = 450.0 * f64::from(insulation * insulation);
                let shown = dynamic_topography(&st, mesh, t);
                for (c, &p) in mesh.points.iter().enumerate() {
                    let expected = mantle_share * field.swell(p)
                        + hotspot_share * hotspot_swell(&hot, p)
                        + blanket;
                    assert!(
                        (shown[c] - expected).abs() < 1e-6,
                        "{crust:?} cell {c}: {:.0} m, not {expected:.0} m",
                        shown[c]
                    );
                }
            }
        }
        for g in [0.5f32, 1.0, 2.0] {
            let mut height = |insulation: f32| {
                st.blanket = vec![insulation; mesh.len()];
                equilibrium(&st, mesh, t)
            };
            let (bare, warmed) = (height(0.0), height(1.0));
            for (low, high) in bare.iter().zip(&warmed) {
                let lift = high - low;
                assert!(
                    (lift - 450.0 / DEFAULT_GRAVITY).abs() < 0.1,
                    "{lift:.1} m at {g} g"
                );
            }
        }
    }

    #[test]
    fn lithosphere_filters_the_swell() {
        let c = cfg();
        let mut h = History::new(&c);
        let mut t = 0.0;
        while t < 500.0 {
            t += 50.0;
            h.run(0, t, &Ctx::silent()).unwrap();
            let st = &h.branches[0].head;
            let field = MantleField::at(st.dyn_seed, t);
            for (c, &p) in h.mesh.points.iter().enumerate() {
                let swell = (swell_expression(st.crust[c]) * field.swell(p)).abs();
                let cap = match CrustType::from_u8(st.crust[c]) {
                    CrustType::Oceanic => 1000.0,
                    CrustType::Orogen => 500.0,
                    _ => 400.0,
                };
                assert!(swell <= cap, "cell {c} at {t} Myr: swell {swell:.0} m");
                let b = f64::from(st.blanket[c]);
                assert!(BLANKET_M * b * b <= 450.0);
            }
        }
    }
}
