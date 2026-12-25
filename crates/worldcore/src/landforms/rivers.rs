//! Fluvial surface processes at full mesh resolution (requires the hydrology stage).
//!
//! 1. **Knickpoint incision** (detachment-limited stream power, n = 1; Whipple & Tucker
//!    1999, Royden & Perron 2013). Recent uplift raises a reach relative to its base level
//!    downstream; the incision wave travels upstream at celerity `C = K·A^m` (faster in
//!    soft rock, much slower once it cuts through the sediment cover into basement) and,
//!    behind its front, grades the channel to the lower base level. Canyons emerge where
//!    big rivers cross raised low-relief plateaus; tributaries get short side canyons;
//!    rivers that keep their course across a rising range cut gorges. The graded profile
//!    never drops below the steady-state slope for the present uplift rate.
//! 2. **Lowstand incision.** During the glacial lowstand (−120 m) rivers crossed the
//!    exposed shelf and a base-level knickpoint worked back towards today's mouths through
//!    soft coastal sediments. Valleys cut below today's sea level drown in the Holocene
//!    transgression (rias) unless the river refills them (step 3).
//! 3. **Sediment budget** over the late Quaternary: hillslope supply (∝ relief and
//!    runoff, Ahnert 1970), glacier and incision debris, routed downstream against a
//!    transport capacity ∝ discharge × slope. Excess load deposits where the capacity
//!    drops (alluvial fans at mountain fronts, aggrading floodplains on gentle reaches);
//!    the load reaching the sea builds deltas where it outpaces wave reworking.

use super::edit::LAND_FLOOR;
use super::{Sculpt, Trace, geo};
use crate::epoch::RecentEpoch;
use crate::math;
use crate::progress::{Ctx, StageResult};

/// Stream-power celerity coefficient (yr⁻¹ · m^(1−2m)) for erodibility 0.2 (basement);
/// every +0.5 of erodibility is ten times faster (soft cover ~40× basement).
const K0: f64 = 3.0e-8;
/// Celerity coefficient in unconsolidated coastal-plain and shelf sediments.
const K_SOFT: f64 = 1.0e-5;
/// Duration over which the recent uplift has been eroding (yr).
const T_KNICK: f64 = 5.0e6;
/// Transport capacity coefficient: Qc (m³/yr) = K_C · Q (m³/s) · S.
const K_C: f64 = 1.0e8;
/// Late-Quaternary deposition window (yr) and Holocene delta-building window (yr).
const T_DEP: f64 = 15_000.0;
const T_HOL: f64 = 7_000.0;
/// Deposit caps (m).
const DEP_MAX: f32 = 60.0;
/// Delta front: sea cells shallower than this can be built up to land.
const DELTA_DEPTH: f32 = 120.0;
/// Shallowest cut through a glacial dam (m).
const MIN_CUT: f32 = 0.5;

/// Celerity (m/yr) of an incision wave through rock of erodibility `e` at area `a` (m²).
fn celerity(e: f32, a: f64) -> f64 {
    K0 * math::pow(10.0, 2.0 * f64::from(e - 0.2)) * math::sqrt(a)
}

/// Effective drainage area (m²) from discharge (normalised to 500 mm/yr runoff).
fn area_of(q: f32) -> f64 {
    f64::from(q.max(0.01)) * 31_557_600.0 / 0.5
}

/// Cells in downstream-first order of the current flow graph.
fn downstream_order(s: &Sculpt<'_>) -> Vec<u32> {
    let h = s.hy.as_ref().expect("hydro");
    let mut up = super::edit::upstream_order(&h.flow_to);
    up.reverse();
    up
}

fn land_rcv(s: &Sculpt<'_>, c: usize) -> Option<usize> {
    s.rcv(c).filter(|&r| s.e[r] >= 0.0 && s.lake(r) == 0)
}

fn ice_now(s: &Sculpt<'_>, c: usize) -> bool {
    s.w.epoch
        .as_ref()
        .is_some_and(|e| e.ice.len() == s.n() && e.ice[c] >= 0.5)
}

/// Knickpoint incision driven by recent uplift (step 1).
pub(super) fn incise(s: &mut Sculpt<'_>, t: &mut Trace) {
    if s.hy.is_none() {
        return;
    }
    let n = s.n();
    let order = downstream_order(s);
    let u: Vec<f32> = (0..n).map(|c| geo::uplift_recent_m(s, c)).collect();
    let mut u_base = u.clone();
    let mut tau = vec![0.0f64; n];
    for &c in &order {
        let c = c as usize;
        if s.e[c] < 0.0 || s.lake(c) != 0 || ice_now(s, c) {
            continue;
        }
        let Some(r) = land_rcv(s, c) else {
            continue;
        };
        u_base[c] = u[c].min(u_base[r]);
        let drop = u[c] - u_base[c];
        if drop < 1.0 {
            tau[c] = 0.0;
            continue;
        }
        // Crossing time: through the cover, then (deeper) through basement.
        let a = area_of(s.q(c));
        let cover = (geo::sediment_m(s, c) / drop).clamp(0.0, 1.0);
        let c_top = celerity(geo::erodibility(s, c), a);
        let c_base = celerity(geo::basement_erodibility(s, c), a);
        let dx = s.dist_km(c, r) * 1000.0;
        tau[c] = tau[r] + dx * (f64::from(cover) / c_top + f64::from(1.0 - cover) / c_base);
    }
    for &c in &order {
        let c = c as usize;
        if s.e[c] < 0.0 || s.lake(c) != 0 || ice_now(s, c) || s.order(c) == 0 {
            continue;
        }
        let Some(r) = land_rcv(s, c) else {
            continue;
        };
        let drop = u[c] - u_base[c];
        if drop < 1.0 {
            continue;
        }
        let front = 1.0 - math::smoothstep(T_KNICK, 1.25 * T_KNICK, tau[c]);
        if front <= 0.0 {
            continue;
        }
        // Never steeper-cut than the steady-state slope for the present uplift rate.
        let a = area_of(s.q(c));
        let rate = f64::from(geo::uplift_rate(s, c)) * 1e-6;
        let s_eq = (rate / celerity(geo::erodibility(s, c), a)).min(0.05);
        let dx = s.dist_km(c, r) * 1000.0;
        let floor = s.e[r] + (s_eq * dx) as f32 + 0.5;
        let target = (s.e[c] - drop * front as f32).max(floor);
        let before = s.e[c];
        s.lower(c, target);
        t.incision[c] += before - s.e[c];
    }
}

/// Lowstand incision of unglaciated river mouths (step 2).
pub(super) fn lowstand(s: &mut Sculpt<'_>, t: &mut Trace) {
    let Some(ep) = s.w.epoch.as_ref() else { return };
    if s.hy.is_none() || ep.series.is_empty() {
        return;
    }
    let n = s.n();
    let sl = ep.sea_level_min_m;
    let t_low: f64 = ep
        .series
        .iter()
        .filter(|x| x.sea_level_m < 0.5 * sl)
        .count() as f64
        * 1000.0;
    if t_low <= 0.0 {
        return;
    }
    // Distance (m) across today's sea to the lowstand shoreline.
    let deep: Vec<usize> = (0..n).filter(|&c| s.e0[c] < sl).collect();
    let d = crate::graph::distance_field(s.mesh, deep, |c| s.e0[c] < 0.0, 0.2);
    let r_m = s.w.radius_km() * 1000.0;
    let mouths: Vec<usize> = (0..n)
        .filter(|&m| {
            s.e[m] >= 0.0
                && s.lake(m) == 0
                && !t.lgm_ice[m]
                && !ice_now(s, m)
                && s.order(m) >= 1
                && s.rcv(m).is_some_and(|r| s.e[r] < 0.0)
        })
        .collect();
    for m in mouths {
        let Some(sea) = s.rcv(m) else { continue };
        let w = f64::from(d[sea]) * r_m + s.dist_km(m, sea) * 1000.0;
        if !w.is_finite() {
            continue;
        }
        // Soft coastal-plain and shelf sediments.
        let a = area_of(s.q(m));
        let c_soft = K_SOFT * math::sqrt(a);
        let mut tau = w / c_soft;
        if tau >= t_low {
            continue;
        }
        let grade = |q: f32| 0.01 / f64::from(q.max(1.0)).sqrt();
        let mut level = f64::from(sl) + grade(s.q(m)) * w;
        let mut cur = m;
        let mut prev_sea = true;
        for _ in 0..6 {
            let target = level as f32;
            if target >= s.e[cur] || s.lake(cur) != 0 {
                break;
            }
            let before = s.e[cur];
            if target < 0.0 && prev_sea {
                if !s.drown(cur, target.min(-2.0)) {
                    s.lower(cur, target);
                }
            } else {
                s.lower(cur, target.max(0.5));
            }
            prev_sea = s.e[cur] < 0.0;
            t.lowstand[cur] += before - s.e[cur];
            // Next cell upstream: the main donor.
            let Some(up) = s
                .donors_of(cur)
                .iter()
                .map(|&x| x as usize)
                .filter(|&x| s.e[x] >= 0.0 && s.lake(x) == 0)
                .max_by(|&x, &y| s.q(x).total_cmp(&s.q(y)).then(y.cmp(&x)))
            else {
                break;
            };
            let dx = s.dist_km(cur, up) * 1000.0;
            tau += dx / (K_SOFT * math::sqrt(area_of(s.q(up))));
            if tau >= t_low {
                break;
            }
            level += grade(s.q(up)) * dx;
            cur = up;
        }
    }
}

/// Years since the ice last left each cell; cells it never reached count from the last
/// time the ice stood at its greatest extent.
fn ice_free_years(ep: &RecentEpoch) -> impl Fn(usize) -> f64 + '_ {
    let peak = ep
        .series
        .iter()
        .map(|x| x.glacial_index)
        .fold(0.0f32, f32::max);
    move |c| {
        let onset = ep.ice_onset[c].min(peak);
        let since = ep.series.iter().rev();
        since.take_while(|x| x.glacial_index < onset).count() as f64 * 1000.0
    }
}

/// Glacial deposits (m) on old land, in the way of its rivers.
pub(super) fn glacial_dams(s: &Sculpt<'_>, t: &Trace) -> Vec<f32> {
    (0..s.n())
        .map(|c| {
            if s.e0[c] >= 0.0 && s.e[c] >= 0.0 && s.lake(c) == 0 {
                t.moraine[c] + t.outwash[c]
            } else {
                0.0
            }
        })
        .collect()
}

/// Routes the finished surface: dammed lakes rise to their spill points, and rivers cut
/// the glacial dams they had time for, until nothing changes.
pub(super) fn settle(s: &mut Sculpt<'_>, t: &mut Trace, ctx: &Ctx) -> StageResult<()> {
    let dams = glacial_dams(s, t);
    while let Some(steering) = s.hy.take() {
        s.hy = Some(crate::hydro::reroute(s.w, &s.e, steering, ctx)?);
        if !cut_dams(s, &dams, t) {
            break;
        }
    }
    Ok(())
}

/// Postglacial cuts through glacial deposits. A river cuts a dam (`dams`, m) from its
/// downstream end; the cut travels upstream at the celerity of soft sediment and leaves
/// the old bed behind it. Dams the river did not get through since the ice left hold
/// lakes. Returns whether any river cut down.
pub(super) fn cut_dams(s: &mut Sculpt<'_>, dams: &[f32], t: &mut Trace) -> bool {
    let Some(ep) = s.w.epoch.as_ref() else {
        return false;
    };
    let ice_free = ice_free_years(ep);
    let mut cut_yr = vec![0.0f64; s.n()];
    let mut any = false;
    for c in downstream_order(s) {
        let c = c as usize;
        let Some(r) = s.rcv(c) else { continue };
        if s.lake(c) != 0 {
            cut_yr[c] = cut_yr[r];
            continue;
        }
        if dams[c] <= 0.0 || s.order(c) == 0 {
            continue;
        }
        let dx = s.dist_km(c, r) * 1000.0;
        cut_yr[c] = cut_yr[r] + dx / (K_SOFT * math::sqrt(area_of(s.q(c))));
        let deposit = t.moraine[c] + t.outwash[c];
        let base = s.water_surface(r).max(LAND_FLOOR);
        let bed = (s.e[c] - deposit).max(base);
        if cut_yr[c] > ice_free(c) || s.e[c] - bed < MIN_CUT {
            continue;
        }
        let left = 1.0 - (s.e[c] - bed) / deposit;
        t.moraine[c] *= left;
        t.outwash[c] *= left;
        s.e[c] = bed;
        any = true;
    }
    any
}

/// Wave power proxy at a sea cell (from the coastal model, or a default).
fn wave_at(t: &Trace, c: usize) -> f32 {
    t.wave.get(c).copied().unwrap_or(0.0)
}

/// Sediment budget: fans, floodplains and deltas (step 3).
pub(super) fn sediment(s: &mut Sculpt<'_>, t: &mut Trace) {
    if s.hy.is_none() {
        return;
    }
    let n = s.n();
    let ep: Option<&RecentEpoch> = s.w.epoch.as_ref();
    let mut order = downstream_order(s);
    order.reverse(); // upstream first
    let runoff = |c: usize| s.hy.as_ref().map_or(300.0, |h| h.runoff_mm[c]);
    let mut qs = vec![0.0f64; n];
    for c in 0..n {
        if s.e[c] < 0.0 || s.lake(c) != 0 {
            continue;
        }
        let area = s.w.cell_area_km2(c) * 1e6;
        // Hillslope denudation (m/yr) ∝ relief, scaled by runoff.
        let wet = 0.3 + 0.7 * (runoff(c) / 500.0).clamp(0.0, 1.5);
        let mut eps = 1.0e-7 * f64::from(s.relief0[c]) * f64::from(wet);
        if ep.is_some_and(|e| e.ice.len() == n && e.ice[c] >= 0.5) {
            eps *= 4.0;
        }
        qs[c] = eps * area
            + f64::from(t.incision[c]) * area / T_KNICK
            + f64::from(t.glacial_ero[c]) * area / 2.0e6;
    }
    let mut dep = vec![0.0f32; n];
    let mut to_sea: Vec<(usize, usize, f64)> = Vec::new();
    for &c in &order {
        let c = c as usize;
        if s.e[c] < 0.0 || s.lake(c) != 0 {
            continue;
        }
        let Some(r) = s.rcv(c) else { continue };
        if s.e[r] < 0.0 {
            to_sea.push((c, r, qs[c]));
            continue;
        }
        if s.lake(r) != 0 {
            continue; // trapped in the lake
        }
        let dx = s.dist_km(c, r) * 1000.0;
        let slope = f64::from((s.e[c] - s.e[r]).max(0.0)) / dx;
        let cap = K_C * f64::from(s.q(c)) * slope;
        let mut load = qs[c];
        if load > cap && s.order(c) >= 1 {
            let area = s.w.cell_area_km2(c) * 1e6;
            // Deposit no higher than the lowest donor (no damming).
            let donor_min = s
                .donors_of(c)
                .iter()
                .map(|&d| d as usize)
                .filter(|&d| s.e[d] >= 0.0)
                .map(|d| s.e[d])
                .fold(f32::INFINITY, f32::min);
            let room = (donor_min - s.e[c] - 0.5).clamp(0.0, DEP_MAX - dep[c]);
            let th = ((0.5 * (load - cap) * T_DEP / area) as f32).min(room);
            if th > 0.05 {
                let v = s.e[c] + th;
                s.raise(c, v);
                let got = s.e[c] - (v - th);
                dep[c] += got;
                load -= f64::from(got) * area / T_DEP;
                // Overbank: low lateral cells of big rivers share the aggradation.
                if s.q(c) >= 300.0 {
                    for &j in s.mesh.neighbors(c) {
                        let j = j as usize;
                        if j == r || s.order(j) > 0 || s.e[j] < 0.0 || s.lake(j) != 0 {
                            continue;
                        }
                        if s.e[j] > s.e[c] + 30.0 || s.rcv(j) != Some(c) {
                            continue;
                        }
                        let dm = s
                            .donors_of(j)
                            .iter()
                            .map(|&d| s.e[d as usize])
                            .fold(f32::INFINITY, f32::min);
                        let add = (0.5 * got).min((dm - s.e[j] - 0.5).max(0.0));
                        if add > 0.05 {
                            let v = s.e[j] + add;
                            s.raise(j, v);
                            dep[j] += add;
                        }
                    }
                }
            }
        }
        qs[r] += load.max(0.0);
    }
    for c in 0..n {
        t.fluvial_dep[c] += dep[c];
    }
    // Deltas: the Holocene load builds land into shallow water where it outpaces waves.
    to_sea.sort_by(|a, b| b.2.total_cmp(&a.2).then(a.0.cmp(&b.0)));
    for (m, sea, load) in to_sea {
        let wave = f64::from(wave_at(t, sea));
        let kept = load / (load + 4.0e6 * wave.max(0.0) + 1.0);
        let mut v = load * kept * T_HOL;
        t.river_to_coast[sea] += (load * (1.0 - kept)) as f32;
        // Shallowest sea cells within two hops of the mouth, nearest first.
        let mut cand: Vec<(usize, usize)> = s
            .rings(&[sea], 2, |j| s.e[j] < 0.0)
            .into_iter()
            .filter(|&(j, _)| s.e[j] > -DELTA_DEPTH)
            .collect();
        cand.sort_by(|a, b| {
            a.1.cmp(&b.1)
                .then(s.e[b.0].total_cmp(&s.e[a.0]))
                .then(a.0.cmp(&b.0))
        });
        let _ = m;
        for (j, d) in cand {
            if v <= 0.0 {
                break;
            }
            // Only cells touching the mouth or the delta built so far.
            if d > 0
                && !s
                    .mesh
                    .neighbors(j)
                    .iter()
                    .any(|&x| t.delta_dep[x as usize] > 0.0 || x as usize == m)
            {
                continue;
            }
            let area = s.w.cell_area_km2(j) * 1e6;
            let room = f64::from(2.0 - s.e[j]).max(0.0) * area;
            let put = v.min(room);
            let th = (put / area) as f32;
            if th < 0.5 {
                continue;
            }
            // Land only builds where it can join the coast; elsewhere (and on drowned old
            // land, whose routing the lowstand pass already settled) the fill stays awash.
            let th = if !s.may_emerge(j) || s.e0[j] >= 0.0 {
                th.min(-1.0 - s.e[j])
            } else {
                th
            };
            if th < 0.5 {
                continue;
            }
            let put = f64::from(th) * area;
            s.e[j] += th;
            if s.e[j] >= 0.0 {
                s.e[j] = s.e[j].max(1.0);
            }
            t.delta_dep[j] += th;
            v -= put;
        }
    }
}
