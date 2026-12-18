//! Visual QA for the landforms stage: builds worlds up to the recent epoch, applies
//! `landforms::apply`, and writes a world map with feature markers plus a before / after /
//! difference crop (hillshaded, with lakes and rivers) around every detected feature.
//!
//! `cargo run -p terraforge-worldcore --release --example landforms_preview -- <out_dir> [seed,seed,…] [draft|standard|high] [max_labelled,…]`
//!
//! With a `max_labelled` list (e.g. `30,60,150`) only the recorded / labelled feature
//! counts per setting (and with `perKindCap = 4`) are printed, without images.

use std::path::{Path, PathBuf};
use std::time::Instant;

use worldcore::config::{Quality, WorldConfig};
use worldcore::history::History;
use worldcore::hydro;
use worldcore::landforms::{self, Landform, LandformKind};
use worldcore::math;
use worldcore::palette;
use worldcore::progress::Ctx;
use worldcore::render::{self, Layer, Sampler};
use worldcore::world::World;

fn main() {
    let mut args = std::env::args().skip(1);
    let out = PathBuf::from(args.next().unwrap_or_else(|| "landforms".into()));
    let seeds = args.next().unwrap_or_else(|| "terraforge".into());
    let quality = match args.next().as_deref() {
        Some("draft") => Quality::Draft,
        Some("high") => Quality::High,
        _ => Quality::Standard,
    };
    let counts: Vec<u32> = args
        .next()
        .map(|s| s.split(',').filter_map(|v| v.parse().ok()).collect())
        .unwrap_or_default();
    std::fs::create_dir_all(&out).unwrap();
    for seed in seeds.split(',') {
        let cfg = WorldConfig {
            seed: seed.to_string(),
            quality,
            ..Default::default()
        };
        let t = Instant::now();
        let before = build(&cfg);
        eprintln!("[{seed}] world to epoch: {:.2?}", t.elapsed());
        if !counts.is_empty() {
            for (m, cap) in counts.iter().map(|&m| (m, None)).chain([(30, Some(4))]) {
                let mut w = before.clone();
                w.config.landforms.max_labelled = m;
                w.config.landforms.per_kind_cap = cap;
                let t = Instant::now();
                let lf = landforms::apply(&mut w, &Ctx::silent()).unwrap();
                let ms = t.elapsed().as_millis();
                let kinds: Vec<String> = lf
                    .summary()
                    .iter()
                    .map(|(k, n)| format!("{} {n}", k.id()))
                    .collect();
                let lab: Vec<String> = lf
                    .labelled()
                    .iter()
                    .map(|f| f.kind.id().to_string())
                    .collect();
                let mut lab_kinds: Vec<(String, usize)> = Vec::new();
                for k in lab {
                    match lab_kinds.iter_mut().find(|(x, _)| *x == k) {
                        Some(e) => e.1 += 1,
                        None => lab_kinds.push((k, 1)),
                    }
                }
                println!(
                    "{seed} max_labelled={m} per_kind_cap={cap:?}: {} recorded, {} labelled, {ms} ms\n  recorded [{}]\n  labelled [{}]",
                    lf.features.len(),
                    lf.labelled().len(),
                    kinds.join(", "),
                    lab_kinds
                        .iter()
                        .map(|(k, n)| format!("{k} {n}"))
                        .collect::<Vec<_>>()
                        .join(", ")
                );
            }
            continue;
        }
        let mut after = before.clone();
        let t = Instant::now();
        let lf = landforms::apply(&mut after, &Ctx::silent()).unwrap();
        eprintln!(
            "[{seed}] landforms: {:.2?} ({} cells), {} features",
            t.elapsed(),
            after.mesh.len(),
            lf.features.len()
        );
        for (k, n) in lf.summary() {
            eprintln!("  {:<18} {n}", k.label());
        }
        match landforms::validate_hydro(&after) {
            Ok(()) => eprintln!("  hydro valid"),
            Err(e) => eprintln!("  HYDRO INVALID: {e}"),
        }
        eprintln!(
            "  uphill receivers: {} -> {}",
            landforms::uphill_count(&before),
            landforms::uphill_count(&after)
        );
        // Warm the lazy relief caches outside the parallel renderers: initialising a
        // `OnceLock` from inside a rayon job whose init is itself parallel can deadlock.
        let _ = (before.relief(), after.relief());
        let dir = out.join(seed);
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        world_map(&after, &lf.features, &dir.join("map.png"));
        for (i, f) in lf.features.iter().enumerate() {
            let name = format!("{:02}_{}.png", i, f.kind.id());
            eprintln!(
                "  #{i:02} {:<18} at {:6.1},{:7.1}  {} cells, relief {:.0} m, {:.0} km",
                f.kind.label(),
                f.lat,
                f.lon,
                f.cells.len(),
                f.relief_m,
                f.length_km
            );
            crop(&before, &after, f, &dir.join(name));
        }
    }
}

fn build(cfg: &WorldConfig) -> World {
    // `plateau*` seeds: synthetic dry plateau fixture (exercises canyons).
    if cfg.seed.starts_with("plateau") {
        return landforms::plateau_test_world(cfg);
    }
    let ctx = Ctx::silent();
    let mut h = History::new(cfg);
    h.run(0, cfg.timeline.duration_myr, &ctx).unwrap();
    let mut w = h.finish_terrain(0, cfg.timeline.duration_myr, cfg);
    w.climate = Some(worldcore::climate::simulate(&w, &ctx).unwrap());
    hydro::simulate(&mut w, &ctx).unwrap();
    w.climate = Some(worldcore::climate::simulate(&w, &ctx).unwrap());
    hydro::simulate(&mut w, &ctx).unwrap();
    w.epoch = Some(worldcore::epoch::simulate(&w, &ctx).unwrap());
    w
}

fn kind_color(k: LandformKind) -> [u8; 3] {
    let i = LandformKind::ALL.iter().position(|&x| x == k).unwrap() as u32;
    palette::categorical(i + 3)
}

fn save(path: &Path, w: u32, h: u32, rgba: &[u8]) {
    let file = std::fs::File::create(path).unwrap();
    let mut enc = png::Encoder::new(std::io::BufWriter::new(file), w, h);
    enc.set_color(png::ColorType::Rgba);
    enc.set_depth(png::BitDepth::Eight);
    enc.write_header().unwrap().write_image_data(rgba).unwrap();
}

fn put(rgba: &mut [u8], w: u32, h: u32, x: i64, y: i64, c: [u8; 3]) {
    if y < 0 || y >= i64::from(h) {
        return;
    }
    let x = x.rem_euclid(i64::from(w));
    let i = ((y * i64::from(w) + x) * 4) as usize;
    rgba[i..i + 3].copy_from_slice(&c);
}

fn world_map(world: &World, features: &[Landform], path: &Path) {
    let (w, h) = (2048u32, 1024u32);
    let mut rgba = render::render_equirect_rows(world, Layer::Elevation, w, h, 0, h);
    for f in features {
        let x = ((f.lon + 180.0) / 360.0 * f64::from(w)) as i64;
        let y = ((90.0 - f.lat) / 180.0 * f64::from(h)) as i64;
        let col = kind_color(f.kind);
        for dy in -7i64..=7 {
            for dx in -7i64..=7 {
                let r2 = dx * dx + dy * dy;
                if (30..=49).contains(&r2) {
                    put(&mut rgba, w, h, x + dx, y + dy, [0, 0, 0]);
                } else if (12..30).contains(&r2) {
                    put(&mut rgba, w, h, x + dx, y + dy, col);
                }
            }
        }
    }
    save(path, w, h, &rgba);
}

/// Hillshaded elevation (+ lakes and rivers) of a lat/lon window.
fn panel(world: &World, lat0: f64, lon0: f64, half_deg: f64, size: u32) -> Vec<[u8; 3]> {
    let s = size as usize;
    let coslat = math::cos(lat0.to_radians()).max(0.2);
    let mut elev = vec![0f32; s * s];
    let mut cell = vec![0u32; s * s];
    let mut sampler = Sampler::new(world);
    let mut hint = None;
    let pos = |px: usize, py: usize| {
        let lat = lat0 + half_deg * (1.0 - 2.0 * (py as f64 + 0.5) / s as f64);
        let lon = lon0 + half_deg / coslat * (2.0 * (px as f64 + 0.5) / s as f64 - 1.0);
        math::from_lat_lon(lat.clamp(-89.9, 89.9), lon)
    };
    for py in 0..s {
        for px in 0..s {
            let p = pos(px, py);
            elev[py * s + px] = sampler.elevation(p);
            let c = world.mesh.nearest(p, hint);
            hint = Some(c);
            cell[py * s + px] = c;
        }
    }
    let km_per_px = 2.0 * half_deg * 111.0 / s as f64;
    let hy = world.hydro.as_ref();
    let mut out = vec![[0u8; 3]; s * s];
    for py in 0..s {
        for px in 0..s {
            let i = py * s + px;
            let e = elev[i];
            let ex = elev[py * s + (px + 1).min(s - 1)] - elev[py * s + px.saturating_sub(1)];
            let ey = elev[(py + 1).min(s - 1) * s + px] - elev[py.saturating_sub(1) * s + px];
            let (dx, dy) = (
                f64::from(ex) / (100.0 * km_per_px),
                f64::from(ey) / (100.0 * km_per_px),
            );
            let nl = math::sqrt(dx * dx + dy * dy + 1.0);
            let shade = ((-dx + dy + 1.0) / (nl * math::sqrt(3.0))).clamp(0.0, 1.0);
            let mut col = palette::elevation(e);
            if let Some(h) = hy
                && h.lake[cell[i] as usize] != 0
                && e < h.lake_level[cell[i] as usize] + 30.0
            {
                col = [50, 100, 205];
            }
            let k = if e >= 0.0 {
                0.45 + 0.75 * shade
            } else {
                0.85 + 0.15 * shade
            };
            out[i] = col.map(|v| (f64::from(v) * k).clamp(0.0, 255.0) as u8);
        }
    }
    // Rivers.
    let lines = hydro::river_polylines(world, 150.0);
    let to_px = |lat: f64, lon: f64| {
        let mut dl = lon - lon0;
        dl = (dl + 540.0).rem_euclid(360.0) - 180.0;
        let x = (dl * coslat / half_deg + 1.0) * 0.5 * s as f64;
        let y = (1.0 - (lat - lat0) / half_deg) * 0.5 * s as f64;
        (x, y)
    };
    for l in &lines {
        for k in 1..l.points.len() {
            let (x0, y0) = to_px(l.points[k - 1][0], l.points[k - 1][1]);
            let (x1, y1) = to_px(l.points[k][0], l.points[k][1]);
            if (x0 < -50.0 && x1 < -50.0) || (x0 > s as f64 + 50.0 && x1 > s as f64 + 50.0) {
                continue;
            }
            let steps = ((x1 - x0).abs().max((y1 - y0).abs()) * 2.0)
                .ceil()
                .clamp(1.0, 4000.0) as usize;
            for st in 0..=steps {
                let t = st as f64 / steps as f64;
                let x = (x0 + (x1 - x0) * t) as i64;
                let y = (y0 + (y1 - y0) * t) as i64;
                if x >= 0 && y >= 0 && (x as usize) < s && (y as usize) < s {
                    out[y as usize * s + x as usize] = [30, 70, 220];
                }
            }
        }
    }
    out
}

fn crop(before: &World, after: &World, f: &Landform, path: &Path) {
    let size = 360u32;
    let half_deg = (f.length_km * 1.1 / 111.0).clamp(1.6, 14.0);
    let a = panel(before, f.lat, f.lon, half_deg, size);
    let b = panel(after, f.lat, f.lon, half_deg, size);
    // Difference panel: blue = lowered, red = raised; feature cells outlined.
    let s = size as usize;
    let coslat = math::cos(f.lat.to_radians()).max(0.2);
    let mut diff = vec![[0u8; 3]; s * s];
    let mut sa = Sampler::new(before);
    let mut sb = Sampler::new(after);
    let mut hint = None;
    for py in 0..s {
        for px in 0..s {
            let lat = f.lat + half_deg * (1.0 - 2.0 * (py as f64 + 0.5) / s as f64);
            let lon = f.lon + half_deg / coslat * (2.0 * (px as f64 + 0.5) / s as f64 - 1.0);
            let p = math::from_lat_lon(lat.clamp(-89.9, 89.9), lon);
            let d = sb.elevation(p) - sa.elevation(p);
            let c = after.mesh.nearest(p, hint);
            hint = Some(c);
            let t = (f64::from(d.abs()) / 300.0).sqrt().min(1.0);
            let base = if d > 0.5 {
                [255, (255.0 * (1.0 - t)) as u8, (255.0 * (1.0 - t)) as u8]
            } else if d < -0.5 {
                [(255.0 * (1.0 - t)) as u8, (255.0 * (1.0 - t)) as u8, 255]
            } else if after.elevation[c as usize] >= 0.0 {
                [225, 225, 215]
            } else {
                [190, 205, 225]
            };
            diff[py * s + px] = if f.cells.contains(&c) && (px + py) % 6 == 0 {
                [0, 0, 0]
            } else {
                base
            };
        }
    }
    let gap = 6usize;
    let w = 3 * s + 2 * gap;
    let mut rgba = vec![255u8; w * s * 4];
    for (k, pan) in [a, b, diff].iter().enumerate() {
        for py in 0..s {
            for px in 0..s {
                let i = (py * w + k * (s + gap) + px) * 4;
                rgba[i..i + 3].copy_from_slice(&pan[py * s + px]);
            }
        }
    }
    save(path, w as u32, size, &rgba);
}
