//! Volcanic landforms detected from the magmatism of the plate history
//! (`tectonics::volcanism`, carried on `Geology`): nothing here is placed by rule.
//!
//! * **Calderas** collapse where a large, recent magma supply drained a chamber:
//!   - *silicic calderas* (Yellowstone, Toba, La Garita) over a high silicic magma flux
//!     in thick continental crust — plume tracks under continents, thick continental arcs;
//!   - *summit calderas* on large, active basaltic shields (Mauna Loa, Fernandina).
//!
//!   The collapse is sized by the magma volume supplied over one eruptive cycle
//!   (≈ 1 Myr of the chamber's catchment), so the radius runs from a few km (shields) to
//!   ≈ 40 km (supervolcanoes). Calderas are sub-cell to few-cell features: the depression
//!   is sculpted in proportion to the cell area it covers, and holds a crater lake when
//!   deep enough to close a basin.
//! * **Volcanic arcs:** chains of young stratovolcanoes behind subduction zones.
//! * **Shield volcanoes:** emergent active plume shields.
//! * **Volcanic island and seamount chains:** age-progressive plume tracks on ocean floor,
//!   emergent near the plume, drowned (guyots) where the plate has carried them away.
//! * **Traps and oceanic plateaus:** plume-head flood basalts on continents / ocean floor.

use super::detect::{Cand, argmax, chunks, comps};
use super::{LandformKind as K, Sculpt, sort_desc};
use crate::math;
use crate::tectonics::strata::Lith;
use crate::tectonics::volcanism::Source;
use crate::tectonics::{Geology, is_cont};

/// Magma chamber catchment radius (km): the supply that feeds one caldera system.
const CHAMBER_R_KM: f64 = 40.0;
/// Least silicic magma supply (km³ per eruptive cycle) that collapses a caldera.
const SILICIC_MIN_KM3: f64 = 100.0;
/// Least basaltic shield supply (km³ per cycle) with a summit caldera.
const SHIELD_MIN_KM3: f64 = 400.0;
/// Calderas of one system stand at least this far apart (km).
const CALDERA_SPACING_KM: f64 = 350.0;

fn geo<'a>(s: &Sculpt<'a>) -> Option<&'a Geology> {
    s.w.geology.as_ref().filter(|g| g.has_volcanism(s.n()))
}

fn src(g: &Geology, c: usize) -> Source {
    Source::from_u8(g.volcanic_source[c])
}

fn ice(s: &Sculpt<'_>, c: usize) -> bool {
    s.w.epoch.as_ref().is_some_and(|e| e.ice[c] >= 0.5)
}

/// Caldera radius (km) for a magma volume per eruptive cycle (km³): ≈ 9 km at 100 km³,
/// ≈ 20 km at 1000 km³ (Yellowstone's Lava Creek: ≈ 1000 km³, 45 × 85 km).
fn caldera_radius_km(v_km3: f64) -> f64 {
    (9.0 * math::cbrt(v_km3 / 100.0)).clamp(2.0, 40.0)
}

/// Calderas: silicic collapse calderas and summit calderas, from the magma fields.
pub(super) fn calderas(s: &mut Sculpt<'_>) {
    let Some(g) = geo(s) else {
        return;
    };
    if s.hy.is_none() {
        return;
    }
    let n = s.n();
    let chamber_km2 = math::PI * CHAMBER_R_KM * CHAMBER_R_KM;
    // (score, cell, magma volume km³, silicic?)
    let mut cand: Vec<(f32, usize)> = Vec::new();
    let mut vol = vec![0.0f64; n];
    let mut silicic = vec![false; n];
    for c in 0..n {
        if s.e0[c] < 0.0 || s.lake(c) != 0 || ice(s, c) || g.eruption_age_myr[c] > 2.0 {
            continue;
        }
        let flux = f64::from(g.magma_flux[c]);
        let fsil = f64::from(g.magma_silicic[c]);
        let thick = f64::from(g.thickness[c]);
        // Silicic system: rhyolite from crustal melting needs thick, continental crust.
        let v_sil = flux * fsil * chamber_km2 / 1000.0;
        if is_cont(g.crust[c]) && thick >= 30.0 && fsil >= 0.55 && v_sil >= SILICIC_MIN_KM3 {
            vol[c] = v_sil;
            silicic[c] = true;
            cand.push((v_sil as f32, c));
            continue;
        }
        // Mature basaltic shield: a big pile, fed hard right now.
        let v_bas = flux * (1.0 - fsil) * chamber_km2 / 1000.0;
        if src(g, c) == Source::Hotspot
            && g.volcanic_m[c] >= 2000.0
            && fsil < 0.3
            && v_bas >= SHIELD_MIN_KM3
        {
            // A summit caldera drains only a small share of the supply.
            vol[c] = 0.02 * v_bas;
            cand.push(((0.02 * v_bas) as f32, c));
        }
    }
    // Strongest systems first; one caldera per local maximum of the supply.
    sort_desc(&mut cand);
    let mut chosen: Vec<usize> = Vec::new();
    for &(score, c) in &cand {
        if chosen
            .iter()
            .any(|&o| s.dist_km(o, c) < CALDERA_SPACING_KM)
        {
            continue;
        }
        if !s.free(c) || s.near_claimed(c, 1) {
            continue;
        }
        chosen.push(c);
        let r_km = caldera_radius_km(vol[c]);
        collapse(s, c, r_km, silicic[c], score);
    }
}

/// Sculpts a collapse of radius `r_km` at `c` (depth in proportion to the share of the
/// cell it covers; a crater lake when it closes a basin) and records the caldera.
fn collapse(s: &mut Sculpt<'_>, c: usize, r_km: f64, silicic: bool, score: f32) {
    let cell_km2 = s.w.cell_area_km2(c);
    let cover = (math::PI * r_km * r_km / cell_km2).min(1.0) as f32;
    // Collapse depth: ≈ 0.5–1.5 km for big silicic calderas, a few hundred m for summit pits.
    let depth = if silicic {
        (400.0 + 20.0 * r_km as f32).min(1200.0)
    } else {
        150.0 + 30.0 * r_km as f32
    } * cover;
    let rim: Vec<usize> = s.mesh.neighbors(c).iter().map(|&j| j as usize).collect();
    let mut sculpted = false;
    if depth >= 60.0
        && rim
            .iter()
            .all(|&j| s.lake(j) == 0 && s.e[j] >= 0.0 && s.free(j))
    {
        let outlet = *rim
            .iter()
            .min_by(|&&a, &&b| s.e[a].total_cmp(&s.e[b]).then(a.cmp(&b)))
            .expect("rim");
        let saved: Vec<(usize, f32)> = rim.iter().map(|&j| (j, s.e[j])).collect();
        // The ring fault leaves a raised rim (except the breach); the floor drops.
        for &j in &rim {
            if j != outlet {
                let up = (60.0 + 40.0 * (0.5 + 0.5 * s.noise(j, 121, 1.0) as f32)) * cover;
                let v = s.e[j].max(s.e[c]) + up;
                s.raise(j, v);
            }
        }
        let level = s.e[outlet];
        if s.make_lake(&[c], outlet, level, |_| depth).is_some() {
            sculpted = true;
        } else {
            for (j, v) in saved {
                s.e[j] = v;
            }
        }
    }
    if !sculpted {
        // Too small to close a basin at this resolution: a shallow collapse of the cell.
        let v = s.e[c] - 0.5 * depth;
        s.lower(c, v);
    }
    let mut cells = vec![c as u32];
    if sculpted {
        cells.extend(rim.iter().map(|&j| j as u32));
    }
    if s.record(K::Caldera, cells, c, score) {
        // A caldera's extent is its own diameter, not the cells it was sculpted on.
        if let Some(f) = s.features.last_mut() {
            f.length_km = 2.0 * r_km;
        }
    }
}

/// Detection candidates for the volcanic kinds other than calderas.
pub(super) fn candidates(s: &Sculpt<'_>, out: &mut Vec<Cand>) {
    let Some(g) = geo(s) else {
        return;
    };
    // Volcanic rock at the surface: the edifice pile plus a flood-basalt unit on top of
    // the continental strata (continental lava is laid into the strata, `volcanism`).
    let layered = g.lith_top.len() == s.n() && g.lith_top_m.len() == s.n();
    let pile = |c: usize| {
        let lava = if layered && g.lith_top[c] == Lith::Basalt as u8 {
            g.lith_top_m[c]
        } else {
            0.0
        };
        g.volcanic_m[c] + lava
    };
    let land = |c: usize| s.e[c] >= 0.0;
    let since = |c: usize| g.eruption_age_myr[c];
    let cont = |c: usize| is_cont(g.crust[c]);
    let push = |out: &mut Vec<Cand>, kind: K, cells: Vec<usize>| {
        let anchor = {
            let on_land: Vec<usize> = cells.iter().copied().filter(|&c| land(c)).collect();
            argmax(if on_land.is_empty() { &cells } else { &on_land }, pile)
        };
        let score = cells
            .iter()
            .map(|&c| f64::from(pile(c)) * s.w.cell_area_km2(c) / 1000.0)
            .sum::<f64>() as f32;
        out.push(Cand {
            kind,
            cells,
            anchor,
            score,
        });
    };

    // Volcanic arcs: young arc edifices, in ≈ 2000 km segments with some emergent land.
    let arc = |c: usize| src(g, c) == Source::Arc && pile(c) >= 200.0 && since(c) <= 4.0;
    for comp in comps(s, arc) {
        for ch in chunks(s, &comp, pile, 1000.0, 3) {
            if ch.iter().filter(|&&c| land(c)).count() >= 3 {
                push(out, K::VolcanicArc, ch);
            }
        }
    }

    // Shield volcanoes: emergent, active plume shields (the summit within ≈ 150 km).
    let shield = |c: usize| {
        src(g, c) == Source::Hotspot
            && pile(c) >= 800.0
            && since(c) <= 3.0
            && g.volcanic_silicic[c] < 0.3
    };
    for comp in comps(s, shield) {
        let top = argmax(&comp, pile);
        if !land(top) {
            continue;
        }
        let mut sorted = comp.clone();
        sorted.sort_unstable();
        let hops = ((150.0 / s.spacing_km).round() as usize).max(1);
        let cells: Vec<usize> = s
            .rings(&[top], hops, |j| sorted.binary_search(&j).is_ok())
            .into_iter()
            .map(|(c, _)| c)
            .collect();
        push(out, K::ShieldVolcano, cells);
    }

    // Plume tracks on ocean floor: island chains where any edifice still stands above the
    // sea, seamount chains (guyots) where all have drowned.
    let track = |c: usize| src(g, c) == Source::Hotspot && !cont(c) && pile(c) >= 400.0;
    for comp in comps(s, track) {
        for ch in chunks(s, &comp, pile, 1500.0, 4) {
            let kind = if ch.iter().any(|&c| land(c)) {
                K::IslandChain
            } else {
                K::SeamountChain
            };
            push(out, kind, ch);
        }
    }

    // Plume-head flood basalts: traps on continents, plateaus on the ocean floor.
    let flood = |c: usize| src(g, c) == Source::FloodBasalt && pile(c) >= 400.0;
    for comp in comps(s, |c| flood(c) && cont(c)) {
        for ch in chunks(s, &comp, pile, 800.0, 6) {
            push(out, K::FloodBasalt, ch);
        }
    }
    for comp in comps(s, |c| flood(c) && !cont(c)) {
        for ch in chunks(s, &comp, pile, 800.0, 6) {
            push(out, K::OceanicPlateau, ch);
        }
    }
}
