//! Detection: classifies what the surface processes produced into `Landform` records.
//!
//! Each kind is a connected set of cells passing a process threshold (incision depth,
//! glacial overdeepening, deposit thickness, new land, …). Large sets are split into
//! reaches of a fixed size in km around their strongest cells, so long moraine belts or
//! canyon systems yield separately named parts. A candidate is kept when it is notable
//! in physical terms (depth, volume, extent), so counts follow from the simulation and
//! do not depend on the mesh resolution. When a world produces more notable features than
//! a map can label, all are still recorded; the `landforms.maxLabelled` most notable (the
//! largest of each kind first) get a `label_rank`. `landforms.perKindCap` optionally
//! limits each kind (off by default).

use std::collections::BTreeMap;

use super::{LandformKind as K, Sculpt, Trace};
use crate::graph;
use crate::tectonics::CrustType;

/// One detected candidate.
pub(super) struct Cand {
    pub kind: K,
    pub cells: Vec<usize>,
    pub anchor: usize,
    pub score: f32,
}

/// Splits `cells` into reaches grown from the strongest cells, each within `radius_km`
/// of its seed (through member cells). Reaches smaller than `min` cells are dropped.
pub(super) fn chunks(
    s: &Sculpt<'_>,
    cells: &[usize],
    weight: impl Fn(usize) -> f32,
    radius_km: f64,
    min: usize,
) -> Vec<Vec<usize>> {
    let hops = ((radius_km / s.spacing_km).round() as usize).max(1);
    let mut members: Vec<usize> = cells.to_vec();
    members.sort_unstable();
    let inside = |c: usize| members.binary_search(&c).is_ok();
    let mut taken = std::collections::BTreeSet::new();
    let mut by_w: Vec<(f32, usize)> = cells.iter().map(|&c| (weight(c), c)).collect();
    by_w.sort_by(|a, b| b.0.total_cmp(&a.0).then(a.1.cmp(&b.1)));
    let mut out = Vec::new();
    for &(_, seed) in &by_w {
        if taken.contains(&seed) {
            continue;
        }
        let grown: Vec<usize> = s
            .rings(&[seed], hops, |j| inside(j) && !taken.contains(&j))
            .into_iter()
            .map(|(c, _)| c)
            .collect();
        for &c in &grown {
            taken.insert(c);
        }
        if grown.len() >= min {
            out.push(grown);
        }
    }
    out
}

/// Connected components of `pred` as cell lists.
pub(super) fn comps(s: &Sculpt<'_>, pred: impl Fn(usize) -> bool) -> Vec<Vec<usize>> {
    graph::components(s.mesh, pred)
        .1
        .into_iter()
        .map(|v| v.into_iter().map(|c| c as usize).collect())
        .collect()
}

pub(super) fn argmax(cells: &[usize], f: impl Fn(usize) -> f32) -> usize {
    *cells
        .iter()
        .max_by(|&&a, &&b| f(a).total_cmp(&f(b)).then(b.cmp(&a)))
        .expect("non-empty")
}

fn maxf(cells: &[usize], f: impl Fn(usize) -> f32) -> f32 {
    cells.iter().map(|&c| f(c)).fold(0.0, f32::max)
}

/// Volume (km³) of a per-cell thickness (m).
fn km3(s: &Sculpt<'_>, cells: &[usize], th: impl Fn(usize) -> f32) -> f32 {
    cells
        .iter()
        .map(|&c| f64::from(th(c)) * s.w.cell_area_km2(c) / 1000.0)
        .sum::<f64>() as f32
}

fn area_km2(s: &Sculpt<'_>, cells: &[usize]) -> f32 {
    cells.iter().map(|&c| s.w.cell_area_km2(c)).sum::<f64>() as f32
}

/// Extent (km) along a set of cells: a cell's width plus the largest separation.
fn extent_km(s: &Sculpt<'_>, cells: &[usize]) -> f32 {
    let a = cells[0];
    let far = |from: usize| {
        *cells
            .iter()
            .max_by(|&&x, &&y| {
                s.mesh
                    .dist(from, x)
                    .total_cmp(&s.mesh.dist(from, y))
                    .then(y.cmp(&x))
            })
            .expect("non-empty")
    };
    let b = far(a);
    let c = far(b);
    (s.dist_km(b, c) + s.spacing_km) as f32
}

fn crust(s: &Sculpt<'_>, c: usize) -> Option<CrustType> {
    let g = s.w.geology.as_ref()?;
    (g.crust.len() == s.n()).then(|| CrustType::from_u8(g.crust[c]))
}

/// Smallest extent (km) at which a feature of this kind is notable on a world map. Below
/// it the process still shaped the surface, it is just not named.
fn min_extent_km(kind: K) -> f32 {
    match kind {
        K::Fjord | K::TerminalMoraine | K::MeanderBelt | K::BraidedRiver => 300.0,
        K::OutwashPlain | K::Scabland => 400.0,
        K::Ria | K::BarrierIsland => 250.0,
        K::FingerLake | K::Delta | K::SeaCliff => 200.0,
        K::MoraineIsland | K::MoraineForeland => 150.0,
        K::VolcanicArc => 400.0,
        K::FloodBasalt => 300.0,
        K::SeamountChain => 800.0,
        K::OceanicPlateau => 600.0,
        K::IslandChain => 250.0,
        K::Spit => 120.0,
        K::Mesa => 100.0,
        K::Karst => 150.0,
        K::SinkholePlain => 250.0,
        _ => 0.0,
    }
}

/// Classifies the simulated changes and records them (after the hydrology repair).
pub(super) fn run(s: &mut Sculpt<'_>, t: &Trace, basins: &[Vec<u32>]) {
    let mut cands: Vec<Cand> = Vec::new();
    glacial(s, t, basins, &mut cands);
    fluvial(s, t, &mut cands);
    coastal(s, t, &mut cands);
    layered(s, t, &mut cands);
    super::magma::candidates(s, &mut cands);
    // Most significant first within each kind; kinds in `ALL` order so that composite
    // features (moraine islands) claim their cells before the generic ones.
    cands.sort_by(|a, b| {
        let ka = K::ALL.iter().position(|&k| k == a.kind);
        let kb = K::ALL.iter().position(|&k| k == b.kind);
        ka.cmp(&kb)
            .then(b.score.total_cmp(&a.score))
            .then(a.anchor.cmp(&b.anchor))
    });
    // Notable candidates (minimum physical extent), claimed round-robin: the strongest of
    // every kind first (kinds in `ALL` order), then the second strongest, … so a common
    // kind's many small members never crowd out a rarer kind's best one.
    let mut notable: Vec<(Cand, f32, usize)> = Vec::new();
    for c in cands {
        let ext = extent_km(s, &c.cells);
        if ext < min_extent_km(c.kind) {
            continue;
        }
        let r = notable.iter().filter(|(k, ..)| k.kind == c.kind).count();
        notable.push((c, ext, r));
    }
    let pos = |k: K| K::ALL.iter().position(|&x| x == k);
    notable.sort_by(|a, b| a.2.cmp(&b.2).then(pos(a.0.kind).cmp(&pos(b.0.kind))));
    // Those not mostly covered by a stronger feature are all recorded;
    // `landforms.perKindCap` optionally limits each kind.
    let mut taken = vec![false; s.n()];
    let mut kept: Vec<(Cand, f32)> = Vec::new();
    for (c, ext, _) in notable {
        let open = |x: usize| s.free(x) && !taken[x];
        let free = c.cells.iter().filter(|&&x| open(x)).count();
        if free * 2 < c.cells.len() || !open(c.anchor) {
            continue;
        }
        let n_kind = kept.iter().filter(|(k, _)| k.kind == c.kind).count()
            + s.features.iter().filter(|f| f.kind == c.kind).count();
        if n_kind >= s.cap(c.kind) {
            continue;
        }
        for &x in &c.cells {
            taken[x] = true;
        }
        let notability = ext / min_extent_km(c.kind).max(100.0);
        kept.push((c, notability));
    }
    // Map labels go to the most notable ones on the whole world: the rule-placed features
    // first, then the largest detected feature of each kind, then the second largest, …,
    // each round by notability. Features recorded before detection that are not
    // rule-placed (calderas sculpted from the magma fields) join the detected ones.
    let pre = s.features.len();
    // (feature index, kind, notability), most significant first within each kind.
    let mut entries: Vec<(usize, K, f32)> = (0..pre)
        .filter(|&i| !s.features[i].kind.placed())
        .map(|i| {
            let f = &s.features[i];
            (i, f.kind, f.length_km as f32 / 100.0)
        })
        .collect();
    for (c, notability) in kept {
        let cells: Vec<u32> = c.cells.iter().map(|&x| x as u32).collect();
        if s.record(c.kind, cells, c.anchor, c.score) {
            entries.push((s.features.len() - 1, c.kind, notability));
        }
    }
    let mut seen: Vec<K> = Vec::new();
    let rank: Vec<usize> = entries
        .iter()
        .map(|&(_, k, _)| {
            let r = seen.iter().filter(|&&x| x == k).count();
            seen.push(k);
            r
        })
        .collect();
    let mut order: Vec<usize> = (0..entries.len()).collect();
    order.sort_by(|&a, &b| {
        rank[a]
            .cmp(&rank[b])
            .then(entries[b].2.total_cmp(&entries[a].2))
            .then(a.cmp(&b))
    });
    let max = s.max_labelled();
    let mut next = 0u32;
    for f in s.features.iter_mut().take(pre) {
        if next as usize >= max {
            break;
        }
        if f.kind.placed() {
            f.label_rank = Some(next);
            next += 1;
        }
    }
    for &i in &order {
        if next as usize >= max {
            break;
        }
        s.features[entries[i].0].label_rank = Some(next);
        next += 1;
    }
}

fn glacial(s: &Sculpt<'_>, t: &Trace, basins: &[Vec<u32>], out: &mut Vec<Cand>) {
    if !t.lgm_ice.iter().any(|&b| b) {
        return;
    }
    // Fjords: glacial troughs carved below sea level that the sea now fills.
    let inlet = |c: usize| t.glacial_ero[c] > 50.0 && s.e[c] < 0.0;
    for comp in comps(s, inlet) {
        for ch in chunks(s, &comp, |c| t.glacial_ero[c], 400.0, 1) {
            let drowned = ch.iter().filter(|&&c| s.e0[c] >= 0.0).count();
            if drowned == 0 || maxf(&ch, |c| t.glacial_ero[c]) < 500.0 {
                continue;
            }
            let anchor = argmax(&ch, |c| {
                t.glacial_ero[c] + if s.e0[c] >= 0.0 { 1e4 } else { 0.0 }
            });
            out.push(Cand {
                kind: K::Fjord,
                score: km3(s, &ch, |c| t.glacial_ero[c]),
                cells: ch,
                anchor,
            });
        }
    }
    // Finger lakes: deep, elongated lakes in glacial overdeepenings (troughs scoured
    // along the ice flow), not shallow moraine-dammed ponds.
    let mut lakes: BTreeMap<u32, Vec<usize>> = basins
        .iter()
        .flatten()
        .map(|&c| (s.lake(c as usize), Vec::new()))
        .collect();
    for c in 0..s.n() {
        if let Some(cells) = lakes.get_mut(&s.lake(c)) {
            cells.push(c);
        }
    }
    lakes.remove(&0);
    for (id, cells) in lakes {
        let lk = &s.hy.as_ref().expect("lakes").lakes[id as usize - 1];
        let ext = extent_km(s, &cells);
        let elongated = ext * ext >= 2.5 * area_km2(s, &cells);
        if lk.depth_m < 100.0 || maxf(&cells, |c| t.glacial_ero[c]) < 150.0 || !elongated {
            continue;
        }
        out.push(Cand {
            kind: K::FingerLake,
            anchor: argmax(&cells, |c| -s.e[c]),
            score: lk.depth_m * area_km2(s, &cells) / 1000.0,
            cells,
        });
    }
    // Moraine islands and forelands: glacial deposits that outbuilt today's sea level.
    let new_glacial_land =
        |c: usize| s.e0[c] < 0.0 && s.e[c] >= 0.0 && (t.moraine[c] > 0.0 || t.outwash[c] > 0.0);
    for comp in comps(s, new_glacial_land) {
        if maxf(&comp, |c| s.e[c]) < 8.0 {
            continue;
        }
        let attached = comp.iter().any(|&c| {
            s.mesh
                .neighbors(c)
                .iter()
                .any(|&j| s.e0[j as usize] >= 0.0 && s.e[j as usize] >= 0.0)
        });
        let kind = if attached {
            K::MoraineForeland
        } else {
            K::MoraineIsland
        };
        out.push(Cand {
            kind,
            anchor: argmax(&comp, |c| t.moraine[c]),
            score: km3(s, &comp, |c| t.moraine[c] + t.outwash[c]),
            cells: comp,
        });
    }
    // Terminal / recessional moraine belts on land: net constructional (the bed beneath
    // the margin was not scoured away by the same ice).
    let ridge =
        |c: usize| t.moraine[c] >= 25.0 && s.e[c] >= 0.0 && s.e[c] + t.cut_dam[c] >= s.e0[c];
    for comp in comps(s, ridge) {
        for ch in chunks(s, &comp, |c| t.moraine[c], 300.0, 1) {
            let vol = km3(s, &ch, |c| t.moraine[c]);
            if vol < 800.0 || maxf(&ch, |c| t.moraine[c]) < 100.0 {
                continue;
            }
            out.push(Cand {
                kind: K::TerminalMoraine,
                anchor: argmax(&ch, |c| t.moraine[c]),
                cells: ch,
                score: vol,
            });
        }
    }
    // Outwash plains.
    let plain = |c: usize| t.outwash[c] >= 10.0 && s.e[c] >= 0.0 && t.moraine[c] < 25.0;
    for comp in comps(s, plain) {
        for ch in chunks(s, &comp, |c| t.outwash[c], 300.0, 1) {
            let vol = km3(s, &ch, |c| t.outwash[c]);
            let kept = ch.iter().filter(|&&c| t.cut_dam[c] < 0.5 * t.outwash[c]);
            let mostly_cut = 10 * kept.count() < ch.len();
            if area_km2(s, &ch) < 20_000.0 || vol < 800.0 || mostly_cut {
                continue;
            }
            out.push(Cand {
                kind: K::OutwashPlain,
                anchor: argmax(&ch, |c| t.outwash[c]),
                cells: ch,
                score: vol,
            });
        }
    }
    // Scablands along megaflood paths.
    for path in &t.flood_paths {
        let seeds: Vec<usize> = path.iter().map(|&c| c as usize).collect();
        let cells: Vec<usize> = s
            .rings(&seeds, 1, |j| t.flood[j] >= 20.0)
            .into_iter()
            .map(|(c, _)| c)
            .filter(|&c| t.flood[c] >= 20.0 && s.e[c] >= 0.0)
            .collect();
        if cells.len() < 2 || km3(s, &cells, |c| t.flood[c]) < 150.0 {
            continue;
        }
        out.push(Cand {
            kind: K::Scabland,
            anchor: argmax(&cells, |c| t.flood[c]),
            score: km3(s, &cells, |c| t.flood[c]),
            cells,
        });
    }
    // Drumlin fields and eskers.
    for comp in comps(s, |c| t.drumlin[c]) {
        if area_km2(s, &comp) >= 20_000.0 {
            out.push(Cand {
                kind: K::DrumlinField,
                anchor: comp[comp.len() / 2],
                score: area_km2(s, &comp),
                cells: comp,
            });
        }
    }
    for comp in comps(s, |c| t.esker[c]) {
        let len = extent_km(s, &comp);
        if len >= 180.0 {
            out.push(Cand {
                kind: K::Esker,
                anchor: comp[comp.len() / 2],
                cells: comp,
                score: len,
            });
        }
    }
}

fn fluvial(s: &Sculpt<'_>, t: &Trace, out: &mut Vec<Cand>) {
    if s.hy.is_none() {
        return;
    }
    // Canyons and gorges: reaches the incision wave cut deeply.
    // (Under the former ice the valleys are glacial troughs, not river cuts.)
    let cut = |c: usize| t.incision[c] >= 150.0 && s.e[c] >= 0.0 && !t.lgm_ice[c];
    for comp in comps(s, cut) {
        for ch in chunks(s, &comp, |c| t.incision[c], 350.0, 2) {
            let deepest = maxf(&ch, |c| t.incision[c]);
            if deepest < 550.0 || extent_km(s, &ch) < 150.0 {
                continue;
            }
            // Walls: the two highest uncut neighbours above the channel.
            let wall = maxf(&ch, |c| {
                let mut v: Vec<f32> = s
                    .mesh
                    .neighbors(c)
                    .iter()
                    .map(|&j| j as usize)
                    .filter(|&j| t.incision[j] < 50.0)
                    .map(|j| s.e[j])
                    .collect();
                v.sort_by(|a, b| b.total_cmp(a));
                match v.len() {
                    0 => 0.0,
                    1 => v[0] - s.e[c],
                    _ => 0.5 * (v[0] + v[1]) - s.e[c],
                }
            });
            let range = ch
                .iter()
                .filter(|&&c| {
                    matches!(
                        crust(s, c),
                        Some(CrustType::Orogen | CrustType::VolcanicArc)
                    ) || s.rough[c] > 0.6
                })
                .count()
                * 2
                > ch.len();
            if range && wall < 900.0 {
                continue;
            }
            let kind = if range { K::Gorge } else { K::Canyon };
            out.push(Cand {
                kind,
                anchor: argmax(&ch, |c| t.incision[c]),
                score: deepest * extent_km(s, &ch) / 1000.0 + wall / 1000.0,
                cells: ch,
            });
        }
    }
    // Rias: lowstand valleys drowned by the transgression and not refilled.
    let ria = |c: usize| t.lowstand[c] > 0.0 && s.e[c] < 0.0 && s.e0[c] >= 0.0;
    for comp in comps(s, ria) {
        let deepest = maxf(&comp, |c| -s.e[c]);
        let q = maxf(&comp, |c| s.q(c));
        let feeder = comp
            .iter()
            .flat_map(|&c| s.donors_of(c).iter().map(|&d| s.q(d as usize)))
            .fold(q, f32::max);
        if deepest < 40.0 || feeder < 300.0 {
            continue;
        }
        out.push(Cand {
            kind: K::Ria,
            anchor: argmax(&comp, |c| t.lowstand[c]),
            score: deepest * crate::math::lnf(1.0 + feeder),
            cells: comp,
        });
    }
    // Deltas: land built into the sea at river mouths.
    let delta = |c: usize| t.delta_dep[c] > 0.0 && s.e[c] >= 0.0 && s.e0[c] < 0.0;
    for comp in comps(s, delta) {
        // Include the feeding mouth cells.
        let mut cells = comp.clone();
        let mut q = 0.0f32;
        for &c in &comp {
            for &j in s.mesh.neighbors(c) {
                let j = j as usize;
                if s.e0[j] >= 0.0 && s.order(j) >= 1 && !cells.contains(&j) {
                    q = q.max(s.q(j));
                    cells.push(j);
                }
            }
        }
        if q < 1000.0 {
            continue;
        }
        out.push(Cand {
            kind: K::Delta,
            anchor: argmax(&comp, |c| t.delta_dep[c]),
            score: area_km2(s, &comp) * crate::math::lnf(1.0 + q),
            cells,
        });
    }
    // Alluvial fans: thick deposits where steep channels meet the lowland.
    let fan = |c: usize| {
        t.fluvial_dep[c] >= 8.0
            && s.e[c] >= 0.0
            && s.q(c) < 3000.0
            && s.donors_of(c)
                .iter()
                .any(|&d| s.e0[d as usize] - s.e0[c] > 400.0)
    };
    for comp in comps(s, fan) {
        let vol = km3(s, &comp, |c| t.fluvial_dep[c]);
        if vol < 60.0 {
            continue;
        }
        out.push(Cand {
            kind: K::AlluvialFan,
            anchor: argmax(&comp, |c| t.fluvial_dep[c]),
            cells: comp,
            score: vol,
        });
    }
    // Meander belts: aggrading floodplains of big, gentle rivers.
    let belt = |c: usize| {
        let Some(r) = s.rcv(c) else { return false };
        let slope = (s.e[c] - s.e[r]).max(0.0) / (s.dist_km(c, r) * 1000.0) as f32;
        t.fluvial_dep[c] > 1.0 && s.q(c) >= 1500.0 && slope < 3e-4 && s.e[c] >= 0.0
    };
    for comp in comps(s, belt) {
        for ch in chunks(s, &comp, |c| s.q(c), 400.0, 2) {
            let len = extent_km(s, &ch);
            if len < 250.0 {
                continue;
            }
            out.push(Cand {
                kind: K::MeanderBelt,
                anchor: argmax(&ch, |c| s.q(c)),
                score: len * crate::math::lnf(1.0 + maxf(&ch, |c| s.q(c))),
                cells: ch,
            });
        }
    }
    // Braided rivers: rivers running over thick fresh outwash or fed by glaciers today.
    let glacier_fed = |c: usize| {
        s.w.epoch.as_ref().is_some_and(|e| {
            e.ice.len() == s.n()
                && e.ice[c] < 0.5
                && s.donors_of(c).iter().any(|&d| e.ice[d as usize] >= 0.5)
        })
    };
    let braid = |c: usize| {
        s.order(c) >= 2
            && s.e[c] >= 0.0
            && s.lake(c) == 0
            && s.q(c) >= 100.0
            && (t.outwash[c] >= 10.0 || glacier_fed(c))
            && s.rcv(c).is_some_and(|r| {
                let slope = (s.e[c] - s.e[r]).max(0.0) / (s.dist_km(c, r) * 1000.0) as f32;
                (3e-4..1.5e-2).contains(&slope)
            })
    };
    for comp in comps(s, braid) {
        let len = extent_km(s, &comp);
        if len < 200.0 {
            continue;
        }
        out.push(Cand {
            kind: K::BraidedRiver,
            anchor: argmax(&comp, |c| s.q(c)),
            score: len,
            cells: comp,
        });
    }
}

fn coastal(s: &Sculpt<'_>, t: &Trace, out: &mut Vec<Cand>) {
    // New land built by the littoral drift.
    let built = |c: usize| t.coast_dep[c] > 0.0 && s.e[c] >= 0.0 && s.e0[c] < 0.0;
    let comps_new = comps(s, built);
    if !comps_new.is_empty() {
        // Pre-existing landmasses (today's land without the new cells).
        let (land_id, land) = graph::components(s.mesh, |c| s.e0[c] >= 0.0 && s.e[c] >= 0.0);
        for comp in comps_new {
            let mut touch: Vec<u32> = comp
                .iter()
                .flat_map(|&c| s.mesh.neighbors(c).iter().map(|&j| land_id[j as usize]))
                .filter(|&k| k != u32::MAX)
                .collect();
            touch.sort_unstable();
            touch.dedup();
            let small = touch.iter().any(|&k| land[k as usize].len() <= 6);
            let kind = match touch.len() {
                0 => K::BarrierIsland,
                1 => K::Spit,
                _ if small => K::Tombolo,
                _ => K::BarrierIsland,
            };
            // A spit projects from the coast with water on both sides; new land lying
            // along the shore all its length is a prograded beach plain, not named.
            let attached = comp
                .iter()
                .filter(|&&c| {
                    s.mesh
                        .neighbors(c)
                        .iter()
                        .any(|&j| land_id[j as usize] != u32::MAX)
                })
                .count();
            if kind == K::Spit && attached * 3 > comp.len() * 2 {
                continue;
            }
            // Barriers come with the lagoon behind them.
            let mut cells = comp.clone();
            if kind == K::BarrierIsland {
                for &c in &comp {
                    for &j in s.mesh.neighbors(c) {
                        let j = j as usize;
                        if s.e[j] < 0.0
                            && s.mesh
                                .neighbors(j)
                                .iter()
                                .any(|&x| land_id[x as usize] != u32::MAX)
                            && !cells.contains(&j)
                        {
                            cells.push(j);
                        }
                    }
                }
            }
            out.push(Cand {
                kind,
                anchor: argmax(&comp, |c| t.coast_dep[c]),
                score: extent_km(s, &comp),
                cells,
            });
        }
    }
    // Sea cliffs: high coasts retreating under strong waves.
    let cliff = |c: usize| t.cliff[c] >= CLIFF_MIN && s.e[c] >= 0.0;
    for comp in comps(s, cliff) {
        for ch in chunks(s, &comp, |c| t.cliff[c], 250.0, 1) {
            let len = extent_km(s, &ch);
            if len < 150.0 {
                continue;
            }
            out.push(Cand {
                kind: K::SeaCliff,
                anchor: argmax(&ch, |c| t.cliff[c]),
                score: ch.iter().map(|&c| t.cliff[c]).sum::<f32>() * len / 100.0,
                cells: ch,
            });
        }
    }
}

/// Cliff retreat index above which a coast reads as sea cliffs.
const CLIFF_MIN: f32 = 20.0;

/// Mesas and buttes, tower karst and sinkhole plains from the layered-cover processes.
fn layered(s: &Sculpt<'_>, t: &Trace, out: &mut Vec<Cand>) {
    // Cliff height (m) of a surviving cap above the stripped ground next to it.
    let scarp = |c: usize| -> f32 {
        if !t.caprock[c] {
            return 0.0;
        }
        s.mesh
            .neighbors(c)
            .iter()
            .map(|&j| j as usize)
            .filter(|&j| t.stripped[j] >= MESA_STRIP)
            .map(|j| s.e[c] - s.e[j])
            .fold(0.0, f32::max)
    };
    // Mesa and butte country: remnant caps standing in the stripped ground around them.
    let part = |c: usize| s.e[c] >= 0.0 && (t.stripped[c] >= MESA_STRIP || scarp(c) >= MESA_CLIFF);
    for comp in comps(s, part) {
        for ch in chunks(s, &comp, scarp, 400.0, 2) {
            let remnants: Vec<usize> = ch
                .iter()
                .copied()
                .filter(|&c| scarp(c) >= MESA_CLIFF)
                .collect();
            if remnants.is_empty() || maxf(&ch, scarp) < 1.5 * MESA_CLIFF {
                continue;
            }
            out.push(Cand {
                kind: K::Mesa,
                anchor: argmax(&remnants, scarp),
                score: remnants.iter().map(|&c| scarp(c)).sum::<f32>() / 100.0
                    + km3(s, &ch, |c| t.stripped[c]) / 1000.0,
                cells: ch,
            });
        }
    }
    // Karst: limestone dissolved deeply enough to rule the drainage.
    let karst = |c: usize| t.karst[c] >= super::layered::KARST_MIN && s.e[c] >= 0.0;
    for comp in comps(s, karst) {
        for ch in chunks(s, &comp, |c| t.karst[c], 600.0, 3) {
            let towers = ch.iter().filter(|&&c| t.tower[c]).count();
            let mean = ch.iter().map(|&c| t.karst[c]).sum::<f32>() / ch.len() as f32;
            if mean < 1.5 * super::layered::KARST_MIN {
                continue;
            }
            let kind = if towers * 5 >= ch.len() {
                K::Karst
            } else {
                K::SinkholePlain
            };
            let anchor = if towers > 0 {
                argmax(&ch, |c| if t.tower[c] { t.karst[c] } else { 0.0 })
            } else {
                argmax(&ch, |c| t.karst[c])
            };
            out.push(Cand {
                kind,
                anchor,
                score: km3(s, &ch, |c| t.karst[c]) / 1000.0,
                cells: ch,
            });
        }
    }
}

/// Stripped depth (m) around a mesa and the least cliff (m) that makes one.
const MESA_STRIP: f32 = 80.0;
const MESA_CLIFF: f32 = 120.0;
