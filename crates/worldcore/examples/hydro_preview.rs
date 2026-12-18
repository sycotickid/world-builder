//! Visual QA for hydrology: eroded elevation with lakes and rivers on top.
//! `cargo run -p terraforge-worldcore --release --example hydro_preview -- <out.png> [seed] [quality] [min_q]`

use std::time::Instant;

use worldcore::config::{Quality, WorldConfig};
use worldcore::hydro;
use worldcore::math;
use worldcore::progress::Ctx;
use worldcore::render::{self, Layer};

fn main() {
    let mut args = std::env::args().skip(1);
    let out = std::path::PathBuf::from(args.next().unwrap_or_else(|| "hydro.png".into()));
    let seed = args.next().unwrap_or_else(|| "terraforge".into());
    let quality = match args.next().as_deref() {
        Some("draft") => Quality::Draft,
        Some("high") => Quality::High,
        _ => Quality::Standard,
    };
    let min_q: f32 = args.next().and_then(|s| s.parse().ok()).unwrap_or(100.0);
    let cfg = WorldConfig {
        seed,
        quality,
        ..Default::default()
    };
    let mut world = worldcore::terrain::noise_world(&cfg);
    let before = world.elevation.clone();
    let t = Instant::now();
    hydro::simulate(&mut world, &Ctx::silent()).unwrap();
    eprintln!(
        "hydrology: {:.2?} ({} cells)",
        t.elapsed(),
        world.mesh.len()
    );
    let hy = world.hydro.as_ref().unwrap();
    let pairs = || before.iter().zip(&world.elevation);
    eprintln!(
        "land->sea {} cells, sea->land {} cells, max sediment {:.0} m, max elev {:.0} -> {:.0}",
        pairs().filter(|(a, b)| **a >= 0.0 && **b < 0.0).count(),
        pairs().filter(|(a, b)| **a < 0.0 && **b >= 0.0).count(),
        hy.sediment.iter().cloned().fold(0.0, f32::max),
        before.iter().cloned().fold(f32::MIN, f32::max),
        world.elevation.iter().cloned().fold(f32::MIN, f32::max),
    );
    let (endo, salt) = (
        hy.lakes.iter().filter(|l| l.endorheic).count(),
        hy.lakes.iter().filter(|l| l.salt).count(),
    );
    eprintln!(
        "{} lakes ({endo} endorheic, {salt} salt), max discharge {:.0} m3/s, max order {}",
        hy.lakes.len(),
        hy.discharge.iter().cloned().fold(0.0, f32::max),
        hy.order.iter().max().unwrap()
    );

    let (w, h) = (2048u32, 1024u32);
    let mut rgba = render::render_equirect_rows(&world, Layer::Elevation, w, h, 0, h);

    // Lakes.
    let mut hint = None;
    for py in 0..h {
        let lat = 90.0 - (f64::from(py) + 0.5) * 180.0 / f64::from(h);
        for px in 0..w {
            let lon = (f64::from(px) + 0.5) * 360.0 / f64::from(w) - 180.0;
            let c = world.mesh.nearest(math::from_lat_lon(lat, lon), hint);
            hint = Some(c);
            let l = hy.lake[c as usize];
            if l != 0 {
                let col = if hy.lakes[l as usize - 1].salt {
                    [200, 230, 235]
                } else if hy.lakes[l as usize - 1].endorheic {
                    [60, 150, 200]
                } else {
                    [40, 90, 200]
                };
                let i = ((py * w + px) * 4) as usize;
                rgba[i..i + 3].copy_from_slice(&col);
            }
        }
    }

    // Rivers.
    let t = Instant::now();
    let lines = hydro::river_polylines(&world, min_q);
    eprintln!("{} river segments in {:.2?}", lines.len(), t.elapsed());
    let to_px = |p: [f64; 2]| {
        (
            (p[1] + 180.0) / 360.0 * f64::from(w),
            (90.0 - p[0]) / 180.0 * f64::from(h),
        )
    };
    for line in &lines {
        let r = if line.order >= 4 { 1i64 } else { 0 };
        for k in 1..line.points.len() {
            let (x0, y0) = to_px(line.points[k - 1]);
            let (x1, y1) = to_px(line.points[k]);
            let steps = ((x1 - x0).abs().max((y1 - y0).abs()) * 2.0).ceil().max(1.0) as usize;
            for s in 0..=steps {
                let t = s as f64 / steps as f64;
                let x = (x0 + (x1 - x0) * t).floor() as i64;
                let y = (y0 + (y1 - y0) * t).floor() as i64;
                for dy in -r..=r {
                    for dx in -r..=r {
                        let xx = (x + dx).rem_euclid(i64::from(w));
                        let yy = (y + dy).clamp(0, i64::from(h) - 1);
                        let i = ((yy * i64::from(w) + xx) * 4) as usize;
                        rgba[i..i + 3].copy_from_slice(&[20, 60, 230]);
                    }
                }
            }
        }
    }

    let file = std::fs::File::create(&out).unwrap();
    let mut enc = png::Encoder::new(std::io::BufWriter::new(file), w, h);
    enc.set_color(png::ColorType::Rgba);
    enc.set_depth(png::BitDepth::Eight);
    enc.write_header().unwrap().write_image_data(&rgba).unwrap();
    eprintln!("wrote {}", out.display());
}
