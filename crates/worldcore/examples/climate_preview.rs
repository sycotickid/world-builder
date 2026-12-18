//! Visual QA for the climate stage: renders equirectangular PNGs of annual temperature and
//! precipitation (plus January/July temperature) for a noise world and prints timings.
//! `cargo run -p terraforge-worldcore --release --example climate_preview -- <out_dir> [seed] [quality]`

use std::time::Instant;

use worldcore::config::{Quality, WorldConfig};
use worldcore::progress::Ctx;
use worldcore::render::{self, Layer};

fn main() {
    let mut args = std::env::args().skip(1);
    let out = std::path::PathBuf::from(args.next().expect("out dir"));
    let seed = args.next().unwrap_or_else(|| "terraforge".into());
    let quality = match args.next().as_deref() {
        Some("draft") => Quality::Draft,
        Some("high") => Quality::High,
        _ => Quality::Standard,
    };
    std::fs::create_dir_all(&out).unwrap();
    let cfg = WorldConfig {
        seed,
        quality,
        ..Default::default()
    };
    let t = Instant::now();
    let mut world = worldcore::terrain::noise_world(&cfg);
    eprintln!("world: {} cells in {:.2?}", world.mesh.len(), t.elapsed());
    let t = Instant::now();
    let climate = worldcore::climate::simulate(&world, &Ctx::silent()).unwrap();
    eprintln!(
        "climate in {:.2?}: global mean {:.2} °C, {} cells/hemisphere, Hadley edge {:.1}°",
        t.elapsed(),
        climate.global_mean_c,
        climate.hadley_cells,
        climate.hadley_edge_deg
    );
    // Zonal-mean summary (10° bands, both hemispheres).
    {
        let cl = &climate;
        let mut s = [[0.0f64; 4]; 18];
        for c in 0..world.mesh.len() {
            let (lat, _) = worldcore::math::to_lat_lon(world.mesh.points[c]);
            let b = (((lat + 90.0) / 10.0) as usize).min(17);
            let a = world.mesh.area[c];
            s[b][0] += a;
            s[b][1] += a * f64::from(cl.annual_temp(c));
            s[b][2] += a * f64::from(cl.annual_precip(c));
            s[b][3] += a * f64::from(cl.wind[c].iter().map(|u| u[0]).sum::<f32>() / 12.0);
        }
        for (b, v) in s.iter().enumerate().rev() {
            eprintln!(
                "lat {:4}..{:4}: T {:6.1} °C  P {:6.0} mm/yr  u {:5.1} m/s",
                b as i32 * 10 - 90,
                b as i32 * 10 - 80,
                v[1] / v[0],
                v[2] / v[0],
                v[3] / v[0]
            );
        }
    }
    let t = Instant::now();
    let q = worldcore::climate::quick_annual(&cfg, &world.mesh, &world.elevation, 280.0);
    eprintln!(
        "quick_annual in {:.2?}: global mean {:.2} °C",
        t.elapsed(),
        q.global_mean_c
    );
    for m in [0usize, 6] {
        for j in &climate.jets[m] {
            let n = j.len() as f32;
            eprintln!(
                "month {m}: jet mean lat {:6.1}, mean speed {:5.1} m/s",
                j.iter().map(|p| p[0]).sum::<f32>() / n,
                j.iter().map(|p| p[2]).sum::<f32>() / n
            );
        }
    }
    world.climate = Some(climate);
    let (w, h) = (1024u32, 512u32);
    for name in [
        "temperature:annual",
        "temperature:0",
        "temperature:6",
        "precipitation:annual",
        "precipitation:0",
        "precipitation:6",
        "elevation",
    ] {
        let layer = Layer::parse(name).unwrap();
        let rgba = render::render_equirect_rows(&world, layer, w, h, 0, h);
        let path = out.join(format!("{}.png", name.replace(':', "_")));
        let file = std::fs::File::create(&path).unwrap();
        let mut enc = png::Encoder::new(std::io::BufWriter::new(file), w, h);
        enc.set_color(png::ColorType::Rgba);
        enc.set_depth(png::BitDepth::Eight);
        enc.write_header().unwrap().write_image_data(&rgba).unwrap();
        eprintln!("wrote {}", path.display());
    }
}
