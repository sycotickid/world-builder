//! Terrain statistics of a height raster, measured the way Earth surveys measure them, so
//! detail relief can be checked against Earth targets (`docs/design/lowland-detail.md`).
//!
//! All statistics take a row-major raster of heights (m) with square pixels of `pixel_m`
//! and an optional mask of pixels to count (land outside lakes).

use rayon::prelude::*;

use super::lowland::{Lowland, lowland_patch};
use super::{Cascade, CubeGrid, GeoBox, PatchId, PatchSet, patches_at, try_sample_area};
use crate::detail_rivers::CoarseRivers;
use crate::math::{self, Vec3};
use crate::render::{ElevationDetail, Sampler};
use crate::rng::Key;
use crate::world::World;

/// Earth-comparable statistics of one raster.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct TerrainStats {
    /// Median local relief (max − min) in 1 km windows (m).
    pub relief_1km: f64,
    /// Median local relief in 9.6 km windows, Hammond's landform window (m).
    pub relief_10km: f64,
    /// Share of counted pixels with a slope under 8 %, Hammond's "gently sloping".
    pub gentle: f64,
    /// Median and 90th percentile slope (m/m).
    pub slope_p50: f64,
    pub slope_p90: f64,
    /// Share of counted pixels with a slope under 0.1 % (flats: floodplains, terraces).
    pub flat: f64,
    /// Mean hypsometric integral of 9.6 km windows (Strahler 1952).
    pub hypsometric: f64,
}

/// Slope (m/m) of every pixel from central differences (one-sided at the edges).
pub fn slopes(h: &[f32], w: usize, ht: usize, pixel_m: f64) -> Vec<f32> {
    let at = |x: usize, y: usize| f64::from(h[y * w + x]);
    let mut out = vec![0.0f32; w * ht];
    for y in 0..ht {
        for x in 0..w {
            let (x0, x1) = (x.saturating_sub(1), (x + 1).min(w - 1));
            let (y0, y1) = (y.saturating_sub(1), (y + 1).min(ht - 1));
            let gx = (at(x1, y) - at(x0, y)) / ((x1 - x0).max(1) as f64 * pixel_m);
            let gy = (at(x, y1) - at(x, y0)) / ((y1 - y0).max(1) as f64 * pixel_m);
            out[y * w + x] = crate::math::sqrt(gx * gx + gy * gy) as f32;
        }
    }
    out
}

fn quantile(mut v: Vec<f64>, q: f64) -> f64 {
    if v.is_empty() {
        return f64::NAN;
    }
    v.sort_by(f64::total_cmp);
    v[((v.len() - 1) as f64 * q).round() as usize]
}

/// Relief (max − min over counted pixels) of windows of `win` pixels, stepped by half a
/// window; windows with under half their pixels counted are left out. Also returns each
/// window's hypsometric integral `(mean − min) / (max − min)`.
fn windows(h: &[f32], mask: &[bool], w: usize, ht: usize, win: usize) -> Vec<(f64, f64)> {
    let win = win.clamp(2, w.min(ht));
    let step = (win / 2).max(1);
    let mut out = Vec::new();
    let mut y0 = 0;
    while y0 + win <= ht {
        let mut x0 = 0;
        while x0 + win <= w {
            let (mut lo, mut hi, mut sum, mut n) = (f64::MAX, f64::MIN, 0.0, 0usize);
            for y in y0..y0 + win {
                for x in x0..x0 + win {
                    let i = y * w + x;
                    if mask[i] {
                        let v = f64::from(h[i]);
                        lo = lo.min(v);
                        hi = hi.max(v);
                        sum += v;
                        n += 1;
                    }
                }
            }
            if 2 * n >= win * win {
                let hyps = if hi > lo {
                    (sum / n as f64 - lo) / (hi - lo)
                } else {
                    0.5
                };
                out.push((hi - lo, hyps));
            }
            x0 += step;
        }
        y0 += step;
    }
    out
}

/// [`TerrainStats`] of a raster; `mask` selects the pixels counted (all when `None`).
pub fn terrain_stats(
    h: &[f32],
    w: usize,
    ht: usize,
    pixel_m: f64,
    mask: Option<&[bool]>,
) -> TerrainStats {
    let all = vec![true; w * ht];
    let mask = mask.unwrap_or(&all);
    let s = slopes(h, w, ht, pixel_m);
    let counted: Vec<f64> = (0..w * ht)
        .filter(|&i| mask[i])
        .map(|i| f64::from(s[i]))
        .collect();
    let n = counted.len().max(1) as f64;
    let gentle = counted.iter().filter(|&&v| v < 0.08).count() as f64 / n;
    let flat = counted.iter().filter(|&&v| v < 0.001).count() as f64 / n;
    let w1 = windows(h, mask, w, ht, (1000.0 / pixel_m).round() as usize);
    let w10 = windows(h, mask, w, ht, (9600.0 / pixel_m).round() as usize);
    let hyps = if w10.is_empty() {
        f64::NAN
    } else {
        w10.iter().map(|v| v.1).sum::<f64>() / w10.len() as f64
    };
    TerrainStats {
        relief_1km: quantile(w1.iter().map(|v| v.0).collect(), 0.5),
        relief_10km: quantile(w10.iter().map(|v| v.0).collect(), 0.5),
        gentle,
        slope_p50: quantile(counted.clone(), 0.5),
        slope_p90: quantile(counted, 0.9),
        flat,
        hypsometric: hyps,
    }
}

/// Channel length per area (km⁻¹): pixels whose drainage area is at least `min_area_km2`,
/// each counted as one pixel length, over the counted area.
pub fn drainage_density(area_km2: &[f32], mask: &[bool], pixel_m: f64, min_area_km2: f64) -> f64 {
    let n = mask.iter().filter(|&&m| m).count();
    if n == 0 {
        return f64::NAN;
    }
    let chan = (0..area_km2.len())
        .filter(|&i| mask[i] && f64::from(area_km2[i]) >= min_area_km2)
        .count();
    let km = pixel_m / 1000.0;
    chan as f64 * km / (n as f64 * km * km)
}

/// Kinds of low-relief site the lowland checks measure (`docs/design/lowland-detail.md`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SiteKind {
    /// Gently rolling land: little coarse relief, humid enough for streams.
    Plain,
    /// Hills: coarse relief of 180–350 m.
    Hills,
    /// Land next to the sea.
    Coast,
    /// Along a river with at least 300 m³/s.
    Valley,
    /// Dry land (under 40 mm/yr of runoff).
    Desert,
}

impl SiteKind {
    pub const ALL: [SiteKind; 5] = [
        SiteKind::Plain,
        SiteKind::Hills,
        SiteKind::Coast,
        SiteKind::Valley,
        SiteKind::Desert,
    ];

    pub fn name(self) -> &'static str {
        match self {
            SiteKind::Plain => "plain",
            SiteKind::Hills => "hills",
            SiteKind::Coast => "coast",
            SiteKind::Valley => "valley",
            SiteKind::Desert => "desert",
        }
    }
}

fn is_lake(world: &World, c: usize) -> bool {
    world.hydro.as_ref().is_some_and(|h| h.lake[c] != 0)
}

/// A coarse land cell of `kind` below the detail-erosion gate's relief: among the matching
/// cells, the first in a hashed order (deterministic, spread over the world).
pub fn pick_site(world: &World, kind: SiteKind) -> Option<usize> {
    let hy = world.hydro.as_ref()?;
    let relief = world.relief();
    let sea_near = |c: usize| {
        world
            .mesh
            .neighbors(c)
            .iter()
            .any(|&n| world.elevation[n as usize] < 0.0)
    };
    let ok = |c: usize| {
        let (e, r, q, ro) = (
            world.elevation[c],
            relief[c],
            hy.discharge[c],
            hy.runoff_mm[c],
        );
        if e < 0.0 || is_lake(world, c) || f64::from(r) >= crate::render::DETAIL_RELIEF_M.0 {
            return false;
        }
        let dry = world
            .mesh
            .neighbors(c)
            .iter()
            .all(|&n| world.elevation[n as usize] >= 0.0 && !is_lake(world, n as usize));
        match kind {
            SiteKind::Plain => r < 120.0 && (30.0..400.0).contains(&e) && ro >= 100.0 && dry,
            SiteKind::Hills => r >= 180.0 && ro >= 100.0 && dry,
            SiteKind::Coast => sea_near(c) && e >= 5.0 && ro >= 50.0,
            SiteKind::Valley => q >= 300.0 && !sea_near(c) && dry && ro >= 50.0,
            SiteKind::Desert => ro < 40.0 && e >= 50.0 && dry,
        }
    };
    let key = Key(0x10_17_1a_4d).derive("lowland-site");
    let order = match kind {
        SiteKind::Plain => 0,
        SiteKind::Hills => 1,
        SiteKind::Coast => 2,
        SiteKind::Valley => 3,
        SiteKind::Desert => 4,
    };
    (0..world.mesh.len())
        .filter(|&c| ok(c))
        .min_by_key(|&c| (key.hash(order, c as u64, 0), c))
}

/// A box's surfaces at the lowland layer's resolution: the plain sampler's heights and the
/// lowland layer's as rendered (with the detail-erosion gate shut), the lowland network's
/// drainage area, and per pixel whether it is land (not lake), floodplain or channel, its
/// detail-erosion gate and lowland weight; plus the drawn rivers' points (pixel, drainage
/// area km²).
pub struct LowlandBox {
    pub w: usize,
    pub h: usize,
    pub pixel_m: f64,
    pub plain: Vec<f32>,
    pub lowland: Vec<f32>,
    pub area_km2: Vec<f32>,
    pub land: Vec<bool>,
    pub floodplain: Vec<bool>,
    pub gate: Vec<f64>,
    pub weight: Vec<f64>,
    pub channel: Vec<bool>,
    pub rivers: Vec<(usize, f64)>,
}

/// Builds the lowland layer's patches over `bbox` (on this thread's pool) and samples the
/// box's surfaces.
pub fn lowland_box(
    world: &World,
    rivers: &CoarseRivers,
    cascade: &Cascade,
    bbox: &GeoBox,
) -> LowlandBox {
    let level = cascade
        .lowland_level()
        .expect("a cascade with a lowland layer");
    let model = cascade.lowland.expect("a cascade with a lowland layer");
    let prm = cascade.params(level);
    let (w, h) = bbox.raster(prm.res_km, world.radius_km());
    let pts: Vec<Vec3> = (0..w * h).map(|i| bbox.pixel(w, h, i % w, i / w)).collect();
    let grid = CubeGrid::new(world.radius_km(), prm.res_km);
    let ids = patches_at(world, prm, &pts);
    let built: Vec<(PatchId, Lowland)> = ids
        .par_iter()
        .map(|&id| {
            let l = lowland_patch(world, rivers, &grid, prm, &model, id, &|| false)
                .expect("not stopped");
            (id, l)
        })
        .collect();
    let mask = |l: &Lowland, m: &[bool]| {
        let mut p = l.patch.clone();
        p.height = m.iter().map(|&f| f32::from(u8::from(f))).collect();
        std::sync::Arc::new(p)
    };
    let (mut set, mut flood_set, mut channel_set) =
        (PatchSet::new(), PatchSet::new(), PatchSet::new());
    for (id, l) in built {
        flood_set.insert(id, mask(&l, &l.floodplain));
        channel_set.insert(id, mask(&l, &l.channel));
        set.insert(id, std::sync::Arc::new(l.patch));
    }
    type Pixel = (f32, f32, f32, bool, f64, f64, bool, bool);
    let source = LowlandOnly { prm, set: &set };
    let rows: Vec<Vec<Pixel>> = (0..h)
        .into_par_iter()
        .map(|y| {
            let mut sampler = Sampler::new(world);
            let mut rendered = Sampler::with_detail(world, Some(&source));
            (0..w)
                .map(|x| {
                    let p = pts[y * w + x];
                    let inputs = sampler.detail_inputs(p);
                    let low = rendered.elevation(p);
                    let area = try_sample_area(world, prm, &set, p).expect("built").1;
                    let fp = try_sample_area(world, prm, &flood_set, p).expect("built").0;
                    let ch = try_sample_area(world, prm, &channel_set, p)
                        .expect("built")
                        .0;
                    let weight = model.weight_at(&mut sampler, p);
                    let land = inputs.elevation > 0.0 && inputs.lake_weight <= 0.3;
                    let flood = fp >= 0.5;
                    (
                        inputs.elevation,
                        low,
                        area,
                        flood,
                        inputs.gate,
                        weight,
                        land,
                        ch >= 0.5,
                    )
                })
                .collect()
        })
        .collect();
    let cells: Vec<_> = rows.into_iter().flatten().collect();
    let pixel_m = bbox.size_km(world.radius_km()).1 * 1000.0 / h as f64;
    let mut out = LowlandBox {
        w,
        h,
        pixel_m,
        plain: cells.iter().map(|c| c.0).collect(),
        lowland: cells.iter().map(|c| c.1).collect(),
        area_km2: cells.iter().map(|c| c.2).collect(),
        floodplain: cells.iter().map(|c| c.3).collect(),
        gate: cells.iter().map(|c| c.4).collect(),
        weight: cells.iter().map(|c| c.5).collect(),
        land: cells.iter().map(|c| c.6).collect(),
        channel: cells.iter().map(|c| c.7).collect(),
        rivers: Vec::new(),
    };
    out.rivers = drawn_river_pixels(world, rivers, bbox, &out);
    out
}

/// Pixels of the box the drawn rivers cross (densified to the pixel size), with their
/// drainage area (km²): coarse lines where no trunk draws them, trunks on their planform.
fn drawn_river_pixels(
    world: &World,
    rivers: &CoarseRivers,
    bbox: &GeoBox,
    b: &LowlandBox,
) -> Vec<(usize, f64)> {
    let step = b.pixel_m / 1000.0 / world.radius_km();
    let spacing = world.mesh.spacing;
    let pixel = |p: Vec3| -> Option<usize> {
        let (lat, lon) = math::to_lat_lon(p);
        let fx = (lon - bbox.lon_min) / (bbox.lon_max - bbox.lon_min) * b.w as f64;
        let fy = (bbox.lat_max - lat) / (bbox.lat_max - bbox.lat_min) * b.h as f64;
        (fx >= 0.0 && fy >= 0.0 && fx < b.w as f64 && fy < b.h as f64)
            .then(|| fy as usize * b.w + fx as usize)
    };
    let mut out = Vec::new();
    for (li, l) in rivers.lines.iter().enumerate() {
        let area = f64::from(l.discharge) / super::trunks::Q_PER_KM2;
        for seg in l.pts.windows(2) {
            let n = (math::angle(seg[0], seg[1]) / step).ceil().max(1.0) as usize;
            for k in 0..n {
                let t = k as f64 / n as f64;
                let p = math::normalize(math::add(
                    math::scale(seg[0], 1.0 - t),
                    math::scale(seg[1], t),
                ));
                if let Some(i) = pixel(p)
                    && !rivers.trunk_covers(li as u32, p, 0.5 * spacing)
                {
                    out.push((i, area));
                }
            }
        }
    }
    if let Some(t) = rivers.trunks() {
        for (pi, piece) in t.pieces.iter().enumerate() {
            let (a, c) = (&t.nodes[piece.n0 as usize], &t.nodes[piece.n1 as usize]);
            let n = (piece.len_m * 3.0 / b.pixel_m).ceil().max(2.0) as usize;
            for k in 0..=n {
                let f = k as f64 / n as f64;
                let p = t.planform(pi, piece.psi0 + piece.dpsi * f, b.pixel_m);
                if let Some(i) = pixel(p) {
                    out.push((i, (a.area + (c.area - a.area) * f) * 1e-6));
                }
            }
        }
    }
    out
}

/// A detail source with only a lowland layer: what a high-detail area renders where the
/// detail-erosion gate is shut.
struct LowlandOnly<'a> {
    prm: &'a super::DetailParams,
    set: &'a PatchSet,
}

impl ElevationDetail for LowlandOnly<'_> {
    fn eroded(&self, _world: &World, _p: Vec3) -> Option<f32> {
        None
    }

    fn lowland(&self, world: &World, p: Vec3, plain: f32) -> Option<f32> {
        crate::detail_view::lowland_height(world, self.prm, self.set, p, plain)
    }
}

/// One pass bound of the design note and its measured value.
#[derive(Clone, Debug)]
pub struct Bound {
    pub name: &'static str,
    pub pass: bool,
    pub value: String,
}

/// Mean (rms, max) of the difference `b − a` over blocks of `block` pixels with at least
/// half their pixels in `mask` (m).
pub fn block_shift(
    a: &[f32],
    b: &[f32],
    mask: &[bool],
    w: usize,
    h: usize,
    block: usize,
) -> (f64, f64) {
    let (mut sq, mut n, mut max) = (0.0, 0usize, 0.0f64);
    for by in (0..h).step_by(block) {
        for bx in (0..w).step_by(block) {
            let (mut d, mut cnt) = (0.0, 0usize);
            for y in by..(by + block).min(h) {
                for x in bx..(bx + block).min(w) {
                    let i = y * w + x;
                    if mask[i] {
                        d += f64::from(b[i]) - f64::from(a[i]);
                        cnt += 1;
                    }
                }
            }
            if cnt * 2 >= block * block {
                let d = d / cnt as f64;
                sq += d * d;
                n += 1;
                max = max.max(d.abs());
            }
        }
    }
    (math::sqrt(sq / n.max(1) as f64), max)
}

impl LowlandBox {
    /// Land outside floodplains.
    pub fn upland(&self) -> Vec<bool> {
        (0..self.land.len())
            .map(|i| self.land[i] && !self.floodplain[i])
            .collect()
    }

    /// Mean lowland weight over land.
    pub fn mean_weight(&self) -> f64 {
        let (s, n) = (0..self.land.len())
            .filter(|&i| self.land[i])
            .fold((0.0, 0usize), |(s, n), i| (s + self.weight[i], n + 1));
        s / n.max(1) as f64
    }

    /// Drawn river points on land: the share with a pixel carrying at least a quarter of the
    /// river's drainage area within 250 m, and the median height of the river pixel above
    /// the lowest land within 500 m (m).
    pub fn rivers_in_valleys(&self) -> (f64, f64, usize) {
        let near = (250.0 / self.pixel_m).round() as i64;
        let wide = (500.0 / self.pixel_m).round() as i64;
        let (mut hit, mut n, mut above) = (0usize, 0usize, Vec::new());
        for &(i, area) in self.rivers.iter().step_by(4) {
            if !self.land[i] {
                continue;
            }
            let (x, y) = ((i % self.w) as i64, (i / self.w) as i64);
            n += 1;
            let mut found = false;
            let mut lo = f32::MAX;
            for dy in -wide..=wide {
                for dx in -wide..=wide {
                    let (xx, yy) = (x + dx, y + dy);
                    if xx < 0 || yy < 0 || xx >= self.w as i64 || yy >= self.h as i64 {
                        continue;
                    }
                    let k = yy as usize * self.w + xx as usize;
                    if !self.land[k] {
                        continue;
                    }
                    lo = lo.min(self.lowland[k]);
                    if dx.abs() <= near
                        && dy.abs() <= near
                        && f64::from(self.area_km2[k]) >= 0.25 * area
                    {
                        found = true;
                    }
                }
            }
            hit += usize::from(found);
            above.push(f64::from(self.lowland[i] - lo));
        }
        (hit as f64 / n.max(1) as f64, quantile(above, 0.5), n)
    }

    /// The design note's pass bounds B1–B10 for this box, a site of `kind`. The bounds on the
    /// shape of the relief (B3, B5–B8) apply where the lowland layer is the main relief
    /// (mean weight ≥ 0.5): below that the surface is mostly the plain sampler's, kept as it
    /// is on near-flat land. The bounds against harm (B1, B2, B4, B9, B10) apply everywhere.
    pub fn bounds(&self, kind: SiteKind) -> Vec<Bound> {
        let gentle = if kind == SiteKind::Plain { 0.8 } else { 0.5 };
        let weight = self.mean_weight();
        let shaped = weight >= 0.5;
        let flooded = (0..self.land.len())
            .filter(|&i| self.land[i] && self.floodplain[i])
            .count();
        let mask = Some(&self.land[..]);
        let upland = self.upland();
        let ls = terrain_stats(&self.lowland, self.w, self.h, self.pixel_m, mask);
        let ps = terrain_stats(&self.plain, self.w, self.h, self.pixel_m, mask);
        let us = terrain_stats(&self.lowland, self.w, self.h, self.pixel_m, Some(&upland));
        let block = (5000.0 / self.pixel_m).round() as usize;
        let shift = block_shift(&self.plain, &self.lowland, &upland, self.w, self.h, block);
        let land = self.land.iter().filter(|&&l| l).count();
        let sunk = (0..self.land.len())
            .filter(|&i| self.land[i] && self.lowland[i] <= 0.5)
            .count();
        let water_kept = (0..self.land.len())
            .filter(|&i| self.plain[i] <= 0.0)
            .all(|i| self.lowland[i] == self.plain[i]);
        let (hit, _, rivers) = self.rivers_in_valleys();
        let channels = (0..self.land.len())
            .filter(|&i| self.land[i] && self.channel[i])
            .count();
        let dd = channels as f64 * self.pixel_m
            / (land.max(1) as f64 * self.pixel_m * self.pixel_m)
            * 1000.0;
        let r = us.relief_1km / us.relief_10km;
        let spread = us.slope_p90 / us.slope_p50;
        vec![
            Bound {
                name: "B1 5 km mean shift rms ≤ 3 m, max ≤ 8 m",
                pass: shift.0 <= 3.0 && shift.1 <= 8.0,
                value: format!("{:.1} / {:.1} m", shift.0, shift.1),
            },
            Bound {
                name: "B2 9.6 km relief within max(10 m, 25 %) of the plain surface's",
                pass: (ls.relief_10km - ps.relief_10km).abs() <= (0.25 * ps.relief_10km).max(10.0),
                value: format!("{:.1} m against {:.1} m", ls.relief_10km, ps.relief_10km),
            },
            Bound {
                name: "B3 1 km / 9.6 km relief 0.12–0.45 outside floodplains",
                pass: !shaped || (0.12..=0.45).contains(&r),
                value: format!("{r:.2}"),
            },
            Bound {
                name: "B4 slopes under 8 % on at least 80 % (plains) or 50 % of the land",
                pass: ls.gentle >= gentle,
                value: format!("{:.1} %", 100.0 * ls.gentle),
            },
            Bound {
                name: "B5 p90 / p50 slope 1.8–8 outside floodplains",
                pass: !shaped || (1.8..=8.0).contains(&spread),
                value: format!("{spread:.2} (mean weight {weight:.2})"),
            },
            Bound {
                name: "B6 flats (< 0.1 %) at most 25 % outside floodplains",
                pass: !shaped || us.flat <= 0.25,
                value: format!("{:.1} %", 100.0 * us.flat),
            },
            Bound {
                name: "B7 hypsometric integral 0.35–0.65",
                pass: !shaped || (0.35..=0.65).contains(&ls.hypsometric),
                value: format!(
                    "{:.2} (floodplain {:.0} % of land)",
                    ls.hypsometric,
                    100.0 * flooded as f64 / land.max(1) as f64
                ),
            },
            Bound {
                name: "B8 drainage density of the valley network 0.4–1.8 /km",
                pass: !shaped || (0.4..=1.8).contains(&dd),
                value: format!("{dd:.2} /km"),
            },
            Bound {
                name: "B9 drawn rivers in the lowland network's valleys ≥ 90 %",
                pass: rivers == 0 || hit >= 0.9,
                value: format!("{:.1} % of {rivers} points", 100.0 * hit),
            },
            Bound {
                name: "B10 water unchanged, land under 0.5 m ≤ 1 %",
                pass: water_kept && sunk as f64 <= 0.01 * land as f64,
                value: format!("water kept {water_kept}, {sunk} of {land} land pixels"),
            },
        ]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_plane_has_its_slope_and_relief() {
        let (w, h) = (200, 200);
        let z: Vec<f32> = (0..w * h).map(|i| (i % w) as f32 * 0.05 * 62.5).collect();
        let s = terrain_stats(&z, w, h, 62.5, None);
        assert!((s.slope_p50 - 0.05).abs() < 1e-6, "{s:?}");
        assert_eq!(s.gentle, 1.0);
        assert!((s.relief_1km - 0.05 * 62.5 * 15.0).abs() < 1e-3, "{s:?}");
        assert!((s.hypsometric - 0.5).abs() < 1e-6, "{s:?}");
    }

    #[test]
    fn drainage_density_counts_channel_length() {
        let (w, h) = (100, 100);
        let area: Vec<f32> = (0..w * h)
            .map(|i| if i % w == 50 { 10.0 } else { 0.01 })
            .collect();
        let d = drainage_density(&area, &vec![true; w * h], 100.0, 1.0);
        assert!((d - 1.0 / 10.0).abs() < 1e-9, "{d}");
    }
}
