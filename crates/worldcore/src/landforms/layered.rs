//! Landforms of the layered cover (SPEC §6.8b): mesas and buttes from scarp retreat, and
//! karst from carbonate dissolution. Both read the stratigraphy the plate history left at
//! the surface (`Geology::lith_top`, `lith_top_m`, `weak_below_m`, `karst_myr`).
//!
//! * **Scarp retreat.** Where a resistant unit (sandstone, limestone, basalt) caps weak
//!   strata (shale, evaporite) on dry ground, a river that has cut through the cap
//!   exposes the weak rock. Sapping and rockfall then make the cliff retreat sideways,
//!   parallel to itself (Schumm & Chorley 1966; Howard 1995), at a rate that grows with the
//!   share of weak rock in the cliff and varies with jointing. The fronts spread from every
//!   breach (river cuts and existing cap edges) for the retreat window; behind them the cap
//!   and the weak rock under it are stripped down to the stripped bench the river graded
//!   (never below the breach's base level). Ground the fronts did not reach keeps its cap:
//!   flat-topped mesas, and buttes where fronts closed in from all sides.
//! * **Karst.** Exposed limestone dissolves at a rate set by runoff, warmth (soil CO₂)
//!   and atmospheric CO₂ (≈ 60–90 m/Myr in the wet tropics, ≈ 10 m/Myr in cool dry
//!   lands; White 1984, Gabrovšek 2009) for as long as it has been exposed. Dissolution
//!   concentrates on joints, so the surface lowers unevenly: in the humid tropics deep
//!   dissolution leaves residual towers and cockpits between solution plains (tower
//!   karst); elsewhere it pits the plateau with dolines (sinkhole plains). Small streams on
//!   karst sink into the rock (losing streams) and their valleys go dry; the water
//!   re-emerges at springs where larger rivers cross or leave the karst.

use std::cmp::Reverse;
use std::collections::BinaryHeap;

use super::{Sculpt, Trace};
use crate::math;
use crate::tectonics::strata::Lith;

/// Thinnest cap (m) and weak layer beneath it (m) that hold up a retreating cliff.
const CAP_MIN: f32 = 25.0;
const WEAK_MIN: f32 = 40.0;
/// Scarp retreat rate (km/Myr) for a cliff of weak rock only (scaled by the weak share).
const V_SCARP: f64 = 3.0;
/// Time the scarps have been retreating (Myr).
const T_SCARP: f64 = 20.0;
/// Slope of the stripped bench away from its river (m/km).
const BENCH_GRADE: f32 = 1.0;
/// Limestone dissolution (m/Myr per mm/yr of runoff) at 15 °C and 280 ppm CO₂.
const K_DISSOLVE: f64 = 0.06;
/// Karst older than this (Myr) has reached a mature form; dissolution depth counts only
/// over this window.
const T_KARST: f64 = 10.0;
/// Dissolution depth (m) for incipient (doline) karst and for tower karst.
pub(super) const KARST_MIN: f32 = 40.0;
pub(super) const TOWER_MIN: f32 = 250.0;

fn lith_ok(s: &Sculpt<'_>) -> bool {
    s.w.geology.as_ref().is_some_and(|g| {
        let n = s.n();
        g.lith_top.len() == n
            && g.lith_top_m.len() == n
            && g.weak_below_m.len() == n
            && g.karst_myr.len() == n
    })
}

fn ice(s: &Sculpt<'_>, c: usize) -> bool {
    s.w.epoch
        .as_ref()
        .is_some_and(|e| e.ice.len() == s.n() && e.ice[c] >= 0.5)
}

/// 0 (humid) … 1 (arid): cliffs stand where slopes are not softened by soil and
/// vegetation.
fn dryness(s: &Sculpt<'_>, c: usize) -> f32 {
    s.aridity(c).map_or(0.0, |a| {
        1.0 - math::smoothstep(0.35, 0.9, f64::from(a)) as f32
    })
}

/// Priority-queue key: non-negative time bits, then the cell (ties by id).
fn key(t: f64, c: usize) -> Reverse<(u64, u32)> {
    Reverse((t.max(0.0).to_bits(), c as u32))
}

/// Scarp retreat through caprock (see module docs). Records the stripped depth and the
/// remnant caps in the trace.
pub(super) fn scarps(s: &mut Sculpt<'_>, t: &mut Trace) {
    if s.hy.is_none() || !lith_ok(s) {
        return;
    }
    let w = s.w;
    let g = w.geology.as_ref().expect("checked");
    let n = s.n();
    let cap_m = |c: usize| g.lith_top_m[c];
    let cap: Vec<bool> = (0..n)
        .map(|c| {
            Lith::from_u8(g.lith_top[c]).resistant()
                && g.lith_top_m[c] >= CAP_MIN
                && g.weak_below_m[c] >= WEAK_MIN
                && s.e[c] > 0.0
                && s.lake(c) == 0
                && !ice(s, c)
                && dryness(s, c) > 0.0
        })
        .collect();
    if !cap.iter().any(|&b| b) {
        return;
    }
    // Breaches: river cells cut through the cap (valley depth below the banks plus the
    // knickpoint incision), and cap edges standing above lower, uncapped ground.
    let mut tau = vec![f64::INFINITY; n];
    let mut base = vec![f32::INFINITY; n];
    let mut heap = BinaryHeap::new();
    for c in 0..n {
        if !cap[c] {
            continue;
        }
        let mut b = f32::INFINITY;
        if s.order(c) >= 1 {
            let mut nb: Vec<f32> = s
                .mesh
                .neighbors(c)
                .iter()
                .map(|&j| s.e[j as usize])
                .collect();
            nb.sort_by(f32::total_cmp);
            let banks = nb[nb.len() / 2];
            if banks - s.e[c] + t.incision[c] >= cap_m(c) {
                b = s.e[c];
            }
        }
        for &j in s.mesh.neighbors(c) {
            let j = j as usize;
            if !cap[j] && s.e[j] >= 0.0 && s.e[j] <= s.e[c] - cap_m(c) {
                b = b.min(s.e[j]);
            }
        }
        if b.is_finite() {
            tau[c] = 0.0;
            base[c] = b;
            heap.push(key(0.0, c));
        }
    }
    // Retreat speed (km/Myr): faster where the weak rock is a larger share of the cliff,
    // uneven with jointing.
    let speed: Vec<f64> = (0..n)
        .map(|c| {
            if !cap[c] {
                return 0.0;
            }
            let (cm, wm) = (f64::from(cap_m(c)), f64::from(g.weak_below_m[c]));
            let joints = 0.45 + 1.1 * (0.5 + 0.5 * s.noise(c, 171, 0.9)).clamp(0.0, 1.0);
            V_SCARP * wm / (wm + cm) * joints
        })
        .collect();
    while let Some(Reverse((tb, c))) = heap.pop() {
        let c = c as usize;
        let tc = f64::from_bits(tb);
        if tc > tau[c] || tc > T_SCARP {
            continue;
        }
        for &j in s.mesh.neighbors(c) {
            let j = j as usize;
            if !cap[j] {
                continue;
            }
            let d = s.dist_km(c, j);
            let tj = tc + d / speed[j].max(1e-6);
            if tj < tau[j] {
                tau[j] = tj;
                base[j] = base[c] + BENCH_GRADE * d as f32;
                heap.push(key(tj, j));
            }
        }
    }
    // Strip each cell by the share of it the fronts crossed.
    let width = s.spacing_km;
    for c in 0..n {
        if !cap[c] || !tau[c].is_finite() {
            continue;
        }
        let frac = (0.5 + (T_SCARP - tau[c]) * speed[c] / width).clamp(0.0, 1.0) as f32;
        let depth = frac * (cap_m(c) + g.weak_below_m[c]);
        let target = (s.e[c] - depth).max(base[c]);
        let before = s.e[c];
        s.lower(c, target);
        t.stripped[c] = before - s.e[c];
    }
    for c in 0..n {
        t.caprock[c] = cap[c] && t.stripped[c] < 0.35 * cap_m(c).max(1.0);
    }
}

/// Karst dissolution of exposed limestone (see module docs). Records the dissolution
/// depth in the trace and sculpts towers and solution hollows.
pub(super) fn karst(s: &mut Sculpt<'_>, t: &mut Trace) {
    if !lith_ok(s) {
        return;
    }
    let w = s.w;
    let g = w.geology.as_ref().expect("checked");
    let n = s.n();
    let co2 = math::cbrt(s.w.config.atmosphere.co2_ppm.max(1.0) / 280.0);
    for c in 0..n {
        if Lith::from_u8(g.lith_top[c]) != Lith::Carbonate
            || g.karst_myr[c] <= 0.0
            || s.e[c] < 0.0
            || s.lake(c) != 0
            || ice(s, c)
        {
            continue;
        }
        let runoff =
            s.hy.as_ref()
                .map_or(0.0, |h| f64::from(h.runoff_mm[c]).max(0.0));
        let warm = (0.4 + 0.04 * f64::from(s.t_ann(c))).clamp(0.2, 1.6);
        let rate = K_DISSOLVE * runoff * warm * co2;
        let d = (rate * f64::from(g.karst_myr[c]).min(T_KARST)) as f32;
        t.karst[c] = d;
    }
    // Dissolution follows joints: towers survive where the rock is massive, hollows open
    // where it is fractured; the lowering never exceeds the limestone left.
    for c in 0..n {
        let d = t.karst[c];
        if d < KARST_MIN {
            continue;
        }
        // Towers and cockpits need deep dissolution under a hot, wet climate (fengcong,
        // fenglin); cooler or drier karst stays a pitted plateau.
        let humid_tropics =
            s.t_ann(c) >= 18.0 && s.hy.as_ref().is_some_and(|h| h.runoff_mm[c] >= 700.0);
        let massive = 0.5 + 0.5 * s.noise(c, 181, 1.7) as f32;
        let tower = d >= TOWER_MIN && humid_tropics && massive > 0.62;
        if tower {
            t.tower[c] = true;
            continue;
        }
        let cut = (0.35 * d * (1.0 - massive))
            .min(0.8 * g.lith_top_m[c])
            .min(300.0);
        s.lower(c, s.e[c] - cut);
    }
}

/// Losing streams: on karst, small streams sink into the rock and their surface channels
/// go dry (`order` 0); the water stays in the discharge budget and rises again at springs
/// where larger rivers run. Runs after the hydrology repair.
pub(super) fn sink_streams(s: &mut Sculpt<'_>, t: &mut Trace) {
    let threshold = s.w.config.hydrology.river_threshold_m3s as f32;
    let Some(h) = s.hy.as_mut() else { return };
    for c in 0..h.order.len() {
        if t.karst[c] >= KARST_MIN && h.order[c] > 0 && h.discharge[c] < 6.0 * threshold {
            h.order[c] = 0;
            t.sunk[c] = true;
        }
    }
}
