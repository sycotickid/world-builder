//! Visual QA for the detail-erosion prototype (`worldcore::detail`): finds the highest
//! mountain regions of finished worlds and writes hillshaded panels of
//! [coarse barycentric | current render sampler | eroded | eroded + drainage].
//!
//! `cargo run -p terraforge-worldcore --release --example spur_preview -- <out_dir> [seed,seed,…] [res_km] [size_km] [bench|patch]`
//!
//! `bench` times whole-region requests; `patch` times one patch per level single-threaded.

use std::path::{Path, PathBuf};
use std::time::Instant;

use rayon::prelude::*;
use worldcore::config::{Quality, WorldConfig};
use worldcore::detail::{self, Cascade, CascadeCache, DetailParams, GeoBox};
use worldcore::history::History;
use worldcore::math::{self, Vec3};
use worldcore::palette;
use worldcore::progress::Ctx;
use worldcore::render::Sampler;
use worldcore::world::World;

fn main() {
    let mut args = std::env::args().skip(1);
    let out = PathBuf::from(args.next().unwrap_or_else(|| "spurs".into()));
    let seeds = args.next().unwrap_or_else(|| "terraforge,alpha".into());
    let res: f64 = args.next().and_then(|s| s.parse().ok()).unwrap_or(1.0);
    let size: f64 = args.next().and_then(|s| s.parse().ok()).unwrap_or(500.0);
    let mode = args.next().unwrap_or_default();
    std::fs::create_dir_all(&out).unwrap();
    for seed in seeds.split(',') {
        let cfg = WorldConfig {
            seed: seed.to_string(),
            quality: Quality::Standard,
            ..Default::default()
        };
        let t = Instant::now();
        let world = build(&cfg);
        eprintln!("[{seed}] world: {:.2?}", t.elapsed());
        let nsites = std::env::var("SPUR_SITES")
            .ok()
            .and_then(|s| s.parse().ok())
            .unwrap_or(3);
        let mut sites = mountain_sites(&world, nsites, 2500.0, |_| true);
        // Plus the highest upland with little recent uplift (old, slowly rising range).
        let rm = detail::ReliefModel::default();
        sites.extend(mountain_sites(&world, 1, 2500.0, |c| {
            detail::relief_inputs(&world, &rm, c).erosion_rate < 12.0
        }));
        {
            let rm = detail::ReliefModel::default();
            for lo in [500.0f32, 2000.0, 3500.0] {
                let mut e: Vec<f32> = (0..world.mesh.len())
                    .filter(|&c| world.elevation[c] > lo)
                    .map(|c| detail::relief_inputs(&world, &rm, c).erosion_rate)
                    .collect();
                e.sort_by(f32::total_cmp);
                let q = |f: f64| e.get((e.len() as f64 * f) as usize).copied().unwrap_or(0.0);
                eprintln!(
                    "[{seed}] E (m/Myr) over {} cells above {lo} m: p10 {:.0} p50 {:.0} p90 {:.0} p99 {:.0}",
                    e.len(),
                    q(0.1),
                    q(0.5),
                    q(0.9),
                    q(0.99)
                );
            }
        }
        if mode == "patch" {
            if let Some(&(lat, lon, _)) = sites.first() {
                patch_bench(&world, math::from_lat_lon(lat, lon));
            }
            continue;
        }
        for (k, &(lat, lon, e)) in sites.iter().enumerate() {
            eprintln!("[{seed}] site {k}: {lat:.2},{lon:.2} (cell elev {e:.0} m)");
            site_inputs(&world, math::from_lat_lon(lat, lon));
            let bbox = GeoBox::around(lat, lon, size, world.radius_km());
            let prm = Cascade::new(res);
            let t = Instant::now();
            let mut cache = CascadeCache::default();
            let g = detail::erode_region_cached(&world, bbox, &prm, &mut cache);
            let dt = t.elapsed();
            eprintln!(
                "  {}x{} px at {res} km: {:.2?} ({} patches)",
                g.width, g.height, dt, g.patches
            );
            level_stats(&prm, &cache);
            let name = format!("{seed}_{k}_{}km.png", res);
            render(&world, bbox, &g, res, &out.join(name));
            // Zoom: 160 km at a quarter of the resolution.
            let zres = res * 0.25;
            let zb = GeoBox::around(lat, lon, 160.0, world.radius_km());
            let zp = Cascade::new(zres);
            let t = Instant::now();
            let mut cache = CascadeCache::default();
            let z = detail::erode_region_cached(&world, zb, &zp, &mut cache);
            eprintln!(
                "  zoom {}x{} px at {zres} km: {:.2?} ({} patches)",
                z.width,
                z.height,
                t.elapsed(),
                z.patches
            );
            level_stats(&zp, &cache);
            render(
                &world,
                zb,
                &z,
                zres,
                &out.join(format!("{seed}_{k}_zoom.png")),
            );
        }
        if mode == "bench"
            && let Some(&(lat, lon, _)) = sites.first()
        {
            for r in [2.0, 1.0, 0.5] {
                let bbox = GeoBox::around(lat, lon, 1000.0, world.radius_km());
                let prm = Cascade::new(r);
                let t = Instant::now();
                let g = detail::erode_region(&world, bbox, &prm);
                eprintln!(
                    "[{seed}] bench 1000x1000 km at {r} km: {}x{} px, {} patches, {:.2?} on {} threads",
                    g.width,
                    g.height,
                    g.patches,
                    t.elapsed(),
                    rayon::current_num_threads()
                );
            }
        }
    }
}

/// Relief controls of the coarse cell under `p` and the 5 nearest-ring mean.
fn site_inputs(world: &World, p: Vec3) {
    let c = world.mesh.nearest(p, None) as usize;
    let rm = detail::ReliefModel::default();
    let r = detail::relief_inputs(world, &rm, c);
    let g = world.geology.as_ref();
    let f = |v: Option<&Vec<f32>>| v.and_then(|v| v.get(c)).copied().unwrap_or(f32::NAN);
    eprintln!(
        "    geology: uplift {:.0} m/Myr, uplift_recent {:.0} m, erod {:.2}, age {:.0} Myr, runoff {:.0} mm -> E {:.0} m/Myr, hard {:.2}, sigma28 {:.0} m, smax {:.2}, a_crit {:.2} km2",
        f(g.map(|g| &g.uplift)),
        f(g.map(|g| &g.uplift_recent_m)),
        f(g.map(|g| &g.erodibility)),
        f(g.map(|g| &g.crust_age)),
        f(world.hydro.as_ref().map(|h| &h.runoff_mm)),
        r.erosion_rate,
        r.hardness,
        r.sigma28,
        r.smax,
        r.a_crit * 1e-6
    );
}

/// Mean per-level solver diagnostics of the patches in `cache`.
fn level_stats(cascade: &Cascade, cache: &CascadeCache) {
    for (k, set) in cache.sets.iter().enumerate() {
        let n = set.len().max(1) as f64;
        let (mut lp, mut rr, mut inf, mut leak, mut cap) = (0.0, 0.0, 0.0, 0.0, 0.0f64);
        for p in set.values() {
            lp += p.stats.lp_error_m;
            rr += p.stats.relief_ratio;
            inf += p.stats.inflow_km2;
            leak += p.stats.inflow_leak_km2;
            cap = cap.max(p.stats.capped_frac);
        }
        eprintln!(
            "    L{k} {:.2} km: {} patches, lp err {:.0} m, relief/target {:.2}, inflow {:.0} km2/patch ({:.1}% leaked at rim), max capped {:.3}%",
            cascade.levels[k].res_km,
            set.len(),
            lp / n,
            rr / n,
            inf / n,
            100.0 * leak / inf.max(1e-9),
            100.0 * cap
        );
    }
}

/// Single-threaded cost of one patch per level of a 250 m cascade around `p`.
fn patch_bench(world: &World, p: Vec3) {
    let cascade = Cascade::new(0.25);
    let mut cache = CascadeCache::default();
    let t = Instant::now();
    let coarse = detail::Coarse::new(world, &cascade.levels[0].relief);
    eprintln!("  coarse fields: {:.2?}", t.elapsed());
    for (k, prm) in cascade.levels.iter().enumerate() {
        detail::ensure_cascade(world, &cascade, k, &[p], &mut cache);
        let grid = detail::CubeGrid::new(world.radius_km(), prm.res_km);
        let id = detail::patch_weights(&grid, prm, p)
            .into_iter()
            .max_by(|a, b| a.1.total_cmp(&b.1))
            .unwrap()
            .0;
        let parent = (k > 0).then(|| (&cascade.levels[k - 1], &cache.sets[k - 1]));
        let t = Instant::now();
        let patch = detail::solve_patch(world, &coarse, &grid, prm, parent, id);
        let dt = t.elapsed();
        let cells = patch.nx * patch.ny;
        eprintln!(
            "  L{k} {:.2} km: {}x{} cells, {:.2?} single-threaded ({:.2} us/cell), scratch ≈ {:.1} MB, patch result {:.1} MB",
            prm.res_km,
            patch.nx,
            patch.ny,
            dt,
            dt.as_secs_f64() * 1e6 / cells as f64,
            detail::solver::scratch_bytes(cells) as f64 / 1e6,
            (cells * 9) as f64 / 1e6
        );
    }
}

fn build(cfg: &WorldConfig) -> World {
    let ctx = Ctx::silent();
    let mut h = History::new(cfg);
    h.run(0, cfg.timeline.duration_myr, &ctx).unwrap();
    let mut w = h.finish_terrain(0, cfg.timeline.duration_myr, cfg);
    worldcore::pipeline::finish(&mut w, &ctx).unwrap();
    w
}

/// Highest land cells (by neighbourhood-mean elevation), at least `sep_km` apart.
fn mountain_sites(
    world: &World,
    count: usize,
    sep_km: f64,
    keep: impl Fn(usize) -> bool,
) -> Vec<(f64, f64, f32)> {
    let mesh = &world.mesh;
    let score: Vec<f32> = (0..mesh.len())
        .map(|c| {
            let nb = mesh.neighbors(c);
            let s: f32 = nb.iter().map(|&j| world.elevation[j as usize]).sum();
            0.5 * world.elevation[c] + 0.5 * s / nb.len() as f32
        })
        .collect();
    let mut idx: Vec<usize> = (0..mesh.len()).collect();
    idx.sort_by(|&a, &b| score[b].total_cmp(&score[a]).then(a.cmp(&b)));
    let mut out: Vec<(Vec3, f32)> = Vec::new();
    for c in idx.into_iter().filter(|&c| keep(c)) {
        let p = mesh.points[c];
        if out
            .iter()
            .all(|&(q, _)| math::angle(p, q) * world.radius_km() > sep_km)
        {
            out.push((p, world.elevation[c]));
            if out.len() == count {
                break;
            }
        }
    }
    out.into_iter()
        .map(|(p, e)| {
            let (la, lo) = math::to_lat_lon(p);
            (la, lo, e)
        })
        .collect()
}

fn shade(elev: &[f32], w: usize, h: usize, res_km: f64, rivers: Option<&[f32]>) -> Vec<[u8; 3]> {
    let run = 2.0 * res_km * 1000.0;
    let mut out = vec![[0u8; 3]; w * h];
    for y in 0..h {
        for x in 0..w {
            let i = y * w + x;
            let e = elev[i];
            let ex = elev[y * w + (x + 1).min(w - 1)] - elev[y * w + x.saturating_sub(1)];
            let ey = elev[(y + 1).min(h - 1) * w + x] - elev[y.saturating_sub(1) * w + x];
            // Image y grows southwards; light from the north-west at 45°.
            let (dzdx, dzdy) = (f64::from(ex) / run, -f64::from(ey) / run);
            let nl = math::sqrt(dzdx * dzdx + dzdy * dzdy + 1.0);
            let l = [-0.5, 0.5, math::sqrt(0.5)];
            let s = ((-dzdx * l[0] - dzdy * l[1] + l[2]) / nl).clamp(0.0, 1.0);
            let mut col = palette::elevation(e);
            if let Some(a) = rivers
                && e >= 0.0
                && a[i] > 300.0
            {
                let t = (math::log10(f64::from(a[i]) / 300.0) / 2.0).clamp(0.0, 1.0);
                col = [
                    (f64::from(col[0]) * (1.0 - t) + 30.0 * t) as u8,
                    (f64::from(col[1]) * (1.0 - t) + 80.0 * t) as u8,
                    (f64::from(col[2]) * (1.0 - t) + 210.0 * t) as u8,
                ];
            }
            let k = if e >= 0.0 {
                0.25 + 1.0 * s
            } else {
                0.8 + 0.2 * s
            };
            out[i] = col.map(|v| (f64::from(v) * k).clamp(0.0, 255.0) as u8);
        }
    }
    out
}

fn render(world: &World, bbox: GeoBox, g: &detail::HeightGrid, res_km: f64, path: &Path) {
    let (w, h) = (g.width, g.height);
    let rows: Vec<(Vec<f32>, Vec<f32>)> = (0..h)
        .into_par_iter()
        .map(|y| {
            let mut s = Sampler::new(world);
            let mut hint = None;
            let mut coarse = Vec::with_capacity(w);
            let mut cur = Vec::with_capacity(w);
            for x in 0..w {
                let p = bbox.pixel(w, h, x, y);
                let (v, c) = world.mesh.sample(&world.elevation, p, hint);
                hint = Some(c);
                coarse.push(v);
                cur.push(s.elevation(p));
            }
            (coarse, cur)
        })
        .collect();
    let coarse: Vec<f32> = rows.iter().flat_map(|r| r.0.iter().copied()).collect();
    let cur: Vec<f32> = rows.iter().flat_map(|r| r.1.iter().copied()).collect();
    // Land mean / p99 / max, and the mean range (max − min) in 10 km windows: local relief.
    let k = ((5.0 / res_km).round() as usize).max(1);
    let stride = (k / 3).max(1);
    let stat = |v: &[f32]| {
        let mut land: Vec<f32> = v.iter().copied().filter(|&e| e > 0.0).collect();
        land.sort_by(f32::total_cmp);
        let mean = land.iter().map(|&e| f64::from(e)).sum::<f64>() / land.len().max(1) as f64;
        let p99 = land.get(land.len() * 99 / 100).copied().unwrap_or(0.0);
        let max = land.last().copied().unwrap_or(0.0);
        let (mut rs, mut rn) = (0.0, 0usize);
        for y in (k..h.saturating_sub(k)).step_by(stride) {
            for x in (k..w.saturating_sub(k)).step_by(stride) {
                if v[y * w + x] <= 0.0 {
                    continue;
                }
                let (mut lo, mut hi) = (f32::MAX, f32::MIN);
                for yy in y - k..=y + k {
                    for xx in x - k..=x + k {
                        lo = lo.min(v[yy * w + xx]);
                        hi = hi.max(v[yy * w + xx]);
                    }
                }
                rs += f64::from(hi - lo);
                rn += 1;
            }
        }
        (mean, p99, max, rs / rn.max(1) as f64)
    };
    for (name, v) in [
        ("coarse ", &coarse),
        ("current", &cur),
        ("eroded ", &g.data),
    ] {
        let (m, p, x, r) = stat(v);
        eprintln!("    {name} land mean {m:.0}  p99 {p:.0}  max {x:.0}  10km-relief {r:.0} m");
        let im = (0..v.len())
            .max_by(|&a, &b| v[a].total_cmp(&v[b]))
            .unwrap_or(0);
        if std::env::var("SPUR_WHERE").is_ok() {
            eprintln!("      max at px ({}, {})", im % w, im / w);
            let (mx, my) = (im % w, im / w);
            for yy in my.saturating_sub(3)..(my + 4).min(h) {
                let row: Vec<String> = (mx.saturating_sub(3)..(mx + 4).min(w))
                    .map(|xx| format!("{:6.0}", v[yy * w + xx]))
                    .collect();
                eprintln!("        {}", row.join(" "));
            }
        }
    }
    let panels = [
        shade(&coarse, w, h, res_km, None),
        shade(&cur, w, h, res_km, None),
        shade(&g.data, w, h, res_km, None),
        shade(&g.data, w, h, res_km, Some(&g.area_km2)),
    ];
    // Patch seams: where the dominant patch changes (drawn on the drainage panel).
    let grid = detail::CubeGrid::new(world.radius_km(), res_km);
    let prm = DetailParams::new(res_km);
    let dom: Vec<detail::PatchId> = (0..w * h)
        .into_par_iter()
        .map(|i| {
            let ws = detail::patch_weights(&grid, &prm, bbox.pixel(w, h, i % w, i / w));
            ws.iter().max_by(|a, b| a.1.total_cmp(&b.1)).unwrap().0
        })
        .collect();
    let mut panels = panels;
    for y in 0..h {
        for x in 0..w {
            let i = y * w + x;
            if (x + 1 < w && dom[i] != dom[i + 1]) || (y + 1 < h && dom[i] != dom[i + w]) {
                panels[3][i] = [220, 30, 30];
            }
        }
    }
    let gap = 6;
    let tw = w * 4 + gap * 3;
    let mut rgba = vec![255u8; tw * h * 4];
    for (k, p) in panels.iter().enumerate() {
        for y in 0..h {
            for x in 0..w {
                let o = (y * tw + k * (w + gap) + x) * 4;
                rgba[o..o + 3].copy_from_slice(&p[y * w + x]);
            }
        }
    }
    let file = std::fs::File::create(path).unwrap();
    let mut enc = png::Encoder::new(std::io::BufWriter::new(file), tw as u32, h as u32);
    enc.set_color(png::ColorType::Rgba);
    enc.set_depth(png::BitDepth::Eight);
    enc.write_header().unwrap().write_image_data(&rgba).unwrap();
}
