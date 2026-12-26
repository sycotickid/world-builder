//! Magmatism during the plate history (SPEC §6.2 step 6, §6.8b): where magma reaches the
//! surface, how much, and how silicic it is. Volcanic landforms on the finished map
//! (calderas, arcs, shields, island and seamount chains, flood basalts) are *detected*
//! from the fields this leaves on each crust parcel, not placed.
//!
//! Sources, every history step:
//! * **Arcs:** flux melting where the slab reaches ≈ 100 km depth, so the volcanic front
//!   stands 2–3 cells (≈ 150–350 km) behind the trench. Output scales with convergence
//!   rate; a flat slab shuts the arc off. Continental arcs on thick crust erupt silicic
//!   magma (ignimbrite flare-ups, Altiplano–Puna); intra-oceanic arcs are basaltic andesite.
//! * **Mantle plumes:** nearly fixed in the mantle frame while plates move over them, so
//!   each plume leaves an age-progressive track (Hawaii–Emperor). Under ocean they build
//!   basalt shields and seamounts on an underplated swell; under thick continental
//!   lithosphere output is smaller and rhyolitic (Yellowstone–Snake River Plain). Plumes are
//!   born throughout the history (mostly around two antipodal generation zones), wax, pulse
//!   and die; each new plume's head floods ≈ 1000 km with basalt in a few Myr (continental
//!   traps, Deccan) or thickens oceanic crust into a plateau (Ontong Java).
//! * **Continental rifts:** modest bimodal volcanism on stretching crust (East Africa).
//!
//! Mid-ocean ridges make all ocean crust, so they are not tracked as a pile.
//!
//! The volcanic pile (`Volc::pile`) is a load on the lithosphere: the surface stands on it,
//! flexurally compensated (a moat around a narrow edifice, Airy-like under a broad
//! plateau; `surface::equilibrium`), and it erodes like any rock (basalt flows harder than
//! tuff; `surface::erodibility_of`). Parcels carry the pile with the plate, so old edifices
//! drift off the plume, subside with ageing ocean floor (guyots) and wear down.

use crate::math::{self, Vec3};
use crate::mesh::SphereMesh;
use crate::rng::Key;

use super::sim::{EventKind, SimParams, SimState, TectonicEvent};
use super::strata::Lith;
use super::surface::BASALT_MAX;
use super::{CrustType, is_cont};

/// Dominant magma source of a parcel's volcanic pile.
#[repr(u8)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    None = 0,
    Arc = 1,
    Hotspot = 2,
    Rift = 3,
    /// Plume-head flood basalt (continental traps or oceanic plateau).
    FloodBasalt = 4,
}

impl Source {
    pub fn from_u8(v: u8) -> Self {
        match v {
            1 => Self::Arc,
            2 => Self::Hotspot,
            3 => Self::Rift,
            4 => Self::FloodBasalt,
            _ => Self::None,
        }
    }
}

/// Volcanic state of one crust parcel (advected with the plate).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Volc {
    /// Volcanic pile thickness above the crust (m): edifices, flows, ignimbrite sheets.
    pub pile: f32,
    /// Silicic part of the pile (m): rhyolite, dacite and tuff.
    pub silicic: f32,
    /// Recent eruption rate (m/Myr, exponentially weighted over ≈ 4 Myr).
    pub flux: f32,
    /// Silicic share of the recent eruption rate (0…1).
    pub flux_silicic: f32,
    /// Time since the parcel last erupted (Myr).
    pub since: f32,
    /// `Source as u8` that built most of the pile.
    pub source: u8,
}

impl Volc {
    /// A parcel that has never erupted.
    pub const NONE: Volc = Volc {
        pile: 0.0,
        silicic: 0.0,
        flux: 0.0,
        flux_silicic: 0.0,
        since: NEVER_MYR,
        source: Source::None as u8,
    };
}

impl Default for Volc {
    fn default() -> Self {
        Self::NONE
    }
}

/// `Volc::since` of a parcel that never erupted (Myr).
pub const NEVER_MYR: f32 = 10_000.0;

/// Arc eruption rate at 5 cm/yr convergence (m/Myr, cell mean of the volcanic front:
/// ≈ 3–4 km³ per km of arc per Myr spread over a front two cells wide).
pub const ARC_RATE: f32 = 14.0;
/// Continental rift eruption rate (m/Myr).
const RIFT_RATE: f32 = 8.0;
/// Plume-tail eruption rate at the plume axis, oceanic lithosphere (m/Myr).
const PLUME_RATE: f64 = 800.0;
/// Plume-tail melting radius (km).
const PLUME_R_KM: f64 = 160.0;
/// Share of plume melt that erupts through thick continental lithosphere (the rest
/// stalls as intrusions and melts crust: silicic).
const CONT_LID: f64 = 0.25;
/// Plume-head phase after a plume arrives (Myr), radius (km), eruption rate at the axis
/// (m/Myr) and oceanic crust thickening rate (km/Myr).
const HEAD_MYR: f64 = 4.0;
const HEAD_R_KM: f64 = 1000.0;
const HEAD_RATE: f64 = 520.0;
const HEAD_THICKEN: f64 = 2.5;
/// Thickest ocean crust a plume head builds (km).
const HEAD_CRUST_MAX: f32 = 32.0;
/// Underplating beneath an oceanic plume track (km/Myr at the axis) and its ceiling (km).
const UNDERPLATE: f64 = 1.0;
const UNDERPLATE_MAX: f32 = 10.0;
/// Tallest pile a cell holds (m); excess spills onto the flanks.
const PILE_MAX: f32 = 7000.0;
/// E-folding time of the recent-flux memory (Myr).
const FLUX_MYR: f64 = 4.0;
/// Least eruption rate (m/Myr) over a step that counts as activity: 10 m in a default
/// 2 Myr step, the same rate at any step length.
const ACTIVE_RATE: f32 = 5.0;
/// Time (Myr) over which an extinct pile on continental crust is absorbed into the crust
/// column (buried, intruded, metamorphosed; its load relaxes to isostatic compensation).
const MATURE_MYR: f64 = 60.0;
/// Extinct for this long (Myr) before a continental pile starts to mature.
const MATURE_AFTER: f32 = 10.0;

/// Mean interval between plume births at `mantle_heat` 1 (Myr): between the long-run
/// average of one large igneous province per ≈ 20 Myr since 2.8 Ga (Bryan & Ernst 2008;
/// Ernst 2014) and the Phanerozoic rate of one per ≈ 13 Myr.
pub const MEAN_INTERVAL_MYR: f64 = 18.0;
/// Mantle heat the birth process is thinned from (`SimParams` clamps mantle heat to 4).
const HEAT_MAX: f64 = 4.0;
/// Plume life (Myr), log-uniform: hotspot tracks last ≈ 50–150 Myr, some longer
/// (Hawaii–Emperor ≥ 80 Myr, Kerguelen ≈ 120 Myr, Tristan ≈ 130 Myr).
const LIFE_MIN_MYR: f64 = 70.0;
const LIFE_MAX_MYR: f64 = 350.0;
/// Relative buoyancy flux, log-uniform: catalogued hotspots span ≈ 20× (Sleep 1990).
const STRENGTH_MIN: f64 = 0.2;
const STRENGTH_MAX: f64 = 4.0;
/// Share of births in the plume generation zones over the edges of the two antipodal
/// large low-shear-velocity provinces (Burke et al. 2008; Torsvik et al. 2010); the rest
/// rise anywhere.
const PGZ_SHARE: f64 = 0.7;
/// Angular radius of a generation-zone ring around its province centre (degrees), its
/// spread and the jitter of a birth site off the ring.
const PGZ_RING_DEG: f64 = 28.0;
const PGZ_SPREAD_DEG: f64 = 4.0;
const PGZ_JITTER_DEG: f64 = 5.0;
/// A birth site within this angle of a ring counts as a generation-zone plume (degrees).
const PGZ_BAND_DEG: f64 = 10.0;
/// Slow plume drift in the mantle frame, as surface speed on an Earth-sized planet (cm/yr).
const DRIFT_MIN_CM: f64 = 0.2;
const DRIFT_MAX_CM: f64 = 1.5;
/// Time (Myr) for a new plume's tail to reach full flux after the head.
const RAMP_MYR: f64 = 5.0;
/// Tail flux pulses: baseline, and two bumps of amplitude 0.5–2 and width 5–15 Myr.
const PULSE_BASE: f64 = 0.6;
/// Tail envelope below which a plume counts as extinct.
const ACTIVE_ENVELOPE: f64 = 0.05;

/// A mantle plume: born at a point in the mantle frame, drifting slowly while plates move
/// over it, with a finite life and a flux that waxes and wanes.
#[derive(Clone, Copy, Debug)]
pub struct Plume {
    /// Site at birth (mantle frame).
    pub pos0: Vec3,
    pub drift_axis: Vec3,
    pub drift_rad_per_myr: f64,
    /// Birth time (Myr). Plumes active when the history starts have a negative birth time.
    pub born_myr: f64,
    pub life_myr: f64,
    /// Relative buoyancy flux (log-uniform 0.2…4).
    pub strength: f64,
    /// Flux pulses: centre age (Myr), width (Myr), amplitude.
    pub pulses: [(f64, f64, f64); 2],
    /// Whether the plume arrives during the history with a flood-basalt head.
    pub head: bool,
    /// Whether the plume rose in a generation zone.
    pub pgz: bool,
    /// Schedule index: initial plumes first, then births in order.
    pub index: u64,
}

impl Plume {
    /// Position at time `t` (Myr). Plumes active at the start drift from time 0.
    pub fn pos_at(&self, t: f64) -> Vec3 {
        let since = (t - self.born_myr.max(0.0)).max(0.0);
        math::normalize(math::rotate(
            self.pos0,
            self.drift_axis,
            self.drift_rad_per_myr * since,
        ))
    }

    /// Tail flux relative to a plume of strength 1 at time `t` (0 before birth and after
    /// death): ramp-up after the head, waning over the last 40 % of the life, pulses.
    pub fn envelope(&self, t: f64) -> f64 {
        let age = t - self.born_myr;
        if !(0.0..self.life_myr).contains(&age) {
            return 0.0;
        }
        let ramp = if self.head {
            math::smoothstep(0.0, RAMP_MYR, age)
        } else {
            1.0
        };
        let fade = 1.0 - math::smoothstep(0.6 * self.life_myr, self.life_myr, age);
        let pulse = PULSE_BASE
            + self
                .pulses
                .iter()
                .map(|&(c, w, a)| a * math::exp(-math::sq((age - c) / w)))
                .sum::<f64>();
        self.strength * ramp * fade * pulse
    }

    /// Head radius (km): ≈ 1000 km for strength 1, flattened beneath the lithosphere
    /// (Griffiths & Campbell 1990).
    pub fn head_radius_km(&self) -> f64 {
        HEAD_R_KM * math::pow(self.strength, 0.375)
    }

    /// Head eruption rate at the axis (m/Myr).
    pub fn head_rate(&self) -> f64 {
        HEAD_RATE * math::pow(self.strength, 0.75)
    }

    /// Erupted head volume (km³): the bell-shaped sheet holds a third of its axial
    /// thickness over the disc. Volume grows as strength^1.5, so strengths 0.2–4 give
    /// ≈ 2 × 10⁵ – 2 × 10⁷ km³, the range of large igneous provinces (Coffin & Eldholm 1994).
    pub fn head_volume_km3(&self) -> f64 {
        let r = self.head_radius_km();
        std::f64::consts::PI * r * r / 3.0 * self.head_rate() * HEAD_MYR / 1000.0
    }
}

/// Log-uniform draw between `lo` and `hi` from `u` in [0, 1).
fn log_uniform(lo: f64, hi: f64, u: f64) -> f64 {
    lo * math::exp(u * math::ln(hi / lo))
}

/// Uniform point on the sphere from two units.
fn sphere_point(u: f64, v: f64) -> Vec3 {
    let z = 2.0 * u - 1.0;
    let r = math::sqrt((1.0 - z * z).max(0.0));
    let phi = std::f64::consts::TAU * v;
    [r * math::cos(phi), r * math::sin(phi), z]
}

/// Centres of the two antipodal plume generation zones (degree-2 lower-mantle upwellings).
pub fn pgz_centres(st: &SimState) -> [Vec3; 2] {
    let k = Key(st.dyn_seed).derive("llsvp");
    let l = sphere_point(k.unit(0, 0, 0), k.unit(0, 1, 0));
    [l, math::scale(l, -1.0)]
}

/// Whether `p` lies within `PGZ_BAND_DEG` of a generation-zone ring.
pub fn in_pgz(centres: &[Vec3; 2], p: Vec3) -> bool {
    centres
        .iter()
        .any(|&c| (math::angle(c, p).to_degrees() - PGZ_RING_DEG).abs() <= PGZ_BAND_DEG)
}

/// Strength, drift and pulses of plume `i` with life `life` on key `k` (channels 11…).
fn traits(k: Key, i: u64, pos0: Vec3, life: f64) -> (f64, Vec3, f64, [(f64, f64, f64); 2]) {
    let strength = log_uniform(STRENGTH_MIN, STRENGTH_MAX, k.unit(i, 11, 0));
    let dir = sphere_point(k.unit(i, 12, 0), k.unit(i, 13, 0));
    let axis = math::cross(pos0, dir);
    let axis = if math::len(axis) < 1e-9 {
        math::tangent_basis(pos0).0
    } else {
        math::normalize(axis)
    };
    let cm = DRIFT_MIN_CM + (DRIFT_MAX_CM - DRIFT_MIN_CM) * k.unit(i, 14, 0);
    let drift = super::cm_per_yr_to_rad_per_myr(cm, crate::config::EARTH_RADIUS_KM);
    let pulse = |j: u64| {
        (
            life * (0.1 + 0.8 * k.unit(i, 15 + 3 * j, 0)),
            5.0 + 10.0 * k.unit(i, 16 + 3 * j, 0),
            0.5 + 1.5 * k.unit(i, 17 + 3 * j, 0),
        )
    };
    (strength, axis, drift, [pulse(0), pulse(1)])
}

/// Birth site of birth `i`: a generation-zone ring or anywhere (channels 2…9).
fn birth_site(k: Key, i: u64, centres: &[Vec3; 2]) -> (Vec3, bool) {
    if k.unit(i, 2, 0) >= PGZ_SHARE {
        return (sphere_point(k.unit(i, 3, 0), k.unit(i, 4, 0)), false);
    }
    let c = centres[usize::from(k.unit(i, 5, 0) >= 0.5)];
    let (e1, e2) = math::tangent_basis(c);
    let rho = (PGZ_RING_DEG + PGZ_SPREAD_DEG * k.signed(i, 6, 0)).to_radians();
    let az = std::f64::consts::TAU * k.unit(i, 7, 0);
    let dir = math::add(
        math::scale(e1, math::cos(az)),
        math::scale(e2, math::sin(az)),
    );
    let ring = math::add(
        math::scale(c, math::cos(rho)),
        math::scale(dir, math::sin(rho)),
    );
    let (t1, t2) = math::tangent_basis(ring);
    let jit = PGZ_JITTER_DEG.to_radians() * k.unit(i, 8, 0);
    let ja = std::f64::consts::TAU * k.unit(i, 9, 0);
    let off = math::add(
        math::scale(t1, math::cos(ja)),
        math::scale(t2, math::sin(ja)),
    );
    (
        math::normalize(math::add(ring, math::scale(off, jit))),
        true,
    )
}

/// The plume schedule up to time `t` (Myr), in index order: a pure function of the
/// hotspot list, the mantle seed, the mantle heat and the secular-cooling clock, so it does
/// not depend on the time step, quality or checkpoints.
///
/// * The `hotspot_count` plumes of the initial state are mid-life when the history starts
///   (a stationary sample: length-biased lives, uniform age) and die off through it; they
///   have no head.
/// * New plumes are born by a Poisson process keyed by birth index (candidate `k` arrives
///   an exponential interval after candidate `k − 1`), thinned by mantle heat × vigour at
///   the birth time: on average one every `MEAN_INTERVAL_MYR / (mantle_heat × vigour)`. Each arrives with a flood-basalt head.
pub fn plumes(st: &SimState, t: f64) -> Vec<Plume> {
    let ki = Key(st.dyn_seed).derive("plumes");
    let mut out: Vec<Plume> = st
        .hotspots
        .iter()
        .enumerate()
        .map(|(i, &pos0)| {
            let i = i as u64;
            // Plumes alive at a random moment are biased to long lives: for log-uniform
            // lives the length-biased draw is uniform.
            let life = LIFE_MIN_MYR + (LIFE_MAX_MYR - LIFE_MIN_MYR) * ki.unit(i, 10, 0);
            let (strength, drift_axis, drift, pulses) = traits(ki, i, pos0, life);
            Plume {
                pos0,
                drift_axis,
                drift_rad_per_myr: drift,
                born_myr: -(1.0 - ki.unit(i, 1, 0)) * life,
                life_myr: life,
                strength,
                pulses,
                head: false,
                pgz: false,
                index: i,
            }
        })
        .collect();
    let kb = Key(st.dyn_seed).derive("plume-births");
    let centres = pgz_centres(st);
    let first = st.hotspots.len() as u64;
    let mut born = 0.0;
    for k in 0u64.. {
        born += -math::ln(1.0 - kb.unit(k, 0, 0)) * MEAN_INTERVAL_MYR / HEAT_MAX;
        if born > t {
            break;
        }
        let accept = st.mantle_heat * st.mantle_clock.vigour_at(born) / HEAT_MAX;
        if kb.unit(k, 1, 0) >= accept.clamp(0.0, 1.0) {
            continue;
        }
        let (pos0, pgz) = birth_site(kb, k, &centres);
        let life = log_uniform(LIFE_MIN_MYR, LIFE_MAX_MYR, kb.unit(k, 10, 0));
        let (strength, drift_axis, drift, pulses) = traits(kb, k, pos0, life);
        out.push(Plume {
            pos0,
            drift_axis,
            drift_rad_per_myr: drift,
            born_myr: born,
            life_myr: life,
            strength,
            pulses,
            head: true,
            pgz,
            index: first + k,
        });
    }
    out
}

/// Positions and tail envelopes of the plumes active at time `t` (Myr).
pub fn active_plumes(st: &SimState, t: f64) -> Vec<(Vec3, f64)> {
    plumes(st, t)
        .into_iter()
        .filter_map(|p| {
            let e = p.envelope(t);
            (e > ACTIVE_ENVELOPE).then(|| (p.pos_at(t), e))
        })
        .collect()
}

/// Positions of the plumes active at time `t` (Myr).
pub fn active_hotspots(st: &SimState, t: f64) -> Vec<Vec3> {
    active_plumes(st, t).into_iter().map(|p| p.0).collect()
}

/// Plume and large-igneous-province statistics of a history from 0 to `t1` (Myr), read
/// from the schedule.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PlumeStats {
    pub span_myr: f64,
    /// Plume heads (large igneous provinces) that arrived in the span.
    pub heads: usize,
    /// Heads per 100 Myr.
    pub lip_per_100myr: f64,
    /// Median count of active plumes, sampled every 10 Myr from `t0`.
    pub active_median: f64,
    /// Active plumes at the end.
    pub active_end: usize,
    /// Median age of the plumes active at the end (Myr; plumes older than the history
    /// count from their birth before it).
    pub active_age_median_myr: f64,
    /// log₁₀(largest / smallest head volume).
    pub volume_span_decades: f64,
    pub volume_min_km3: f64,
    pub volume_max_km3: f64,
    /// Share of heads that rose in a generation zone.
    pub pgz_head_share: f64,
    /// Strongest / weakest tail strength among all plumes in the span.
    pub strength_span: f64,
}

fn median(mut v: Vec<f64>) -> f64 {
    if v.is_empty() {
        return f64::NAN;
    }
    v.sort_by(f64::total_cmp);
    let m = v.len() / 2;
    if v.len() % 2 == 1 {
        v[m]
    } else {
        0.5 * (v[m - 1] + v[m])
    }
}

/// Statistics of the plume schedule of `st` over 0…`t1`, with the active count sampled
/// from `t0`.
pub fn plume_stats(st: &SimState, t0: f64, t1: f64) -> PlumeStats {
    let all = plumes(st, t1);
    let heads: Vec<&Plume> = all.iter().filter(|p| p.head).collect();
    let vols: Vec<f64> = heads.iter().map(|p| p.head_volume_km3()).collect();
    let (vmin, vmax) = vols
        .iter()
        .fold((f64::INFINITY, 0.0f64), |(a, b), &v| (a.min(v), b.max(v)));
    let samples = ((t1 - t0) / 10.0).floor().max(0.0) as usize;
    let counts: Vec<f64> = (0..=samples)
        .map(|i| {
            let t = t0 + 10.0 * i as f64;
            all.iter()
                .filter(|p| p.envelope(t) > ACTIVE_ENVELOPE)
                .count() as f64
        })
        .collect();
    let active: Vec<&Plume> = all
        .iter()
        .filter(|p| p.envelope(t1) > ACTIVE_ENVELOPE)
        .collect();
    let (smin, smax) = all.iter().fold((f64::INFINITY, 0.0f64), |(a, b), p| {
        (a.min(p.strength), b.max(p.strength))
    });
    let span = t1.max(1e-9);
    PlumeStats {
        span_myr: t1,
        heads: heads.len(),
        lip_per_100myr: 100.0 * heads.len() as f64 / span,
        active_median: median(counts),
        active_end: active.len(),
        active_age_median_myr: median(active.iter().map(|p| t1 - p.born_myr).collect()),
        volume_span_decades: if vols.len() > 1 {
            math::log10(vmax / vmin)
        } else {
            f64::NAN
        },
        volume_min_km3: vmin,
        volume_max_km3: vmax,
        pgz_head_share: if heads.is_empty() {
            f64::NAN
        } else {
            heads.iter().filter(|p| p.pgz).count() as f64 / heads.len() as f64
        },
        strength_span: smax / smin,
    }
}

/// `max(0, 1 − x²)²` for `x2` = x².
#[inline]
fn bell(x2: f64) -> f64 {
    let t = (1.0 - x2).max(0.0);
    t * t
}

/// Cells within `rad_km` of `pos` (BFS from the nearest cell), with their distance (km).
fn cells_within(mesh: &SphereMesh, pos: Vec3, rad_km: f64, radius_km: f64) -> Vec<(usize, f64)> {
    let start = mesh.nearest(pos, None) as usize;
    let d0 = math::angle(mesh.points[start], pos) * radius_km;
    let mut out = vec![(start, d0)];
    let mut seen = std::collections::BTreeSet::from([start]);
    let mut i = 0;
    while i < out.len() {
        let c = out[i].0;
        i += 1;
        for &j in mesh.neighbors(c) {
            let j = j as usize;
            if !seen.insert(j) {
                continue;
            }
            let d = math::angle(mesh.points[j], pos) * radius_km;
            if d < rad_km {
                out.push((j, d));
            }
        }
    }
    out
}

/// Accumulates eruption sources for one step.
struct Supply {
    /// Eruption rate (m/Myr).
    rate: Vec<f32>,
    /// Silicic eruption rate (m/Myr).
    sil: Vec<f32>,
    /// Rate per source, to pick the dominant one.
    by_src: Vec<[f32; 5]>,
    /// Basaltic eruption rate from plumes, plume heads and rifts (m/Myr): on a continent
    /// it spreads as flood lava and is laid down in the strata (`strata::Lith::Basalt`).
    flood: Vec<f32>,
}

impl Supply {
    fn add(&mut self, c: usize, rate: f32, silicic: f32, src: Source) {
        if rate <= 0.0 {
            return;
        }
        self.rate[c] += rate;
        self.sil[c] += rate * silicic;
        self.by_src[c][src as usize] += rate;
        if src != Source::Arc {
            self.flood[c] += rate * (1.0 - silicic);
        }
    }
}

/// One step of magmatism. `arc_rate` is the arc eruption rate (m/Myr) behind each
/// subduction zone, from the boundary pass of `SimState::interact`.
pub fn step(st: &mut SimState, mesh: &SphereMesh, p: &SimParams, arc_rate: &[f32]) {
    let n = mesh.len();
    let dt = p.dt;
    let t = st.time_myr + dt;
    let units = p.units();
    let mh = p.mantle_heat as f32;
    if st.volc.len() != n {
        st.volc = vec![Volc::NONE; n];
    }
    let mut s = Supply {
        rate: vec![0.0; n],
        sil: vec![0.0; n],
        by_src: vec![[0.0; 5]; n],
        flood: vec![0.0; n],
    };

    // Arcs and rifts.
    for c in 0..n {
        let thick = f64::from(st.thick[c]);
        if arc_rate[c] > 0.0 {
            let sil = if is_cont(st.crust[c]) {
                0.4 + 0.45 * math::smoothstep(36.0, 60.0, thick)
            } else {
                0.12
            };
            s.add(c, arc_rate[c], sil as f32, Source::Arc);
        }
        if st.crust[c] == CrustType::Rift as u8 {
            s.add(c, RIFT_RATE * mh, 0.3, Source::Rift);
        }
    }

    // Mantle plumes: tails build tracks; newly arrived heads flood a wide region.
    let r_km = p.radius_km;
    let heat = math::sqrt(p.mantle_heat);
    for pl in plumes(st, t) {
        let env = pl.envelope(t);
        let pos = pl.pos_at(t);
        if env > 0.0 {
            let k = env * heat;
            for (c, d) in cells_within(mesh, pos, PLUME_R_KM, r_km) {
                let w = bell((d / PLUME_R_KM) * (d / PLUME_R_KM)) * k;
                let thick = f64::from(st.thick[c]);
                if is_cont(st.crust[c]) {
                    // Thick lithosphere: less melt, ponding and crustal melting → rhyolite.
                    let lid = CONT_LID * (1.0 - 0.5 * math::smoothstep(35.0, 50.0, thick));
                    let sil = 0.2 + 0.65 * math::smoothstep(30.0, 42.0, thick);
                    s.add(
                        c,
                        (PLUME_RATE * lid * w) as f32,
                        sil as f32,
                        Source::Hotspot,
                    );
                } else {
                    s.add(c, (PLUME_RATE * w) as f32, 0.03, Source::Hotspot);
                    let up = st.thick[c] + units.load((UNDERPLATE * w * dt) as f32);
                    let ceiling = units.thickened_floor(UNDERPLATE_MAX);
                    st.thick[c] = st.thick[c].max(up.min(ceiling));
                }
            }
        }
        if !pl.head {
            continue;
        }
        // Share of this step inside the head phase [born, born + HEAD_MYR], so the head
        // erupts the same volume whatever the step.
        let overlap = (t.min(pl.born_myr + HEAD_MYR) - (t - dt).max(pl.born_myr)).max(0.0);
        if overlap <= 0.0 {
            continue;
        }
        let head_pos = pl.pos_at(pl.born_myr);
        if pl.born_myr > t - dt {
            let c = mesh.nearest(head_pos, None) as usize;
            let (lat, lon) = math::to_lat_lon(head_pos);
            let plate = st.plate[c];
            st.events.push(TectonicEvent {
                time_myr: pl.born_myr,
                kind: EventKind::LargeIgneousProvince,
                lat,
                lon,
                plates: (plate, plate),
            });
        }
        let share = overlap / dt * heat;
        let rad = pl.head_radius_km();
        let rate = pl.head_rate();
        for (c, d) in cells_within(mesh, head_pos, rad, r_km) {
            let w = bell((d / rad) * (d / rad)) * share;
            s.add(c, (rate * w) as f32, 0.06, Source::FloodBasalt);
            if !is_cont(st.crust[c]) {
                // Oceanic plateau: the head's melt thickens the crust (Ontong Java).
                let thicken = HEAD_THICKEN * rate / HEAD_RATE * w * dt;
                let ceiling = units
                    .thickened_floor(HEAD_CRUST_MAX)
                    .max(st.thick[c].min(HEAD_CRUST_MAX));
                st.thick[c] = (st.thick[c] + units.load(thicken as f32)).min(ceiling);
            }
        }
    }

    // Apply: grow piles, update the recent-flux memory and the eruption clock.
    let decay = math::exp(-dt / FLUX_MYR) as f32;
    let mature = (1.0 - math::exp(-dt / MATURE_MYR)) as f32;
    let dtf = dt as f32;
    let mut spill = vec![0.0f32; n];
    let layered = st.strata.len() == n;
    let mut to_strata = vec![0.0f32; n];
    for c in 0..n {
        let v = &mut st.volc[c];
        let rate = s.rate[c];
        let fsil = if rate > 0.0 { s.sil[c] / rate } else { 0.0 };
        let flux = v.flux * decay + rate * (1.0 - decay);
        v.flux_silicic = if flux > 1e-6 {
            (v.flux_silicic * v.flux * decay + fsil * rate * (1.0 - decay)) / flux
        } else {
            0.0
        };
        v.flux = flux;
        v.since = (v.since + dtf).min(NEVER_MYR);
        if v.pile > 0.0 && v.since > MATURE_AFTER && is_cont(st.crust[c]) {
            let x = v.pile * mature;
            erode(v, x);
            // Arc growth in `SimState::interact` already counts arc magmatism in the crust
            // thickness; other piles (plume tracks, traps, rifts) add to the column.
            if v.source != Source::Arc as u8 {
                st.thick[c] += units.load(x) / 1000.0;
            }
        }
        let add = rate * dtf;
        if add <= 0.0 {
            continue;
        }
        if add >= ACTIVE_RATE * dtf {
            v.since = 0.0;
        }
        // The pile's source: whatever built most of it (new material dominates a thin pile).
        if add > 0.3 * v.pile || v.source == Source::None as u8 {
            let b = &s.by_src[c];
            let mut best = 1;
            for k in 2..5 {
                if b[k] > b[best] {
                    best = k;
                }
            }
            v.source = best as u8;
        }
        // Continental flood lava goes into the strata (up to `surface::BASALT_MAX` thick);
        // the rest (silicic centres, arcs, overfull fields) builds the volcanic pile.
        let mut pile_add = add;
        if layered && is_cont(st.crust[c]) {
            let col = &st.strata[c];
            let have = if col.top() == Lith::Basalt {
                col.top_m()
            } else {
                0.0
            };
            let lava = (s.flood[c] * dtf)
                .min((BASALT_MAX - have).max(0.0))
                .min(add);
            to_strata[c] = lava;
            pile_add -= lava;
        }
        v.pile += pile_add;
        v.silicic += (add * fsil).min(pile_add);
        if v.pile > PILE_MAX {
            let ex = v.pile - PILE_MAX;
            v.silicic *= PILE_MAX / v.pile;
            v.pile = PILE_MAX;
            spill[c] = ex;
        }
    }
    st.basalt_pending = to_strata;
    // Lava and debris shed off overfull edifices onto the flanks.
    for c in 0..n {
        if spill[c] <= 0.0 {
            continue;
        }
        let nb = mesh.neighbors(c);
        let share = spill[c] / nb.len() as f32;
        let src = st.volc[c].source;
        for &j in nb {
            shed_onto(&mut st.volc[j as usize], share, src, dtf);
        }
    }
}

/// Lays `m` metres of lava and debris shed off an erupting edifice onto a flank parcel.
/// The spill comes from this step of `dt` Myr's eruption, so a flank buried at least at
/// `ACTIVE_RATE` was resurfaced now and its eruption clock restarts like the edifice's.
fn shed_onto(v: &mut Volc, m: f32, src: u8, dt: f32) {
    v.pile = (v.pile + m).min(PILE_MAX);
    if v.source == Source::None as u8 {
        v.source = src;
    }
    if m >= ACTIVE_RATE * dt {
        v.since = 0.0;
    }
}

/// Removes `m` metres of eroded rock from the top of the pile; returns what was taken.
#[inline]
pub fn erode(v: &mut Volc, m: f32) -> f32 {
    let take = m.min(v.pile);
    if take > 0.0 {
        let f = 1.0 - take / v.pile;
        v.silicic *= f;
        v.pile -= take;
        if v.pile < 1.0 {
            v.pile = 0.0;
            v.silicic = 0.0;
        }
    }
    take
}

/// Silicic share of a pile (0…1).
#[inline]
pub fn silicic_share(v: &Volc) -> f32 {
    if v.pile > 1.0 {
        (v.silicic / v.pile).clamp(0.0, 1.0)
    } else {
        0.0
    }
}

/// Volcanic rock class of a pile, for erodibility and the inspector:
/// 0 none, 1 basalt, 2 andesite / dacite, 3 rhyolite and tuff.
#[inline]
pub fn rock_class(pile: f32, silicic: f32) -> u8 {
    if pile < 50.0 {
        0
    } else if silicic < 0.25 {
        1
    } else if silicic < 0.55 {
        2
    } else {
        3
    }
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
            seed: "volcanism-test".into(),
            quality: Quality::Draft,
            ..Default::default()
        }
    }

    fn at_gravity(g_rel: f64) -> SimParams {
        SimParams {
            g_rel,
            ..SimParams::from_config(&cfg())
        }
    }

    /// Melt is a true thickness, so the crust gains its load, up to ceilings that are true
    /// thicknesses too.
    #[test]
    fn plume_melt_thickens_ocean_crust_by_its_load() {
        let h = History::new(&cfg());
        let magma = |g_rel: f64| {
            let mut st = h.branches[0].head.clone();
            let p = at_gravity(g_rel);
            for step in 0..100 {
                st.time_myr = f64::from(step) * p.dt;
                super::step(&mut st, &h.mesh, &p, &vec![0.0; h.mesh.len()]);
            }
            st.thick
        };
        let default = cfg().planet.g_rel();
        let earth = magma(default);
        let start = &h.branches[0].head;
        let ocean: Vec<usize> = (0..h.mesh.len())
            .filter(|&c| !is_cont(start.crust[c]) && start.thick[c] == OCEAN_THICKNESS)
            .collect();
        let excess = |thick: &[f32], c: usize| thick[c] - OCEAN_THICKNESS;
        let most = ocean.iter().map(|&c| excess(&earth, c)).fold(0.0, f32::max);
        assert!(most > 5.0, "no plateau: {most} km");
        for g_rel in [0.3, 2.0] {
            let other = magma(g_rel);
            for &c in &ocean {
                let expected = excess(&earth, c) * (g_rel / default) as f32;
                let got = excess(&other, c);
                assert!(
                    (got - expected).abs() < 1e-3,
                    "{got} of {expected} km at {g_rel} g"
                );
            }
        }
    }

    #[test]
    fn a_pile_that_turns_to_crust_adds_its_load() {
        let h = History::new(&cfg());
        let start = &h.branches[0].head;
        let gained = |g_rel: f64| {
            let mut st = start.clone();
            for v in &mut st.volc {
                *v = Volc {
                    pile: 1000.0,
                    since: 50.0,
                    source: Source::Rift as u8,
                    ..Volc::NONE
                };
            }
            super::step(
                &mut st,
                &h.mesh,
                &at_gravity(g_rel),
                &vec![0.0; h.mesh.len()],
            );
            let c = (0..h.mesh.len())
                .find(|&c| is_cont(start.crust[c]) && st.volc[c].since > 50.0)
                .unwrap();
            (st.thick[c] - start.thick[c]) * 1000.0
        };
        let default = cfg().planet.g_rel();
        let earth = gained(default);
        assert!(earth > 10.0, "{earth} m");
        for g_rel in [0.3, 2.0] {
            let expected = earth * (g_rel / default) as f32;
            assert!((gained(g_rel) - expected).abs() < 0.1, "at {g_rel} g");
        }
    }

    #[test]
    fn plume_schedule_is_deterministic_and_staggered() {
        let h = History::new(&cfg());
        let st = &h.branches[0].head;
        let a = plumes(st, 3000.0);
        let b = plumes(st, 3000.0);
        assert_eq!(a.len(), b.len());
        for (x, y) in a.iter().zip(&b) {
            assert_eq!(x.born_myr.to_bits(), y.born_myr.to_bits());
            assert_eq!(x.strength.to_bits(), y.strength.to_bits());
            assert_eq!(x.pos_at(1234.5), y.pos_at(1234.5));
            assert!((STRENGTH_MIN..STRENGTH_MAX).contains(&x.strength));
            assert!((LIFE_MIN_MYR..LIFE_MAX_MYR).contains(&x.life_myr));
        }
        // The initial plumes are mid-life at the start and have no head; births follow in
        // time order, each with a head.
        let n0 = st.hotspots.len();
        assert!(a[..n0].iter().all(|p| !p.head && p.born_myr <= 0.0));
        assert!(a[n0..].iter().all(|p| p.head && p.born_myr > 0.0));
        assert!(a[n0..].windows(2).all(|w| w[0].born_myr < w[1].born_myr));
        // A shorter schedule is a prefix of a longer one.
        let short = plumes(st, 500.0);
        assert!(short.iter().zip(&a).all(|(x, y)| x.index == y.index));
        assert!(!active_hotspots(st, 0.0).is_empty());
        assert!(active_hotspots(st, 0.0).len() <= n0);
        // The initial plumes all die out.
        assert!(
            a[..n0]
                .iter()
                .all(|p| p.envelope(p.born_myr + p.life_myr) == 0.0)
        );
    }

    #[test]
    fn plume_births_match_earth_cadence_and_spread() {
        let h = History::new(&cfg());
        let st = &h.branches[0].head;
        let s = plume_stats(st, 0.0, 3000.0);
        // Poisson 99 % interval for one birth per 18 Myr over 3000 Myr (mean 167).
        assert!((134..=200).contains(&s.heads), "{} heads", s.heads);
        assert!(s.strength_span >= 15.0, "strength span {}", s.strength_span);
        assert!(s.volume_span_decades >= 1.5, "{s:?}");
        assert!(s.pgz_head_share >= 0.6, "{s:?}");
        for t in [1000.0, 2000.0, 3000.0] {
            let n = active_hotspots(st, t).len();
            assert!((5..=18).contains(&n), "{n} active plumes at {t} Myr");
        }
        // Mantle heat thins the same candidate births: a cooler mantle keeps a subset.
        let mut cool = st.clone();
        cool.mantle_heat = 0.5;
        let hot = plumes(st, 3000.0);
        let few = plumes(&cool, 3000.0);
        assert!(few.len() < hot.len());
        assert!(few.iter().all(|p| {
            hot.iter()
                .any(|q| q.index == p.index && q.born_myr.to_bits() == p.born_myr.to_bits())
        }));
        // A young, hotter mantle (conventional cooling) adds births early in the history and
        // keeps every birth of today's mantle.
        let mut young = st.clone();
        young.mantle_clock.mode = crate::config::SecularCooling::Conventional;
        young.mantle_clock.planet_age_gyr = 3.0;
        young.mantle_clock.end_myr = 3000.0;
        assert!(young.mantle_clock.vigour_at(0.0) > young.mantle_clock.vigour_at(3000.0));
        let many = plumes(&young, 3000.0);
        assert!(many.len() > hot.len());
        assert!(hot.iter().all(|p| many.iter().any(|q| q.index == p.index)));
    }

    #[test]
    fn plume_output_is_invariant_to_time_step() {
        let run = |step: f64| {
            let mut c = cfg();
            c.timeline.step_myr = step;
            let mut h = History::new(&c);
            h.run(0, 120.0, &Ctx::silent()).unwrap();
            let st = h.branches[0].head.clone();
            (st, h.events(0))
        };
        let (a, ea) = run(1.0);
        let (b, eb) = run(2.0);
        let (pa, pb) = (plumes(&a, 120.0), plumes(&b, 120.0));
        assert_eq!(pa.len(), pb.len());
        for (x, y) in pa.iter().zip(&pb) {
            assert_eq!(x.index, y.index);
            assert_eq!(x.born_myr.to_bits(), y.born_myr.to_bits());
            assert_eq!(x.envelope(77.0).to_bits(), y.envelope(77.0).to_bits());
            assert_eq!(x.pos_at(120.0), y.pos_at(120.0));
        }
        let lips = |e: &[TectonicEvent]| -> Vec<(u64, u64, u64)> {
            e.iter()
                .filter(|e| e.kind == EventKind::LargeIgneousProvince)
                .map(|e| (e.time_myr.to_bits(), e.lat.to_bits(), e.lon.to_bits()))
                .collect()
        };
        let (la, lb) = (lips(&ea), lips(&eb));
        assert!(!la.is_empty(), "no plume head in 120 Myr");
        assert_eq!(la, lb);
        assert_eq!(la.len(), pa.iter().filter(|p| p.head).count());
    }

    #[test]
    fn magmatism_builds_piles_and_age_progressive_tracks() {
        let c = cfg();
        let mut h = History::new(&c);
        h.run(0, 160.0, &Ctx::silent()).unwrap();
        let mesh = h.mesh.clone();
        let st = &h.branches[0].head;
        let n = mesh.len();
        assert_eq!(st.volc.len(), n);
        for v in &st.volc {
            assert!(v.pile.is_finite() && v.pile >= 0.0 && v.pile <= PILE_MAX + 1.0);
            assert!(v.silicic >= 0.0 && v.silicic <= v.pile + 1e-3);
            assert!(v.flux >= 0.0 && (0.0..=1.0).contains(&v.flux_silicic));
        }
        let has =
            |s: Source| (0..n).any(|i| st.volc[i].source == s as u8 && st.volc[i].pile > 100.0);
        assert!(has(Source::Arc), "no arc volcanism");
        assert!(has(Source::Hotspot), "no plume volcanism");
        // Plume tracks are age-progressive: parcels near an active plume erupted recently,
        // parcels carried far down the track long ago.
        let hot = active_hotspots(st, st.time_myr);
        let (mut near, mut far) = ((0.0, 0.0), (0.0, 0.0));
        for i in 0..n {
            let v = &st.volc[i];
            if v.source != Source::Hotspot as u8 || v.pile < 300.0 || is_cont(st.crust[i]) {
                continue;
            }
            let d = hot
                .iter()
                .map(|&p| math::angle(mesh.points[i], p))
                .fold(f64::INFINITY, f64::min)
                * c.planet.radius_km();
            let s = f64::from(v.since.min(500.0));
            if d < 300.0 {
                near = (near.0 + s, near.1 + 1.0);
            } else if d > 1000.0 {
                far = (far.0 + s, far.1 + 1.0);
            }
        }
        assert!(
            near.1 > 0.0 && far.1 > 0.0,
            "no plume track ({near:?}, {far:?})"
        );
        assert!(
            near.0 / near.1 + 5.0 < far.0 / far.1 && 1.5 * near.0 / near.1 < far.0 / far.1,
            "track not age-progressive: near {:.1} Myr, far {:.1} Myr",
            near.0 / near.1,
            far.0 / far.1
        );
    }

    #[test]
    fn finished_geology_carries_magmatism() {
        let c = cfg();
        let mut h = History::new(&c);
        h.run(0, 40.0, &Ctx::silent()).unwrap();
        let w = h.finish_terrain(0, 40.0, &c);
        let g = w.geology.as_ref().unwrap();
        let n = w.mesh.len();
        assert!(g.has_volcanism(n));
        for f in [
            &g.volcanic_m,
            &g.volcanic_silicic,
            &g.magma_flux,
            &g.magma_silicic,
            &g.eruption_age_myr,
        ] {
            assert_eq!(f.len(), n);
            assert!(f.iter().all(|v| v.is_finite() && *v >= 0.0));
        }
        assert_eq!(g.volcanic_source.len(), n);
        assert!((0..n).any(|i| g.volcanic_rock(i) != 0));
    }

    #[test]
    fn flank_buried_by_spill_erupted_now() {
        let hotspot = Source::Hotspot as u8;
        let dt = 2.0;
        let active = ACTIVE_RATE * dt;
        let mut flank = Volc::NONE;
        shed_onto(&mut flank, 400.0, hotspot, dt);
        assert_eq!(flank.pile, 400.0);
        assert_eq!(flank.source, hotspot);
        assert_eq!(flank.since, 0.0);

        let mut old = Volc {
            pile: 900.0,
            since: 120.0,
            source: Source::Arc as u8,
            ..Volc::NONE
        };
        shed_onto(&mut old, active, hotspot, dt);
        assert_eq!(old.since, 0.0);
        assert_eq!(old.source, Source::Arc as u8);

        let mut dusted = Volc {
            pile: 900.0,
            since: 120.0,
            ..Volc::NONE
        };
        shed_onto(&mut dusted, 0.5 * active, hotspot, dt);
        assert_eq!(dusted.since, 120.0);
        assert_eq!(dusted.pile, 900.0 + 0.5 * active);

        let mut full = Volc {
            pile: PILE_MAX,
            since: 30.0,
            source: hotspot,
            ..Volc::NONE
        };
        shed_onto(&mut full, 600.0, hotspot, dt);
        assert_eq!(full.pile, PILE_MAX);
        assert_eq!(full.since, 0.0);
    }

    #[test]
    fn activity_threshold_is_a_rate() {
        let hotspot = Source::Hotspot as u8;
        let since_after = |rate: f32, dt: f32| {
            let mut v = Volc {
                pile: 900.0,
                since: 120.0,
                ..Volc::NONE
            };
            shed_onto(&mut v, rate * dt, hotspot, dt);
            v.since
        };
        for dt in [0.5, 1.0, 2.0, 5.0, 10.0] {
            assert_eq!(since_after(0.8 * ACTIVE_RATE, dt), 120.0, "dt {dt}");
            assert_eq!(since_after(1.2 * ACTIVE_RATE, dt), 0.0, "dt {dt}");
        }
    }

    #[test]
    fn pile_erosion_keeps_composition() {
        let mut v = Volc {
            pile: 1000.0,
            silicic: 600.0,
            ..Volc::NONE
        };
        assert_eq!(erode(&mut v, 400.0), 400.0);
        assert!((silicic_share(&v) - 0.6).abs() < 1e-5);
        assert_eq!(erode(&mut v, 1000.0), 600.0);
        assert_eq!(v.pile, 0.0);
        assert_eq!(rock_class(1000.0, 0.1), 1);
        assert_eq!(rock_class(1000.0, 0.4), 2);
        assert_eq!(rock_class(1000.0, 0.7), 3);
    }
}
