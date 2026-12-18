//! Visual QA for tectonic history: runs a history, prints metrics/markers and per-plate
//! speeds, and renders frame plates/elevation plus a finished terrain at the end.
//! `cargo run -p terraforge-worldcore --release --example history_preview -- <out_dir> [seed] [myr]`

use std::time::Instant;

use worldcore::config::{Quality, WorldConfig};
use worldcore::history::History;
use worldcore::math;
use worldcore::progress::Ctx;
use worldcore::render::{self, Layer};
use worldcore::tectonics::{self, is_cont};
use worldcore::world::World;

fn save(world: &World, layer: &str, path: std::path::PathBuf) {
    let (w, h) = (1024u32, 512u32);
    let rgba = render::render_equirect_rows(world, Layer::parse(layer).unwrap(), w, h, 0, h);
    let mut enc = png::Encoder::new(
        std::io::BufWriter::new(std::fs::File::create(&path).unwrap()),
        w,
        h,
    );
    enc.set_color(png::ColorType::Rgba);
    enc.set_depth(png::BitDepth::Eight);
    enc.write_header().unwrap().write_image_data(&rgba).unwrap();
}

fn main() {
    let mut a = std::env::args().skip(1);
    let out = std::path::PathBuf::from(a.next().expect("out dir"));
    let seed = a.next().unwrap_or_else(|| "terraforge".into());
    let myr: f64 = a.next().and_then(|s| s.parse().ok()).unwrap_or(400.0);
    std::fs::create_dir_all(&out).unwrap();
    let cfg = WorldConfig {
        seed,
        quality: Quality::Standard,
        ..Default::default()
    };
    let t = Instant::now();
    let mut h = History::new(&cfg);
    eprintln!("init {:.2?}", t.elapsed());
    let t = Instant::now();
    h.run(0, myr, &Ctx::silent()).unwrap();
    eprintln!(
        "history {myr} Myr: {:.2?}, {} frames, {} checkpoints",
        t.elapsed(),
        h.branches[0].frames.len(),
        h.branches[0].checkpoints.len()
    );
    let total: f64 = h.mesh.area.iter().sum();
    for f in h.frames(0).iter().step_by(5) {
        let m = &f.metrics;
        let cont: f64 = (0..h.mesh.len())
            .filter(|&c| is_cont(f.crust[c]))
            .map(|c| h.mesh.area[c])
            .sum();
        eprintln!(
            "t={:>5.0} land={:.2} crust={:.2} cont={} largest={:.2} plates={} speed={:.1} orogen={:.0}km",
            m.time_myr,
            m.land_fraction,
            cont / total,
            m.continent_count,
            m.largest_landmass_share,
            m.plate_count,
            m.mean_plate_speed_cm_yr,
            m.orogen_km
        );
    }
    let mut counts = std::collections::BTreeMap::new();
    for e in h.events(0) {
        *counts.entry(format!("{:?}", e.kind)).or_insert(0) += 1;
    }
    eprintln!("events: {counts:?}");
    for mk in h.markers(0).iter().take(25) {
        eprintln!("marker {:>5.0} {} {}", mk.time_myr, mk.kind, mk.label);
    }
    // Per-plate RMS surface speeds at a few times (cm/yr; * marks continental plates).
    let radius = cfg.planet.radius_km();
    for t_s in [myr * 0.25, myr * 0.5, myr * 0.75, myr] {
        let st = h.state_at(0, t_s);
        let np = st.plates.len();
        let (mut a, mut v2, mut ca) = (vec![0.0; np], vec![0.0; np], vec![0.0; np]);
        for c in 0..h.mesh.len() {
            let p = st.plate[c] as usize;
            let v = math::len(st.plates[p].velocity(h.mesh.points[c]));
            a[p] += h.mesh.area[c];
            v2[p] += v * v * h.mesh.area[c];
            if is_cont(st.crust[c]) {
                ca[p] += h.mesh.area[c];
            }
        }
        let mut s: Vec<String> = (0..np)
            .filter(|&p| a[p] > 0.0)
            .map(|p| {
                let cm = tectonics::rad_per_myr_to_cm_per_yr(math::sqrt(v2[p] / a[p]), radius);
                let mark = if ca[p] > 0.3 * a[p] { "*" } else { "" };
                format!("{cm:.1}{mark}")
            })
            .collect();
        s.sort();
        eprintln!("speeds t={t_s:.0}: {}", s.join(" "));
    }
    for t_f in [0.0, myr * 0.25, myr * 0.5, myr * 0.75, myr] {
        let w = h.frame_world(0, t_f).unwrap();
        save(&w, "plates", out.join(format!("plates_{t_f:.0}.png")));
        save(
            &w,
            "elevation",
            out.join(format!("frame_elev_{t_f:.0}.png")),
        );
    }
    let t = Instant::now();
    let st = h.state_at(0, myr * 0.5 + 3.0);
    eprintln!("state_at resume: {:.2?} (t={})", t.elapsed(), st.time_myr);
    let t = Instant::now();
    let fin = h.finish_terrain(0, myr, &cfg);
    eprintln!("finish terrain (standard): {:.2?}", t.elapsed());
    save(&fin, "elevation", out.join("finished_elevation.png"));
    save(&fin, "crust", out.join("finished_crust.png"));
}
