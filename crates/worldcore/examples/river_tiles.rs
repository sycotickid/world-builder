//! Visual QA for detail river tiles (`worldcore::detail_rivers`): renders a mosaic of
//! detail-eroded XYZ tiles around a world's highest range with the coarse river network
//! (left) and the river tiles (right: detail lines blue, coarse remainder orange).
//!
//! `cargo run -p terraforge-worldcore --release --example river_tiles -- <out_dir> [seed] [z] [tiles] [site]`
//!
//! With `RIVER_BENCH=1` it also times single-threaded patch solves per level and writes
//! the raw patch buffers (`patch_<level>_<k>.bin`) for compression estimates.

use std::path::PathBuf;
use std::time::Instant;

use worldcore::config::{Quality, WorldConfig};
use worldcore::detail::{CascadeCache, CubeGrid, ensure_cascade, patches_at, solve_patch};
use worldcore::detail_rivers::{CoarseRivers, RiverFeature, tile_rivers};
use worldcore::detail_view::{self, PatchSource};
use worldcore::history::History;
use worldcore::math::{self, Vec3};
use worldcore::palette;
use worldcore::progress::Ctx;
use worldcore::render::{self, Layer};
use worldcore::tile;
use worldcore::world::World;

fn main() {
    let mut args = std::env::args().skip(1);
    let out = PathBuf::from(args.next().unwrap_or_else(|| "rivers".into()));
    let seed = args.next().unwrap_or_else(|| "terraforge".into());
    let z: u8 = args.next().and_then(|s| s.parse().ok()).unwrap_or(8);
    let nt: u32 = args.next().and_then(|s| s.parse().ok()).unwrap_or(3);
    let site: usize = args.next().and_then(|s| s.parse().ok()).unwrap_or(0);
    std::fs::create_dir_all(&out).unwrap();
    let cfg = WorldConfig {
        seed: seed.clone(),
        quality: Quality::Standard,
        ..Default::default()
    };
    let t = Instant::now();
    let world = build(&cfg);
    eprintln!("[{seed}] world: {:.2?}", t.elapsed());
    let (lat, lon) = mountain_site(&world, site);
    eprintln!("site {lat:.2},{lon:.2}");
    let cascade = detail_view::cascade();
    let level =
        detail_view::level_for_pixel_km(detail_view::tile_pixel_km(world.radius_km(), z), 1)
            .expect("zoom too coarse for detail");
    let prm = &cascade.levels[level];
    let amin = worldcore::detail_rivers::min_area_km2(z, prm.res_km);
    let n = f64::from(1u32 << z);
    let tx = (((lon + 180.0) / 360.0) * n) as u32;
    let lr = lat.to_radians();
    let ty = ((1.0 - math::ln(math::tan(lr) + 1.0 / math::cos(lr)) / math::PI) * 0.5 * n) as u32;
    let (x0, y0) = (tx - nt / 2, ty - nt / 2);
    let tiles: Vec<(u32, u32)> = (0..nt)
        .flat_map(|j| (0..nt).map(move |i| (x0 + i, y0 + j)))
        .collect();
    let mut cache = CascadeCache::default();
    let t = Instant::now();
    // Solve every patch the tiles need (as the host would, over several passes).
    let pts: Vec<Vec3> = tiles
        .iter()
        .flat_map(|&(x, y)| tile_points(z, x, y, 24))
        .collect();
    ensure_cascade(&world, &cascade, level, &pts, &mut cache);
    let coarse = CoarseRivers::with_trunks(
        &world,
        cache.coarse.as_ref().expect("coarse").trunks.clone(),
    );
    let mut feats: Vec<RiverFeature> = Vec::new();
    for &(x, y) in &tiles {
        loop {
            let (f, miss) = tile_rivers(
                &world,
                Some((prm, &cache.sets[level], amin)),
                &coarse,
                z,
                x,
                y,
            );
            if miss.is_empty() {
                feats.extend(f);
                break;
            }
            let mp: Vec<Vec3> = miss.values().copied().collect();
            ensure_cascade(&world, &cascade, level, &mp, &mut cache);
        }
    }
    eprintln!(
        "z{z} level {level}: {} tiles, {} patches, {:.2?}, {} features ({} detail)",
        tiles.len(),
        cache.patches(),
        t.elapsed(),
        feats.len(),
        feats.iter().filter(|f| f.detail).count()
    );
    // Timing of the river extraction alone (patches cached).
    let t = Instant::now();
    for &(x, y) in &tiles {
        let _ = tile_rivers(
            &world,
            Some((prm, &cache.sets[level], amin)),
            &coarse,
            z,
            x,
            y,
        );
    }
    eprintln!(
        "river tiles alone: {:.2?} per tile",
        t.elapsed() / tiles.len() as u32
    );
    // Raster mosaic.
    let s = 256usize;
    let w = s * nt as usize;
    let mut elev = vec![0f32; w * w];
    let src = PatchSource::new(prm, Some(&cache.sets[level]));
    for &(x, y) in &tiles {
        let rgba = render::render_tile_with(&world, Layer::DemBathy, z, x, y, s as u32, Some(&src));
        let (ox, oy) = ((x - x0) as usize * s, (y - y0) as usize * s);
        for py in 0..s {
            for px in 0..s {
                let o = (py * s + px) * 4;
                let v = f32::from(rgba[o]) * 256.0
                    + f32::from(rgba[o + 1])
                    + f32::from(rgba[o + 2]) / 256.0
                    - 32768.0;
                elev[(oy + py) * w + ox + px] = v;
            }
        }
    }
    let base = shade(&elev, w, detail_view::tile_pixel_km(world.radius_km(), z));
    let to_px = |ll: [f64; 2]| -> (f64, f64) {
        let fx = (ll[0] + 180.0) / 360.0 * n - f64::from(x0);
        let la = ll[1].to_radians();
        let fy = (1.0 - math::ln(math::tan(la) + 1.0 / math::cos(la)) / math::PI) * 0.5 * n
            - f64::from(y0);
        (fx * s as f64, fy * s as f64)
    };
    let mut left = base.clone();
    for l in
        worldcore::hydro::river_polylines(&world, world.config.hydrology.river_threshold_m3s as f32)
    {
        let ll: Vec<[f64; 2]> = l.points.iter().map(|p| [p[1], p[0]]).collect();
        draw(&mut left, w, &ll, &to_px, [40, 90, 230], l.order);
    }
    let mut right = base;
    for f in &feats {
        let col = if f.detail {
            [40, 90, 230]
        } else {
            [240, 140, 20]
        };
        draw(&mut right, w, &f.lonlat, &to_px, col, f.order);
    }
    let gap = 8;
    let tw = 2 * w + gap;
    let mut rgba = vec![255u8; tw * w * 4];
    for y in 0..w {
        for x in 0..w {
            let o = (y * tw + x) * 4;
            rgba[o..o + 3].copy_from_slice(&left[y * w + x]);
            let o = (y * tw + w + gap + x) * 4;
            rgba[o..o + 3].copy_from_slice(&right[y * w + x]);
        }
    }
    let path = out.join(format!("{seed}_s{site}_z{z}.png"));
    let file = std::fs::File::create(&path).unwrap();
    let mut enc = png::Encoder::new(std::io::BufWriter::new(file), tw as u32, w as u32);
    enc.set_color(png::ColorType::Rgba);
    enc.set_depth(png::BitDepth::Eight);
    enc.write_header().unwrap().write_image_data(&rgba).unwrap();
    eprintln!("wrote {}", path.display());

    if std::env::var("RIVER_BENCH").is_ok() {
        bench(&world, &out, lat, lon);
    }
}

/// Single-threaded solve time and raw size of a few patches per level.
fn bench(world: &World, out: &std::path::Path, lat: f64, lon: f64) {
    let cascade = detail_view::cascade();
    let p = math::from_lat_lon(lat, lon);
    let mut cache = CascadeCache::for_world(world, &cascade);
    ensure_cascade(world, &cascade, 0, &[p], &mut cache);
    for level in 0..=1usize {
        let prm = &cascade.levels[level];
        let grid = CubeGrid::new(world.radius_km(), prm.res_km);
        let ids = patches_at(world, prm, &[p]);
        if level > 0 {
            ensure_cascade(world, &cascade, level, &[p], &mut cache);
        }
        for (k, &id) in ids.iter().take(2).enumerate() {
            let parent = (level > 0).then(|| (&cascade.levels[level - 1], &cache.sets[level - 1]));
            let t = Instant::now();
            let coarse = cache.coarse.as_ref().expect("built");
            let patch = solve_patch(world, coarse, &grid, prm, parent, id);
            let dt = t.elapsed();
            let mut raw = Vec::with_capacity(patch.bytes());
            let areas = (0..patch.height.len()).map(|cell| patch.areas.water(cell));
            for v in patch.height.iter().copied().chain(areas) {
                raw.extend_from_slice(&v.to_le_bytes());
            }
            std::fs::write(out.join(format!("patch_{level}_{k}.bin")), &raw).unwrap();
            eprintln!(
                "bench level {level} patch {k}: {}x{} cells, {:.2?} single-threaded, {} bytes raw",
                patch.nx,
                patch.ny,
                dt,
                raw.len()
            );
        }
    }
}

fn tile_points(z: u8, x: u32, y: u32, k: u32) -> Vec<Vec3> {
    let mut v = Vec::new();
    for j in 0..k {
        let lat = tile::tile_y_to_lat(f64::from(y) + f64::from(j) / f64::from(k - 1), z);
        for i in 0..k {
            let lon = tile::tile_x_to_lon(f64::from(x) + f64::from(i) / f64::from(k - 1), z);
            v.push(math::from_lat_lon(lat, lon));
        }
    }
    v
}

fn draw(
    img: &mut [[u8; 3]],
    w: usize,
    ll: &[[f64; 2]],
    to_px: &dyn Fn([f64; 2]) -> (f64, f64),
    col: [u8; 3],
    order: u8,
) {
    let r = (0.4 + 0.35 * f64::from(order)).min(2.5);
    for seg in ll.windows(2) {
        let (a, b) = (to_px(seg[0]), to_px(seg[1]));
        let (ddx, ddy) = (b.0 - a.0, b.1 - a.1);
        let len = math::sqrt(ddx * ddx + ddy * ddy);
        let n = (len * 2.0).ceil().max(1.0) as usize;
        for s in 0..=n {
            let t = s as f64 / n as f64;
            let (x, y) = (a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t);
            let ri = r.ceil() as i64;
            for dy in -ri..=ri {
                for dx in -ri..=ri {
                    if (dx * dx + dy * dy) as f64 > r * r + 0.25 {
                        continue;
                    }
                    let (px, py) = (x as i64 + dx, y as i64 + dy);
                    if px >= 0 && py >= 0 && (px as usize) < w && (py as usize) < w {
                        img[py as usize * w + px as usize] = col;
                    }
                }
            }
        }
    }
}

fn shade(elev: &[f32], w: usize, px_km: f64) -> Vec<[u8; 3]> {
    let run = 2.0 * px_km * 1000.0;
    let mut out = vec![[0u8; 3]; w * w];
    for y in 0..w {
        for x in 0..w {
            let i = y * w + x;
            let e = elev[i];
            let ex = elev[y * w + (x + 1).min(w - 1)] - elev[y * w + x.saturating_sub(1)];
            let ey = elev[(y + 1).min(w - 1) * w + x] - elev[y.saturating_sub(1) * w + x];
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

fn build(cfg: &WorldConfig) -> World {
    let ctx = Ctx::silent();
    let mut h = History::new(cfg);
    h.run(0, cfg.timeline.duration_myr, &ctx).unwrap();
    let mut w = h.finish_terrain(0, cfg.timeline.duration_myr, cfg);
    worldcore::pipeline::finish(&mut w, &ctx).unwrap();
    w
}

/// The `k`-th highest land region (cells ≥ 2500 km apart).
fn mountain_site(world: &World, k: usize) -> (f64, f64) {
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
    let mut out: Vec<Vec3> = Vec::new();
    for c in idx {
        let p = mesh.points[c];
        if out
            .iter()
            .all(|&q| math::angle(p, q) * world.radius_km() > 2500.0)
        {
            out.push(p);
            if out.len() > k {
                break;
            }
        }
    }
    math::to_lat_lon(out[k.min(out.len() - 1)])
}
