//! Cost of high-detail regions (`docs/design/region-detail.md`): single-patch solve time and
//! memory per cascade level (plus a 31.25 m level for comparison), and whole-region solves
//! of square regions around the world's highest range at the 62.5 m region level.
//!
//! `cargo run -p terraforge-worldcore --release --example region_bench -- <out_dir> [seed] [sizes_km] [threads]`
//!
//! Writes `<seed>_<size>km_250m.png` and `<seed>_<size>km_62m.png` (hillshade of the region at
//! the 250 m level and at the region level, same 62.5 m pixel grid) for the first size.

use std::path::{Path, PathBuf};
use std::time::Instant;

use rayon::prelude::*;
use worldcore::config::{Quality, WorldConfig};
use worldcore::detail::{self, CascadeCache, DetailParams, GeoBox, PatchSet};
use worldcore::detail_view;
use worldcore::history::History;
use worldcore::math::{self, Vec3};
use worldcore::palette;
use worldcore::progress::Ctx;
use worldcore::world::World;

fn main() {
    let mut args = std::env::args().skip(1);
    let out = PathBuf::from(args.next().unwrap_or_else(|| "region-bench".into()));
    let seed = args.next().unwrap_or_else(|| "terraforge".into());
    let sizes: Vec<f64> = args
        .next()
        .unwrap_or_else(|| "25,50,100".into())
        .split(',')
        .filter_map(|s| s.parse().ok())
        .collect();
    let threads: usize = args.next().and_then(|s| s.parse().ok()).unwrap_or(2);
    std::fs::create_dir_all(&out).unwrap();
    let cfg = WorldConfig {
        seed: seed.clone(),
        quality: Quality::Standard,
        ..Default::default()
    };
    let t = Instant::now();
    let world = build(&cfg);
    eprintln!("[{seed}] world: {:.2?}", t.elapsed());
    let (lat, lon) = highest_site(&world);
    eprintln!("[{seed}] site {lat:.2},{lon:.2}");
    let single = rayon::ThreadPoolBuilder::new()
        .num_threads(1)
        .build()
        .unwrap();
    single.install(|| patch_costs(&world, math::from_lat_lon(lat, lon)));
    let pool = rayon::ThreadPoolBuilder::new()
        .num_threads(threads)
        .build()
        .unwrap();
    let cascade = tuned(detail_view::cascade());
    let level = detail_view::REGION_LEVEL;
    for (k, &size) in sizes.iter().enumerate() {
        let bbox = GeoBox::around(lat, lon, size, world.radius_km());
        let pts = bbox.cover_points(2.0, world.radius_km());
        let plan = detail::plan_cascade(&world, &cascade, level, &pts, &CascadeCache::default());
        let counts: Vec<usize> = plan.iter().map(Vec::len).collect();
        let mut cache = CascadeCache::for_world(&world, &cascade);
        let t = Instant::now();
        pool.install(|| detail::ensure_cascade(&world, &cascade, level, &pts, &mut cache));
        let dt = t.elapsed();
        let held: usize = cache
            .sets
            .iter()
            .flat_map(|s| s.values())
            .map(detail::Patch::bytes)
            .sum();
        let region: usize = cache.sets[level].values().map(detail::Patch::bytes).sum();
        let scratch = detail::solver::scratch_bytes(512 * 512) * threads;
        eprintln!(
            "[{seed}] region {size} km at {:.1} m: patches per level {counts:?} (total {}), {:.1?} on {threads} threads, held {:.0} MB (region level {:.0} MB), peak scratch {:.0} MB",
            cascade.levels[level].res_km * 1000.0,
            counts.iter().sum::<usize>(),
            dt,
            held as f64 / 1e6,
            region as f64 / 1e6,
            scratch as f64 / 1e6
        );
        if k == 0 {
            let res = cascade.levels[level].res_km;
            let (w, h) = bbox.raster(res, world.radius_km());
            for (lvl, name) in [(2usize, "250m"), (level, "62m")] {
                let prm = &cascade.levels[lvl];
                let set = &cache.sets[lvl];
                let elev = sample_grid(&world, prm, set, bbox, w, h);
                write_png(
                    &shade(&elev, w, h, res),
                    w,
                    h,
                    &out.join(format!("{seed}_{size}km_{name}.png")),
                );
                let (mut lo, mut hi, mut rough) = (f32::MAX, f32::MIN, 0.0f64);
                for y in 1..h {
                    for x in 1..w {
                        let e = elev[y * w + x];
                        lo = lo.min(e);
                        hi = hi.max(e);
                        rough += f64::from((e - elev[y * w + x - 1]).abs())
                            + f64::from((e - elev[(y - 1) * w + x]).abs());
                    }
                }
                eprintln!(
                    "  L{lvl} on the {w}x{h} grid: min {lo:.0} m, max {hi:.0} m, mean |∇h|·62.5 m {:.1} m",
                    rough / (2 * (w - 1) * (h - 1)) as f64
                );
            }
        }
    }
}

/// Single-threaded solve time, scratch and result size of one patch per level at `p`.
fn patch_costs(world: &World, p: Vec3) {
    if std::env::var("SKIP_PATCH").is_ok() {
        return;
    }
    let mut cascade = tuned(detail_view::cascade());
    let mut fine = DetailParams::new(0.03125);
    fine.constraint_km = Some(3.0 * 0.0625);
    cascade.levels.push(fine);
    let mut cache = CascadeCache::for_world(world, &cascade);
    let coarse = detail::Coarse::new(world, &cascade.levels[0].relief);
    for (k, prm) in cascade.levels.iter().enumerate() {
        detail::ensure_cascade(world, &cascade, k, &[p], &mut cache);
        let grid = detail::CubeGrid::new(world.radius_km(), prm.res_km);
        let id = best_patch(world, prm, p);
        let parent = (k > 0).then(|| (&cascade.levels[k - 1], &cache.sets[k - 1]));
        let t = Instant::now();
        let patch = detail::solve_patch(world, &coarse, &grid, prm, parent, id);
        let dt = t.elapsed();
        let cells = patch.nx * patch.ny;
        eprintln!(
            "  L{k} {:.4} km: {}x{} cells, core {:.1} km, {:.2?} single-threaded, scratch {:.1} MB, result {:.1} MB",
            prm.res_km,
            patch.nx,
            patch.ny,
            f64::from(prm.patch) * prm.res_km,
            dt,
            detail::solver::scratch_bytes(cells) as f64 / 1e6,
            patch.bytes() as f64 / 1e6
        );
    }
}

/// Overrides of the region level's solver for experiments (`REGION_SMOOTH`, `REGION_ITERS`).
fn tuned(mut cascade: detail::Cascade) -> detail::Cascade {
    let l = &mut cascade.levels[detail_view::REGION_LEVEL];
    if let Some(v) = std::env::var("REGION_SMOOTH")
        .ok()
        .and_then(|s| s.parse().ok())
    {
        l.solver.smooth = v;
    }
    if let Some(v) = std::env::var("REGION_ITERS")
        .ok()
        .and_then(|s| s.parse().ok())
    {
        l.solver.iterations = v;
    }
    eprintln!(
        "region level: smooth {}, iterations {}",
        l.solver.smooth, l.solver.iterations
    );
    cascade
}

fn best_patch(world: &World, prm: &DetailParams, p: Vec3) -> detail::PatchId {
    let grid = detail::CubeGrid::new(world.radius_km(), prm.res_km);
    detail::patch_weights(&grid, prm, p)
        .into_iter()
        .max_by(|a, b| a.1.total_cmp(&b.1))
        .unwrap()
        .0
}

fn sample_grid(
    world: &World,
    prm: &DetailParams,
    set: &PatchSet,
    bbox: GeoBox,
    w: usize,
    h: usize,
) -> Vec<f32> {
    (0..w * h)
        .into_par_iter()
        .map(|i| {
            let p = bbox.pixel(w, h, i % w, i / w);
            detail::try_sample(world, prm, set, p).unwrap_or(0.0)
        })
        .collect()
}

fn shade(elev: &[f32], w: usize, h: usize, res_km: f64) -> Vec<[u8; 3]> {
    let run = 2.0 * res_km * 1000.0;
    let mut out = vec![[0u8; 3]; w * h];
    for y in 0..h {
        for x in 0..w {
            let i = y * w + x;
            let e = elev[i];
            let ex = elev[y * w + (x + 1).min(w - 1)] - elev[y * w + x.saturating_sub(1)];
            let ey = elev[(y + 1).min(h - 1) * w + x] - elev[y.saturating_sub(1) * w + x];
            let (dzdx, dzdy) = (f64::from(ex) / run, -f64::from(ey) / run);
            let nl = math::sqrt(dzdx * dzdx + dzdy * dzdy + 1.0);
            let l = [-0.5, 0.5, math::sqrt(0.5)];
            let s = ((-dzdx * l[0] - dzdy * l[1] + l[2]) / nl).clamp(0.0, 1.0);
            let col = palette::elevation(e);
            let k = if e >= 0.0 { 0.25 + s } else { 0.8 + 0.2 * s };
            out[i] = col.map(|v| (f64::from(v) * k).clamp(0.0, 255.0) as u8);
        }
    }
    out
}

fn write_png(rgb: &[[u8; 3]], w: usize, h: usize, path: &Path) {
    let file = std::fs::File::create(path).unwrap();
    let mut enc = png::Encoder::new(std::io::BufWriter::new(file), w as u32, h as u32);
    enc.set_color(png::ColorType::Rgb);
    enc.set_depth(png::BitDepth::Eight);
    let data: Vec<u8> = rgb.iter().flatten().copied().collect();
    enc.write_header().unwrap().write_image_data(&data).unwrap();
}

fn build(cfg: &WorldConfig) -> World {
    let ctx = Ctx::silent();
    let mut h = History::new(cfg);
    h.run(0, cfg.timeline.duration_myr, &ctx).unwrap();
    let mut w = h.finish_terrain(0, cfg.timeline.duration_myr, cfg);
    worldcore::pipeline::finish(&mut w, &ctx).unwrap();
    w
}

/// Highest land cell by neighbourhood-mean elevation.
fn highest_site(world: &World) -> (f64, f64) {
    let mesh = &world.mesh;
    let best = (0..mesh.len())
        .max_by(|&a, &b| {
            let score = |c: usize| {
                let nb = mesh.neighbors(c);
                let s: f32 = nb.iter().map(|&j| world.elevation[j as usize]).sum();
                0.5 * world.elevation[c] + 0.5 * s / nb.len() as f32
            };
            score(a).total_cmp(&score(b)).then(b.cmp(&a))
        })
        .unwrap();
    math::to_lat_lon(mesh.points[best])
}
