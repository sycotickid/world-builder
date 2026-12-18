//! Visual QA for the detail-erosion prototype (`worldcore::detail`): finds the highest
//! mountain regions of finished worlds and writes hillshaded panels of
//! [coarse barycentric | current render sampler | eroded | eroded + drainage].
//!
//! `cargo run -p terraforge-worldcore --release --example spur_preview -- <out_dir> [seed,seed,…] [res_km] [size_km] [bench]`

use std::path::{Path, PathBuf};
use std::time::Instant;

use rayon::prelude::*;
use worldcore::config::{Quality, WorldConfig};
use worldcore::detail::{self, Cascade, DetailParams, GeoBox};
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
    let bench = args.next().as_deref() == Some("bench");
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
        let sites = mountain_sites(&world, nsites, 2500.0);
        for (k, &(lat, lon, e)) in sites.iter().enumerate() {
            eprintln!("[{seed}] site {k}: {lat:.2},{lon:.2} (cell elev {e:.0} m)");
            let bbox = GeoBox::around(lat, lon, size, world.radius_km());
            let prm = Cascade::new(res);
            let t = Instant::now();
            let g = detail::erode_region(&world, bbox, &prm);
            let dt = t.elapsed();
            eprintln!(
                "  {}x{} px at {res} km: {:.2?} ({} patches)",
                g.width, g.height, dt, g.patches
            );
            let name = format!("{seed}_{k}_{}km.png", res);
            render(&world, bbox, &g, res, &out.join(name));
            // Zoom: 160 km at a quarter of the resolution.
            let zres = res * 0.25;
            let zb = GeoBox::around(lat, lon, 160.0, world.radius_km());
            let zp = Cascade::new(zres);
            let t = Instant::now();
            let z = detail::erode_region(&world, zb, &zp);
            eprintln!(
                "  zoom {}x{} px at {zres} km: {:.2?} ({} patches)",
                z.width,
                z.height,
                t.elapsed(),
                z.patches
            );
            render(
                &world,
                zb,
                &z,
                zres,
                &out.join(format!("{seed}_{k}_zoom.png")),
            );
        }
        if bench && let Some(&(lat, lon, _)) = sites.first() {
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

fn build(cfg: &WorldConfig) -> World {
    let ctx = Ctx::silent();
    let mut h = History::new(cfg);
    h.run(0, cfg.timeline.duration_myr, &ctx).unwrap();
    let mut w = h.finish_terrain(0, cfg.timeline.duration_myr, cfg);
    worldcore::pipeline::finish(&mut w, &ctx).unwrap();
    w
}

/// Highest land cells (by neighbourhood-mean elevation), at least `sep_km` apart.
fn mountain_sites(world: &World, count: usize, sep_km: f64) -> Vec<(f64, f64, f32)> {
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
    for c in idx {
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
    let stat = |v: &[f32]| {
        let land: Vec<f32> = v.iter().copied().filter(|&e| e > 0.0).collect();
        let mean = land.iter().map(|&e| f64::from(e)).sum::<f64>() / land.len().max(1) as f64;
        let max = land.iter().copied().fold(0.0f32, f32::max);
        (mean, max)
    };
    let (cm, cx) = stat(&coarse);
    let (rm, rx) = stat(&cur);
    let (em, ex) = stat(&g.data);
    eprintln!(
        "    land mean/max  coarse {cm:.0}/{cx:.0}  current {rm:.0}/{rx:.0}  eroded {em:.0}/{ex:.0}"
    );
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
