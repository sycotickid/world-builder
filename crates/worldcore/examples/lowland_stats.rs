//! Low-relief land at 62.5 m: the plain sampler's surface against the lowland layer's, with
//! the design note's pass bounds (`docs/design/lowland-detail.md`).
//!
//! `cargo run -p terraforge-worldcore --release --example lowland_stats -- <out_dir> [seeds] [quality] [box_km] [kinds]`
//!
//! Seeds and kinds are comma-separated; quality is `draft` or `standard`; kinds are among
//! `plain,hills,coast,valley,desert`. Per seed it prints the share of land each kind of detail
//! reaches, then for one site of each kind the statistics of both surfaces and the bounds,
//! and writes hillshaded PNGs `<seed>_<kind>.png` (left: plain sampler, right: lowland layer).

use std::path::PathBuf;
use std::time::Instant;

use worldcore::config::{Quality, WorldConfig};
use worldcore::detail::lowland::{LowlandModel, lowland_patch};
use worldcore::detail::stats::{LowlandBox, SiteKind, lowland_box, pick_site, terrain_stats};
use worldcore::detail::{Coarse, GeoBox};
use worldcore::detail_rivers::CoarseRivers;
use worldcore::detail_view;
use worldcore::history::History;
use worldcore::math;
use worldcore::progress::Ctx;
use worldcore::render;
use worldcore::world::World;

fn main() {
    let mut args = std::env::args().skip(1);
    let out = PathBuf::from(args.next().unwrap_or_else(|| "lowland_stats".into()));
    let seeds = args.next().unwrap_or_else(|| "terraforge,alpha".into());
    let quality = match args.next().as_deref() {
        Some("standard") => Quality::Standard,
        _ => Quality::Draft,
    };
    let box_km: f64 = args.next().and_then(|s| s.parse().ok()).unwrap_or(24.0);
    let only = args
        .next()
        .unwrap_or_else(|| "plain,hills,coast,valley,desert".into());
    std::fs::create_dir_all(&out).unwrap();
    let cascade = detail_view::cascade();
    for seed in seeds.split(',') {
        let cfg = WorldConfig {
            seed: seed.into(),
            quality,
            ..Default::default()
        };
        let t = Instant::now();
        let world = build(&cfg);
        println!("[{seed}] world in {:.1?}", t.elapsed());
        land_shares(&world);
        let coarse = Coarse::new(&world, &cascade.levels[0].relief);
        let rivers = CoarseRivers::with_trunks(&world, coarse.trunks.clone());
        for kind in SiteKind::ALL {
            if !only.split(',').any(|o| o == kind.name()) {
                continue;
            }
            let Some(c) = pick_site(&world, kind) else {
                println!("[{seed}] no {} site", kind.name());
                continue;
            };
            let (lat, lon) = math::to_lat_lon(world.mesh.points[c]);
            let bbox = GeoBox::around(lat, lon, box_km, world.radius_km());
            let t = Instant::now();
            let b = lowland_box(&world, &rivers, &cascade, &bbox);
            let hy = world.hydro.as_ref().expect("hydrology");
            println!(
                "[{seed}] {} cell {c} at {lat:.2},{lon:.2} elev {:.0} relief {:.0} runoff {:.0} Q {:.0} (lowland in {:.1?})",
                kind.name(),
                world.elevation[c],
                world.relief()[c],
                hy.runoff_mm[c],
                hy.discharge[c],
                t.elapsed()
            );
            report(&b, kind);
            let level = cascade.lowland_level().expect("lowland layer");
            let prm = cascade.params(level);
            let grid = worldcore::detail::CubeGrid::new(world.radius_km(), prm.res_km);
            let id = worldcore::detail::patches_at(&world, prm, &[world.mesh.points[c]])[0];
            let model = cascade.lowland.expect("lowland layer");
            let t = Instant::now();
            let _ = lowland_patch(&world, &rivers, &grid, prm, &model, id, &|| false);
            println!("  one lowland patch on one thread: {:.2?}", t.elapsed());
            if let Some(km) = std::env::var("LOWLAND_AREA_KM")
                .ok()
                .and_then(|v| v.parse::<f64>().ok())
            {
                use rayon::prelude::*;
                let area = GeoBox::around(lat, lon, km, world.radius_km());
                let (w, h) = ((km * 16.0) as usize, (km * 16.0) as usize);
                let pts: Vec<_> = (0..w * h).map(|i| area.pixel(w, h, i % w, i / w)).collect();
                let ids = worldcore::detail::patches_at(&world, prm, &pts);
                let t = Instant::now();
                let built = ids
                    .par_iter()
                    .filter_map(|&id| {
                        lowland_patch(&world, &rivers, &grid, prm, &model, id, &|| false)
                    })
                    .count();
                println!(
                    "  {km} km area: {} lowland patches ({built} built) in {:.1?} on {} threads",
                    ids.len(),
                    t.elapsed(),
                    rayon::current_num_threads()
                );
            }
            write_png(&b, &out.join(format!("{seed}_{}.png", kind.name())));
            if std::env::var_os("LOWLAND_RAW").is_some() {
                let mut raw = Vec::new();
                for i in 0..b.w * b.h {
                    raw.extend_from_slice(&b.plain[i].to_le_bytes());
                    raw.extend_from_slice(&b.lowland[i].to_le_bytes());
                    raw.push(u8::from(b.floodplain[i]) | (u8::from(b.channel[i]) << 1));
                }
                std::fs::write(out.join(format!("{seed}_{}.raw", kind.name())), raw).expect("raw");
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

/// Shares of land (by area, lakes left out) at cell centres: with detail erosion, with full
/// or ramping lowland detail, flat (none), and arid.
fn land_shares(world: &World) {
    let relief = world.relief();
    let model = LowlandModel::default();
    let hy = world.hydro.as_ref();
    let (mut land, mut gated, mut flat, mut partial, mut full, mut arid) =
        (0.0, 0.0, 0.0, 0.0, 0.0, 0.0);
    for c in 0..world.mesh.len() {
        let e = world.elevation[c];
        if e < 0.0 || hy.is_some_and(|h| h.lake[c] != 0) {
            continue;
        }
        let a = world.mesh.area[c];
        let r = f64::from(relief[c]);
        land += a;
        if render::detail_gate(e.max(0.1), e, r) > 0.0 {
            gated += a;
        } else if r <= model.flat_m.0 {
            flat += a;
        } else if r < model.flat_m.1 {
            partial += a;
        } else {
            full += a;
        }
        if hy.is_some_and(|h| h.runoff_mm[c] < 40.0) {
            arid += a;
        }
    }
    let pct = |x: f64| 100.0 * x / land;
    println!(
        "land at cell centres: eroded detail {:.1} %; lowland full {:.1} %, ramping {:.1} %, flat (none) {:.1} %; arid (runoff < 40 mm) {:.1} %",
        pct(gated),
        pct(full),
        pct(partial),
        pct(flat),
        pct(arid)
    );
    let r = world.radius_km();
    let mut coastline_km = 0.0;
    for c in 0..world.mesh.len() {
        if world.elevation[c] < 0.0 {
            continue;
        }
        for &nb in world.mesh.neighbors(c) {
            if world.elevation[nb as usize] < 0.0 {
                let spacing =
                    worldcore::math::angle(world.mesh.points[c], world.mesh.points[nb as usize])
                        * r;
                coastline_km += spacing / 3f64.sqrt();
            }
        }
    }
    println!(
        "land within 20 km of the sea (coastline length × 20 km, mesh coastline): {:.1} %",
        100.0 * coastline_km * 20.0 / (land * r * r)
    );
}

fn report(b: &LowlandBox, kind: SiteKind) {
    let land = Some(&b.land[..]);
    for (name, h) in [("plain", &b.plain), ("lowland", &b.lowland)] {
        let s = terrain_stats(h, b.w, b.h, b.pixel_m, land);
        println!(
            "  {name:8} relief 1 km {:6.1} m  9.6 km {:6.1} m  gentle {:5.1} %  slope p50 {:6.3} p90 {:6.3}  flat {:5.1} %  HI {:.2}",
            s.relief_1km,
            s.relief_10km,
            100.0 * s.gentle,
            s.slope_p50,
            s.slope_p90,
            100.0 * s.flat,
            s.hypsometric
        );
    }
    let n = b.land.iter().filter(|&&l| l).count().max(1);
    let fp = (0..b.land.len())
        .filter(|&i| b.land[i] && b.floodplain[i])
        .count();
    let (_, above, points) = b.rivers_in_valleys();
    println!(
        "  floodplain {:.1} % of land; mean lowland weight {:.2}; drawn rivers {:.1} m above the 500 m low ({points} points)",
        100.0 * fp as f64 / n as f64,
        b.mean_weight(),
        above
    );
    for bound in b.bounds(kind) {
        println!(
            "    {} {}: {}",
            if bound.pass { "pass" } else { "FAIL" },
            bound.name,
            bound.value
        );
    }
}

fn write_png(b: &LowlandBox, path: &std::path::Path) {
    let gap = 6;
    let width = b.w * 2 + gap;
    let mut img = vec![255u8; width * b.h * 3];
    for (k, h) in [&b.plain, &b.lowland].into_iter().enumerate() {
        for y in 0..b.h {
            for x in 0..b.w {
                let i = y * b.w + x;
                let ix = x + k * (b.w + gap);
                let rgb = if b.land[i] {
                    let shade = hillshade(h, b.w, b.h, x, y, b.pixel_m);
                    let t = (f64::from(h[i]) / 600.0).clamp(0.0, 1.0);
                    [110.0 + 120.0 * t, 150.0 + 60.0 * t, 90.0 + 100.0 * t]
                        .map(|c| (c * shade).clamp(0.0, 255.0) as u8)
                } else {
                    [40, 70, 120]
                };
                img[(y * width + ix) * 3..(y * width + ix) * 3 + 3].copy_from_slice(&rgb);
            }
        }
    }
    let file = std::fs::File::create(path).unwrap();
    let mut enc = png::Encoder::new(std::io::BufWriter::new(file), width as u32, b.h as u32);
    enc.set_color(png::ColorType::Rgb);
    enc.set_depth(png::BitDepth::Eight);
    enc.write_header().unwrap().write_image_data(&img).unwrap();
}

/// Lambertian hillshade (light from the north-west at 45°, slopes exaggerated 3×).
fn hillshade(h: &[f32], w: usize, ht: usize, x: usize, y: usize, pixel_m: f64) -> f64 {
    let at = |x: usize, y: usize| f64::from(h[y * w + x]);
    let (x0, x1) = (x.saturating_sub(1), (x + 1).min(w - 1));
    let (y0, y1) = (y.saturating_sub(1), (y + 1).min(ht - 1));
    let gx = (at(x1, y) - at(x0, y)) / ((x1 - x0).max(1) as f64 * pixel_m);
    let gy = (at(x, y1) - at(x, y0)) / ((y1 - y0).max(1) as f64 * pixel_m);
    let (dx, dn) = (gx * 3.0, -gy * 3.0);
    let l = [-0.5f64, 0.5, math::sqrt(0.5)];
    let nl = math::sqrt(dx * dx + dn * dn + 1.0);
    ((-dx * l[0] - dn * l[1] + l[2]) / nl / l[2]).clamp(0.3, 1.4)
}
