//! Visual QA for tectonic history: runs a history, prints metrics/markers, and renders
//! frame plates/elevation plus a finished terrain at the end.
//! `cargo run -p terraforge-worldcore --release --example history_preview -- <out_dir> [seed] [myr]`

use std::time::Instant;

use worldcore::config::{Quality, WorldConfig};
use worldcore::history::History;
use worldcore::progress::Ctx;
use worldcore::render::{self, Layer};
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
    for f in h.frames(0).iter().step_by(10) {
        let m = &f.metrics;
        eprintln!(
            "t={:>5.0} land={:.2} cont={} largest={:.2} plates={} speed={:.1} orogen={:.0}km",
            m.time_myr,
            m.land_fraction,
            m.continent_count,
            m.largest_landmass_share,
            m.plate_count,
            m.mean_plate_speed_cm_yr,
            m.orogen_km
        );
    }
    for mk in h.markers(0).iter().take(25) {
        eprintln!("marker {:>5.0} {} {}", mk.time_myr, mk.kind, mk.label);
    }
    for t_f in [0.0, myr / 2.0, myr] {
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
