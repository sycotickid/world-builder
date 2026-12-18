//! Coastal surface processes over the Holocene highstand (requires climate winds).
//!
//! * **Waves.** Fetch-limited significant wave height from the annual-mean wind and the
//!   open-water fetch upwind of each coastal sea cell (JONSWAP growth, capped at a fully
//!   developed sea); sheltered water behind islands gets small waves.
//! * **Longshore drift.** The CERC relation gives a transport capacity ∝ H^2.5 · sin 2θ
//!   along the shore. Sediment from river mouths (what deltas did not keep), cliff
//!   erosion and the transgression-reworked shelf moves along a littoral network of
//!   coastal sea cells. Where the capacity drops or the coast turns away from the drift
//!   the load is dropped: spits grow off headlands, tombolos fill the wave shadow behind
//!   near-shore islands, and on gentle shelves the breaker-zone sand body stands a cell
//!   offshore, so barrier islands rise with a lagoon behind them. A cell becomes land
//!   once the deposited volume can build a barrier of realistic cross-section along it
//!   (barriers are sub-grid at coarse resolutions).
//! * **Sea cliffs** retreat where strong waves meet high coasts over deep water; their
//!   debris feeds the drift.

use super::{Sculpt, Trace, geo};
use crate::math::{self, Vec3};

/// Holocene highstand (yr).
const T_HOL: f64 = 7_000.0;
/// CERC capacity coefficient (m³/yr per m^2.5 of wave height at θ = 45°).
const K_LS: f64 = 1.2e5;
/// Barrier cross-section: width (m) and freeboard above sea level (m).
const BARRIER_W: f64 = 1500.0;
const FREEBOARD: f64 = 3.0;
/// Upwind fetch search (steps of one cell spacing).
const FETCH_STEPS: usize = 32;

fn mean_wind(s: &Sculpt<'_>, c: usize) -> Option<Vec3> {
    let cl = s.w.climate.as_ref()?;
    if cl.wind.len() != s.n() {
        return None;
    }
    let mut u = [0f64; 2];
    for m in &cl.wind[c] {
        u[0] += f64::from(m[0]) / 12.0;
        u[1] += f64::from(m[1]) / 12.0;
    }
    let (e, nn) = math::tangent_basis(s.mesh.points[c]);
    Some(math::add(math::scale(e, u[0]), math::scale(nn, u[1])))
}

fn tangent(p: Vec3, v: Vec3) -> Vec3 {
    math::sub(v, math::scale(p, math::dot(v, p)))
}

fn is_coastal_sea(s: &Sculpt<'_>, c: usize) -> bool {
    s.e[c] < 0.0 && s.mesh.neighbors(c).iter().any(|&j| s.e[j as usize] >= 0.0)
}

fn icy(s: &Sculpt<'_>, c: usize) -> bool {
    s.w.epoch.as_ref().is_some_and(|e| {
        e.ice.len() == s.n() && (e.ice[c] >= 0.5 || e.sea_ice.get(c).is_some_and(|&x| x > 0.3))
    })
}

/// Wave height (m) and direction at every coastal sea cell; zero elsewhere.
pub(super) fn waves(s: &Sculpt<'_>, t: &mut Trace) {
    let n = s.n();
    let step = s.mesh.spacing;
    for c in 0..n {
        if !is_coastal_sea(s, c) || icy(s, c) {
            continue;
        }
        let Some(w) = mean_wind(s, c) else { return };
        let u = math::len(w);
        if u < 0.5 {
            continue;
        }
        let dir = math::scale(w, 1.0 / u);
        // March upwind over open water.
        let mut p = s.mesh.points[c];
        let mut cell = c as u32;
        let mut k = 0;
        while k < FETCH_STEPS {
            let back = math::normalize(math::sub(p, math::scale(tangent(p, dir), step)));
            cell = s.mesh.walk(back, cell);
            if s.e[cell as usize] >= 0.0 {
                break;
            }
            p = back;
            k += 1;
        }
        let fetch = (k as f64 + 0.5) * s.spacing_km * 1000.0;
        let h = (1.6e-3 * u * math::sqrt(fetch / 9.81)).min(0.243 * u * u / 9.81);
        t.wave[c] = h as f32;
        t.wave_dir[c] = dir.map(|x| x as f32);
    }
}

/// Shore normal (unit, pointing landward) of a coastal sea cell.
fn shore_normal(s: &Sculpt<'_>, c: usize) -> Option<Vec3> {
    let pc = s.mesh.points[c];
    let mut v = [0.0; 3];
    for &j in s.mesh.neighbors(c) {
        if s.e[j as usize] >= 0.0 {
            v = math::add(v, math::sub(s.mesh.points[j as usize], pc));
        }
    }
    let v = tangent(pc, v);
    (math::len(v) > 1e-12).then(|| math::normalize(v))
}

/// Longshore drift, deposition and cliff retreat.
pub(super) fn drift(s: &mut Sculpt<'_>, t: &mut Trace) {
    let n = s.n();
    if t.wave.iter().all(|&h| h <= 0.0) {
        return;
    }
    let coastal: Vec<usize> = (0..n)
        .filter(|&c| is_coastal_sea(s, c) && t.wave[c] > 0.0)
        .collect();
    let mut cap = vec![0.0f64; n];
    let mut along: Vec<Vec3> = vec![[0.0; 3]; n];
    let mut supply = vec![0.0f64; n];
    let spacing_m = s.spacing_km * 1000.0;
    for &c in &coastal {
        let Some(nrm) = shore_normal(s, c) else {
            continue;
        };
        let pc = s.mesh.points[c];
        let d = tangent(pc, t.wave_dir[c].map(f64::from));
        let dl = math::len(d);
        if dl < 1e-9 {
            continue;
        }
        let d = math::scale(d, 1.0 / dl);
        let cos = math::dot(d, nrm);
        let h = f64::from(t.wave[c]);
        if cos <= 0.0 {
            // Offshore winds: little energy at the shore.
            continue;
        }
        let theta = math::acos(cos.min(1.0));
        let a = tangent(pc, math::sub(d, math::scale(nrm, cos)));
        let al = math::len(a);
        if al > 1e-9 {
            along[c] = math::scale(a, 1.0 / al);
        }
        cap[c] = K_LS * math::pow(h, 2.5) * math::sin(2.0 * theta).abs();
        // Onshore wave power reaching the coast.
        let power = math::pow(h, 2.5) * cos;
        t.wave_power[c] = power as f32;
        // Cliff retreat on high coasts over deep water.
        for &j in s.mesh.neighbors(c) {
            let j = j as usize;
            if s.e[j] < 0.0 {
                continue;
            }
            let height = s.e[j].min(600.0);
            if height > 50.0 && s.e[c] < -40.0 {
                let erod = geo::erodibility(s, j);
                let retreat = power * f64::from(erod);
                t.cliff[j] = t.cliff[j].max((retreat * f64::from(height) / 100.0) as f32);
                supply[c] += 2.0e3 * retreat * f64::from(height) / 100.0;
            }
        }
        // Transgression-reworked shelf sand on gentle, shallow shelves.
        let depth = -s.e0[c];
        if depth > 0.0 && depth < 50.0 {
            let gentle = 1.0 - math::smoothstep(20.0, 50.0, f64::from(depth));
            supply[c] += 6.0e5 * gentle * math::smoothstep(0.3, 1.5, h);
        }
        supply[c] += f64::from(t.river_to_coast[c]);
    }
    // Littoral network: each cell passes its load to the coastal neighbour downdrift; a
    // drift leaving the coast into open water ends there (spit).
    let mut next = vec![u32::MAX; n];
    for &c in &coastal {
        if cap[c] <= 0.0 {
            continue;
        }
        let pc = s.mesh.points[c];
        let mut best = None;
        let mut best_d = 0.35;
        for &j in s.mesh.neighbors(c) {
            let ju = j as usize;
            if s.e[ju] >= 0.0 {
                continue;
            }
            let dir = math::normalize(tangent(pc, math::sub(s.mesh.points[ju], pc)));
            let dd = math::dot(dir, along[c]);
            if dd > best_d || (dd == best_d && best.is_some_and(|b: usize| ju < b)) {
                best_d = dd;
                best = Some(ju);
            }
        }
        if let Some(b) = best {
            next[c] = b as u32;
        }
    }
    // Topological sweep (cells on cycles deposit their load in place).
    let mut indeg = vec![0u32; n];
    for &c in &coastal {
        if next[c] != u32::MAX && cap[next[c] as usize] > 0.0 {
            indeg[next[c] as usize] += 1;
        }
    }
    let mut queue: std::collections::VecDeque<usize> =
        coastal.iter().copied().filter(|&c| indeg[c] == 0).collect();
    let mut load = supply.clone();
    let mut dep = vec![0.0f64; n];
    let mut seen = vec![false; n];
    while let Some(c) = queue.pop_front() {
        seen[c] = true;
        let total = load[c];
        let out = total.min(cap[c]);
        let nx = next[c];
        if nx == u32::MAX {
            dep[c] += total;
            continue;
        }
        let nx = nx as usize;
        dep[c] += total - out;
        if cap[nx] > 0.0 && is_coastal_sea(s, nx) {
            load[nx] += out;
            indeg[nx] -= 1;
            if indeg[nx] == 0 {
                queue.push_back(nx);
            }
        } else {
            // Drift runs off the coast: the spit grows into open water.
            dep[nx] += out;
            t.spit_tip[nx] = true;
        }
    }
    for &c in &coastal {
        if !seen[c] {
            dep[c] += load[c];
        }
    }
    // Gentle shelves: the breaker-zone sand body stands a cell offshore.
    let mut placed = vec![0.0f64; n];
    for c in 0..n {
        if dep[c] <= 0.0 {
            continue;
        }
        let target = if is_coastal_sea(s, c) && -s.e0[c] < 30.0 {
            let pc = s.mesh.points[c];
            let nrm = shore_normal(s, c);
            s.mesh
                .neighbors(c)
                .iter()
                .map(|&j| j as usize)
                .filter(|&j| s.e[j] < 0.0 && s.e[j] > -45.0 && !is_coastal_sea(s, j))
                .filter(|&j| {
                    nrm.is_some_and(|nv| math::dot(math::sub(s.mesh.points[j], pc), nv) < 0.0)
                })
                .min_by(|&a, &b| s.e[b].total_cmp(&s.e[a]).then(a.cmp(&b)))
                .unwrap_or(c)
        } else {
            c
        };
        placed[target] += dep[c];
        if target != c {
            t.barrier_site[target] = true;
        }
    }
    // Build: a cell emerges once the Holocene volume can make a barrier along it.
    for c in 0..n {
        if placed[c] <= 0.0 || s.e[c] >= 0.0 {
            continue;
        }
        let v = placed[c] * T_HOL;
        let need = spacing_m * BARRIER_W * (f64::from(-s.e[c]) + FREEBOARD);
        if v >= need && s.may_emerge(c) && s.e0[c] < 0.0 {
            t.coast_dep[c] = -s.e[c] + 2.0;
            s.e[c] = 2.0 + (v / need).min(4.0) as f32;
        } else {
            // Sub-aerial threshold not reached: the shoreface shoals.
            let area = s.w.cell_area_km2(c) * 1e6;
            let th = ((v / area) as f32).min(-s.e[c] - 1.0).max(0.0);
            s.e[c] += th;
            t.coast_dep[c] += th;
        }
    }
}
