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
//! * **Mantle plumes:** fixed in the mantle frame while plates move over them, so each
//!   plume leaves an age-progressive track (Hawaii–Emperor). Under ocean they build basalt
//!   shields and seamounts on an underplated swell; under thick continental lithosphere
//!   output is smaller and rhyolitic (Yellowstone–Snake River Plain). Some plumes rise during
//!   the history: the arriving plume head floods ≈ 1000 km with basalt in a few Myr
//!   (continental traps, Deccan) or thickens oceanic crust into a plateau (Ontong Java).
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

use super::sim::{SimParams, SimState};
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
/// Underplating beneath an oceanic plume track (km/Myr at the axis) and its ceiling (km).
const UNDERPLATE: f64 = 1.0;
const UNDERPLATE_MAX: f32 = 10.0;
/// Tallest pile a cell holds (m); excess spills onto the flanks.
const PILE_MAX: f32 = 7000.0;
/// E-folding time of the recent-flux memory (Myr).
const FLUX_MYR: f64 = 4.0;
/// Least eruption in a step (m) that counts as activity.
const ACTIVE_M: f32 = 10.0;
/// Time (Myr) over which an extinct pile on continental crust is absorbed into the crust
/// column (buried, intruded, metamorphosed; its load relaxes to isostatic compensation).
const MATURE_MYR: f64 = 60.0;
/// Extinct for this long (Myr) before a continental pile starts to mature.
const MATURE_AFTER: f32 = 10.0;

/// A mantle plume, fixed in the mantle frame.
#[derive(Clone, Copy, Debug)]
pub struct Plume {
    pub pos: Vec3,
    /// Arrival time (Myr; −∞ for plumes active before the history starts).
    pub born_myr: f64,
    /// Relative buoyancy flux (0.5…1.5).
    pub strength: f64,
}

/// The plume schedule of a timeline: a pure function of the hotspot list and the mantle
/// seed. About half the plumes predate the history; the rest arrive during it, each
/// heralded by a flood-basalt plume head.
pub fn plumes(st: &SimState) -> Vec<Plume> {
    let k = Key(st.dyn_seed).derive("plumes");
    st.hotspots
        .iter()
        .enumerate()
        .map(|(i, &pos)| {
            let i = i as u64;
            let born_myr = if k.unit(i, 1, 0) < 0.55 {
                f64::NEG_INFINITY
            } else {
                30.0 + 340.0 * k.unit(i, 2, 0)
            };
            Plume {
                pos,
                born_myr,
                strength: 0.5 + k.unit(i, 3, 0),
            }
        })
        .collect()
}

/// Plumes active at time `t` (Myr).
pub fn active_hotspots(st: &SimState, t: f64) -> Vec<Vec3> {
    plumes(st)
        .into_iter()
        .filter(|p| p.born_myr <= t)
        .map(|p| p.pos)
        .collect()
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
    for pl in plumes(st) {
        if pl.born_myr > t {
            continue;
        }
        let k = pl.strength * f64::from(mh);
        for (c, d) in cells_within(mesh, pl.pos, PLUME_R_KM, r_km) {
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
                let up = st.thick[c] + (UNDERPLATE * w * dt) as f32;
                st.thick[c] = st.thick[c].max(up.min(UNDERPLATE_MAX));
            }
        }
        let head_age = t - pl.born_myr;
        if head_age < HEAD_MYR + dt {
            // Share of this step inside the head phase.
            let share = ((HEAD_MYR - (head_age - dt)).clamp(0.0, dt) / dt) * pl.strength;
            for (c, d) in cells_within(mesh, pl.pos, HEAD_R_KM, r_km) {
                let w = bell((d / HEAD_R_KM) * (d / HEAD_R_KM)) * share * f64::from(mh);
                s.add(c, (HEAD_RATE * w) as f32, 0.06, Source::FloodBasalt);
                if !is_cont(st.crust[c]) {
                    // Oceanic plateau: the head's melt thickens the crust (Ontong Java).
                    st.thick[c] = (st.thick[c] + (HEAD_THICKEN * w * dt) as f32).min(32.0);
                }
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
                st.thick[c] += x / 1000.0;
            }
        }
        let add = rate * dtf;
        if add <= 0.0 {
            continue;
        }
        if add >= ACTIVE_M {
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
            let v = &mut st.volc[j as usize];
            v.pile = (v.pile + share).min(PILE_MAX);
            if v.source == Source::None as u8 {
                v.source = src;
            }
        }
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

    fn cfg() -> WorldConfig {
        WorldConfig {
            seed: "volcanism-test".into(),
            quality: Quality::Draft,
            ..Default::default()
        }
    }

    #[test]
    fn plume_schedule_is_deterministic_and_staggered() {
        let h = History::new(&cfg());
        let st = &h.branches[0].head;
        let a = plumes(st);
        let b = plumes(st);
        assert_eq!(a.len(), st.hotspots.len());
        for (x, y) in a.iter().zip(&b) {
            assert_eq!(x.born_myr.to_bits(), y.born_myr.to_bits());
            assert!((0.5..1.5).contains(&x.strength));
        }
        // With the default eight plumes, some predate the history and some arrive later
        // for this seed.
        assert!(a.iter().any(|p| p.born_myr.is_infinite()));
        assert!(a.iter().any(|p| p.born_myr.is_finite()));
        assert!(active_hotspots(st, 0.0).len() < st.hotspots.len());
        assert_eq!(active_hotspots(st, 1e6).len(), st.hotspots.len());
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
