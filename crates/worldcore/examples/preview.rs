//! Visual QA: renders equirectangular PNGs of a world's layers and prints stage timings and a
//! land hypsometry histogram.
//! `cargo run -p terraforge-worldcore --release --example preview -- <out_dir> [seed] [quality] [layers,...]`

use std::time::Instant;

use rayon::prelude::*;

use worldcore::config::{Quality, WorldConfig};
use worldcore::history::History;
use worldcore::progress::Ctx;
use worldcore::render::{self, Layer};
use worldcore::world::World;

/// Prints the area-weighted share of land per elevation band, plus median and max.
fn hypsometry(label: &str, world: &World) {
    const BANDS: [f32; 10] = [
        200.0, 500.0, 1000.0, 1500.0, 2000.0, 3000.0, 4000.0, 5000.0, 6000.0, 8000.0,
    ];
    let mut land: Vec<(f32, f64)> = (0..world.mesh.len())
        .filter(|&c| world.elevation[c] >= 0.0)
        .map(|c| (world.elevation[c], world.mesh.area[c]))
        .collect();
    let total: f64 = land.iter().map(|l| l.1).sum();
    let all: f64 = world.mesh.area.iter().sum();
    land.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut acc = 0.0;
    let mut median = 0.0;
    for &(e, a) in &land {
        acc += a;
        if acc >= total * 0.5 {
            median = e;
            break;
        }
    }
    let max = land.last().map_or(0.0, |l| l.0);
    let mut line = format!(
        "[{label}] land {:.1}%  median {:.0} m  max {:.0} m |",
        100.0 * total / all,
        median,
        max
    );
    let mut lo = 0.0f32;
    for hi in BANDS.iter().copied().chain([f32::INFINITY]) {
        let a: f64 = land
            .iter()
            .filter(|l| l.0 >= lo && l.0 < hi)
            .map(|l| l.1)
            .sum();
        line += &format!(" <{}:{:.1}", hi, 100.0 * a / total);
        lo = hi;
    }
    let above2k: f64 = land.iter().filter(|l| l.0 >= 2000.0).map(|l| l.1).sum();
    line += &format!(" | >=2000m {:.1}%", 100.0 * above2k / total);
    eprintln!("{line}");
}

fn main() {
    let mut args = std::env::args().skip(1);
    let out = std::path::PathBuf::from(args.next().expect("out dir"));
    let seed = args.next().unwrap_or_else(|| "terraforge".into());
    let quality = match args.next().as_deref() {
        Some("draft") => Quality::Draft,
        Some("high") => Quality::High,
        _ => Quality::Standard,
    };
    let layers = args.next().unwrap_or_else(|| "elevation".into());
    std::fs::create_dir_all(&out).unwrap();
    let cfg = WorldConfig {
        seed,
        quality,
        ..Default::default()
    };
    let ctx = Ctx::silent();
    let t = Instant::now();
    let mut h = History::new(&cfg);
    h.run(0, cfg.timeline.duration_myr, &ctx)
        .expect("not cancelled");
    eprintln!("history {:.2?}", t.elapsed());
    let t = Instant::now();
    let mut world = h.finish_terrain(0, cfg.timeline.duration_myr, &cfg);
    eprintln!(
        "finish_terrain {:.2?} ({} cells)",
        t.elapsed(),
        world.mesh.len()
    );
    hypsometry("synth", &world);
    // Same sequence as `pipeline::finish`, timed per stage.
    let t = Instant::now();
    world.climate = Some(worldcore::climate::simulate(&world, &ctx).expect("not cancelled"));
    eprintln!("climate {:.2?}", t.elapsed());
    let t = Instant::now();
    worldcore::hydro::simulate(&mut world, &ctx).expect("not cancelled");
    eprintln!("hydro #1 {:.2?}", t.elapsed());
    hypsometry("hydro1", &world);
    world.climate = Some(worldcore::climate::simulate(&world, &ctx).expect("not cancelled"));
    let t = Instant::now();
    worldcore::hydro::simulate(&mut world, &ctx).expect("not cancelled");
    eprintln!("hydro #2 {:.2?}", t.elapsed());
    let t = Instant::now();
    worldcore::pipeline::run_from(&mut world, worldcore::pipeline::Stage::Epoch, &ctx)
        .expect("not cancelled");
    eprintln!("epoch+biomes+population {:.2?}", t.elapsed());
    hypsometry("final", &world);

    // Optional regional view: PREVIEW_VIEW="lat_north,lat_south,lon_west,lon_east".
    let view: [f64; 4] = std::env::var("PREVIEW_VIEW")
        .ok()
        .map(|v| {
            let x: Vec<f64> = v.split(',').map(|s| s.trim().parse().unwrap()).collect();
            [x[0], x[1], x[2], x[3]]
        })
        .unwrap_or([90.0, -90.0, -180.0, 180.0]);
    let w: u32 = std::env::var("PREVIEW_WIDTH")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(1024);
    let h = ((f64::from(w) * (view[0] - view[1]) / (view[3] - view[2])).round() as u32).max(1);
    // Hillshade sample step: about one output pixel, but never finer than the detail noise.
    let px_rad = (view[3] - view[2]).to_radians() / f64::from(w);
    let step = px_rad.max(world.mesh.spacing * 0.08);
    for name in layers.split(',') {
        // `<layer>+shade` multiplies the layer by a hillshade (QA only).
        let (lname, shade) = match name.strip_suffix("+shade") {
            Some(l) => (l, true),
            None => (name, false),
        };
        let layer = Layer::parse(lname).unwrap_or_else(|| panic!("bad layer {lname}"));
        let rows: Vec<Vec<u8>> = (0..h)
            .into_par_iter()
            .map(|py| {
                let mut s = render::Sampler::new(&world);
                let lat = view[0] - (f64::from(py) + 0.5) * (view[0] - view[1]) / f64::from(h);
                let mut row = Vec::with_capacity(w as usize * 4);
                for px in 0..w {
                    let lon = view[2] + (f64::from(px) + 0.5) * (view[3] - view[2]) / f64::from(w);
                    let p = worldcore::math::from_lat_lon(lat, lon);
                    let mut c = s.pixel(layer, p);
                    if shade {
                        let k = s.hillshade(p, step, 12.0);
                        for v in &mut c[..3] {
                            *v = (f32::from(*v) * k).clamp(0.0, 255.0) as u8;
                        }
                    }
                    row.extend_from_slice(&c);
                }
                row
            })
            .collect();
        let rgba = rows.concat();
        let path = out.join(format!("{}.png", name.replace([':', '+'], "_")));
        let file = std::fs::File::create(&path).unwrap();
        let mut enc = png::Encoder::new(std::io::BufWriter::new(file), w, h);
        enc.set_color(png::ColorType::Rgba);
        enc.set_depth(png::BitDepth::Eight);
        enc.write_header().unwrap().write_image_data(&rgba).unwrap();
        eprintln!("wrote {}", path.display());
    }
}
