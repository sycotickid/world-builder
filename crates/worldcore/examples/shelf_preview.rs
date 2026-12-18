//! Visual QA for sea colour across continental shelves: renders the satellite layer as a
//! world map plus close-up crops around the widest shelves (where the shallow-water
//! contours are most visible).
//!
//! `cargo run -p terraforge-worldcore --release --example shelf_preview -- <out_dir> [seed] [quality] [layer]`

use std::path::Path;

use rayon::prelude::*;

use worldcore::config::{Quality, WorldConfig};
use worldcore::math;
use worldcore::render::{self, Layer, Sampler};
use worldcore::world::World;

fn main() {
    let mut args = std::env::args().skip(1);
    let out = std::path::PathBuf::from(args.next().expect("out dir"));
    let seed = args.next().unwrap_or_else(|| "terraforge".into());
    let quality = match args.next().as_deref() {
        Some("draft") => Quality::Draft,
        Some("high") => Quality::High,
        _ => Quality::Standard,
    };
    let layer = Layer::parse(&args.next().unwrap_or_else(|| "satellite".into())).expect("layer");
    std::fs::create_dir_all(&out).unwrap();
    let cfg = WorldConfig {
        seed: seed.clone(),
        quality,
        ..Default::default()
    };
    let world = worldcore::golden::preview_world(&cfg);
    world.warm_caches();
    let (w, h) = (2048u32, 1024u32);
    let rgba = render::render_equirect_rows(&world, layer, w, h, 0, h);
    save(&out.join(format!("{seed}_world.png")), w, h, &rgba);
    for (i, c) in shelf_sites(&world, 4).into_iter().enumerate() {
        let (lat, lon) = math::to_lat_lon(world.mesh.points[c]);
        eprintln!("crop {i}: {lat:.1}, {lon:.1}");
        crop(
            &world,
            layer,
            lat,
            lon,
            7.0,
            768,
            &out.join(format!("{seed}_shelf{i}.png")),
        );
    }
}

/// Sea cells with the most shallow shelf around them, a few cells apart.
fn shelf_sites(world: &World, k: usize) -> Vec<usize> {
    let mesh = &world.mesh;
    let shallow = |c: usize| (-200.0..0.0).contains(&world.elevation[c]);
    let mut score: Vec<(usize, usize)> = (0..mesh.len())
        .filter(|&c| shallow(c))
        .map(|c| {
            let mut ring = vec![c];
            for _ in 0..3 {
                let next: Vec<usize> = ring
                    .iter()
                    .flat_map(|&x| mesh.neighbors(x).iter().map(|&j| j as usize))
                    .collect();
                ring.extend(next);
                ring.sort_unstable();
                ring.dedup();
            }
            let n = ring.iter().filter(|&&x| shallow(x)).count();
            let deep = ring.iter().any(|&x| world.elevation[x] < -1000.0);
            let land = ring.iter().any(|&x| world.elevation[x] >= 0.0);
            (if deep && land { n } else { 0 }, c)
        })
        .collect();
    score.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
    let mut out: Vec<usize> = Vec::new();
    for (_, c) in score {
        if out
            .iter()
            .all(|&o| math::angle(mesh.points[o], mesh.points[c]) > 0.4)
        {
            out.push(c);
            if out.len() == k {
                break;
            }
        }
    }
    out
}

fn crop(world: &World, layer: Layer, lat0: f64, lon0: f64, half_deg: f64, size: u32, path: &Path) {
    let coslat = math::cos(lat0.to_radians()).max(0.2);
    let rows: Vec<Vec<u8>> = (0..size)
        .into_par_iter()
        .map(|py| {
            let mut s = Sampler::new(world);
            let lat = lat0 + half_deg - 2.0 * half_deg * (f64::from(py) + 0.5) / f64::from(size);
            let mut row = Vec::with_capacity(size as usize * 4);
            for px in 0..size {
                let lon = lon0 - half_deg / coslat
                    + 2.0 * half_deg / coslat * (f64::from(px) + 0.5) / f64::from(size);
                row.extend_from_slice(&s.pixel(layer, math::from_lat_lon(lat, lon)));
            }
            row
        })
        .collect();
    save(path, size, size, &rows.concat());
}

fn save(path: &Path, w: u32, h: u32, rgba: &[u8]) {
    let file = std::fs::File::create(path).unwrap();
    let mut enc = png::Encoder::new(std::io::BufWriter::new(file), w, h);
    enc.set_color(png::ColorType::Rgba);
    enc.set_depth(png::BitDepth::Eight);
    enc.write_header().unwrap().write_image_data(rgba).unwrap();
}
