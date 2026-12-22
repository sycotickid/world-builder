//! Long-timeline QA: continental shape over billions of years.
//! `cargo run -p terraforge-worldcore --release --example longrun -- <out_dir> [seed] [myr] [every] [png_times,...]`
//! Prints shape metrics of the continental crust (and of land) every `every` Myr and saves
//! crust / elevation / plate frames at the listed times.

use std::time::Instant;

use worldcore::config::WorldConfig;
use worldcore::history::History;
use worldcore::progress::Ctx;
use worldcore::render::{self, Layer};
use worldcore::tectonics::shape;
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
    let myr: f64 = a.next().and_then(|s| s.parse().ok()).unwrap_or(3000.0);
    let every: f64 = a.next().and_then(|s| s.parse().ok()).unwrap_or(250.0);
    let pngs: Vec<f64> = a
        .next()
        .map(|s| s.split(',').filter_map(|x| x.parse().ok()).collect())
        .unwrap_or_default();
    std::fs::create_dir_all(&out).unwrap();
    let mut cfg = WorldConfig {
        seed: seed.clone(),
        ..Default::default()
    };
    cfg.timeline.duration_myr = myr;
    cfg.timeline.frame_interval_myr = 50.0;
    cfg.timeline.checkpoint_interval_myr = 1.0e9;
    let mut h = History::new(&cfg);
    println!("seed {seed}");
    println!(
        "{:>6} {:>5} {:>5} {:>4} {:>4} {:>5} {:>5} {:>5} {:>5} | {:>5} {:>4} {:>5} {:>5} | {:>3}",
        "t",
        "cont",
        "land",
        "frag",
        "maj",
        "big",
        "ipq",
        "core",
        "thin",
        "lipq",
        "lfr",
        "lcore",
        "lthin",
        "pl"
    );
    let t0 = Instant::now();
    let mut t = 0.0;
    let mut prev: Option<(f64, worldcore::tectonics::ledger::Ledger)> = None;
    loop {
        let st = &h.branches[0].head;
        let s = shape::shape_metrics(&h.mesh, &st.crust);
        let f = h.frames(0).last().map(|f| f.elevation.clone()).unwrap();
        let l = shape::shape_metrics_by(&h.mesh, |c| f[c] >= 0);
        println!(
            "{:>6.0} {:>5.3} {:>5.3} {:>4} {:>4} {:>5.2} {:>5.3} {:>5.3} {:>5.3} | {:>5.3} {:>4} {:>5.3} {:>5.3} | {:>3} depth {:.2} deep {:.3} ldepth {:.2} ldeep {:.3} fat {:.3} lfat {:.3}",
            st.time_myr,
            s.cont_frac,
            l.cont_frac,
            s.fragments,
            s.major,
            s.largest_share,
            s.ipq,
            s.core_frac,
            s.thin_frac,
            l.ipq,
            l.fragments,
            l.core_frac,
            l.thin_frac,
            st.alive_plates(),
            s.depth,
            s.deep_frac,
            l.depth,
            l.deep_frac,
            s.fatness,
            l.fatness
        );
        {
            // Continental components straddling plates: area off the majority plate.
            let (_, comps) = worldcore::graph::components(&h.mesh, |c| {
                worldcore::tectonics::is_cont(st.crust[c])
            });
            let mut strad = 0.0;
            for comp in comps {
                let mut m = std::collections::BTreeMap::new();
                let mut tot = 0.0;
                for &c in &comp {
                    *m.entry(st.plate[c as usize]).or_insert(0.0) += h.mesh.area[c as usize];
                    tot += h.mesh.area[c as usize];
                }
                let mx = m.values().cloned().fold(0.0, f64::max);
                strad += tot - mx;
            }
            let ca: f64 = (0..h.mesh.len())
                .filter(|&c| worldcore::tectonics::is_cont(st.crust[c]))
                .map(|c| h.mesh.area[c])
                .sum();
            println!("   dbg straddle {:.3}", strad / ca.max(1e-12));
            {
                // Continental crust column statistics.
                let (mut a, mut th, mut t40, mut oro, mut sf, mut sd, mut bl, mut ex) =
                    (0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0);
                for c in 0..h.mesh.len() {
                    if !worldcore::tectonics::is_cont(st.crust[c]) {
                        continue;
                    }
                    let w = h.mesh.area[c];
                    a += w;
                    th += f64::from(st.thick[c]) * w;
                    if st.thick[c] > 40.0 {
                        t40 += w;
                    }
                    if st.crust[c] == 2 || st.crust[c] == 3 {
                        oro += w;
                    }
                    sf += f64::from(st.surf[c] - st.sea_level) * w;
                    sd += f64::from(st.sed[c]) * w;
                    bl += f64::from(st.blanket.get(c).copied().unwrap_or(0.0)) * w;
                    ex += f64::from(st.exhum[c]) * w;
                }
                println!(
                    "   geo thick {:.2} gt40 {:.3} belt {:.3} surf {:.0} sed {:.0} blanket {:.3} exhum {:.0} sl {:.0}",
                    th / a,
                    t40 / a,
                    oro / a,
                    sf / a,
                    sd / a,
                    bl / a,
                    ex / a,
                    st.sea_level
                );
            }
            {
                // Excess thickness over the margin profile by crust type (km³ share of the
                // sphere area, i.e. mean km over continental area) and area share.
                let hops = worldcore::tectonics::sim::coast_hops(&h.mesh, &st.crust);
                let (mut ex, mut ar, mut tot) = ([0.0f64; 6], [0.0f64; 6], 0.0);
                for c in 0..h.mesh.len() {
                    if !worldcore::tectonics::is_cont(st.crust[c]) {
                        continue;
                    }
                    let k = st.crust[c] as usize;
                    let tgt = worldcore::tectonics::sim::margin_target(hops[c], k == 5, true);
                    let w = h.mesh.area[c];
                    ex[k] += f64::from(st.thick[c] - tgt) * w;
                    ar[k] += w;
                    tot += w;
                }
                let names = ["", "cont", "oro", "arc", "rift", "craton"];
                let parts: Vec<String> = (1..6)
                    .map(|k| format!("{} {:.2}km/{:.2}", names[k], ex[k] / tot, ar[k] / tot))
                    .collect();
                println!("   excess {}", parts.join(" "));
            }
            // Hypsometry of the frame (history mesh).
            let (mut la, mut le, mut hi, mut oa, mut od) = (0.0, 0.0, 0.0, 0.0, 0.0);
            for c in 0..h.mesh.len() {
                let a = h.mesh.area[c];
                let e = f64::from(f[c]);
                if e >= 0.0 {
                    la += a;
                    le += e * a;
                    if e >= 1000.0 {
                        hi += a;
                    }
                } else {
                    oa += a;
                    od += e * a;
                }
            }
            println!(
                "   hyp land_mean {:.0} ge1km {:.3} ocean_mean {:.0}",
                le / la.max(1e-12),
                hi / la.max(1e-12),
                od / oa.max(1e-12)
            );
        }
        {
            // Continental mass budget over the last interval (km³/Myr; denudation m/Myr).
            let b = worldcore::tectonics::ledger::Budget::of(&h.mesh, st);
            if let Some((t_prev, l_prev)) = prev {
                let r = worldcore::tectonics::ledger::Rates::between(
                    &l_prev,
                    &st.ledger,
                    st.time_myr - t_prev,
                    cfg.planet.radius_km(),
                );
                println!(
                    "   ledger rock {:.0} sed_dep {:.0} sed_ero {:.0} to_ocean {:.0} relax+ {:.0} relax- {:.0} buried {:.0} | den land {:.1} craton {:.1} active {:.0} | bare {:.3}",
                    r.rock_eroded,
                    r.sed_deposited,
                    r.sed_eroded,
                    r.sed_to_ocean,
                    r.relax_added,
                    r.relax_removed,
                    r.buried,
                    r.land_denudation,
                    r.craton_denudation,
                    r.active_denudation,
                    b.bare_frac
                );
                let names = worldcore::tectonics::ledger::STAGE_NAMES;
                let parts: Vec<String> = names
                    .iter()
                    .zip(r.stage.iter())
                    .map(|(n, v)| format!("{n} {:.2}", v * 1e-6))
                    .collect();
                let fluxes: Vec<String> = worldcore::tectonics::ledger::FLUX_NAMES
                    .iter()
                    .zip(r.flux.iter())
                    .map(|(n, v)| format!("{n} {:.2}", v * 1e-6))
                    .collect();
                println!(
                    "   stages km3/yr {} | net {:.2} | flux {} | flat {:.2}",
                    parts.join(" "),
                    r.stage.iter().sum::<f64>() * 1e-6,
                    fluxes.join(" "),
                    r.flat_share
                );
                let basins = worldcore::tectonics::sim::back_arc_basins(&h.mesh, st);
                println!(
                    "   trench retreat {:.2} velocity {:+.2} cm/yr extending {:.2} shortening {:.2} | back-arc basins {} ({} major, {} spreading) area {:.4} sr floor {:.3} km2/yr thinned {:.0} km3/Myr",
                    r.retreat_share,
                    r.trench_velocity_cm,
                    r.extending_share,
                    r.shortening_share,
                    basins.count,
                    basins.major,
                    basins.spreading,
                    basins.area,
                    r.backarc_floor,
                    r.backarc_thinned
                );
            }
            prev = Some((st.time_myr, st.ledger));
        }
        if pngs.iter().any(|&p| (p - st.time_myr).abs() < 1e-6)
            && let Some(w) = h.frame_world(0, st.time_myr)
        {
            let tt = st.time_myr;
            save(&w, "crust", out.join(format!("{seed}_crust_{tt:05.0}.png")));
            save(
                &w,
                "elevation",
                out.join(format!("{seed}_elev_{tt:05.0}.png")),
            );
            save(
                &w,
                "plates",
                out.join(format!("{seed}_plates_{tt:05.0}.png")),
            );
        }
        if t + 1e-9 >= myr {
            break;
        }
        t = (t + every).min(myr);
        h.run(0, t, &Ctx::silent()).unwrap();
        // Keep memory flat on very long runs.
        let b = &mut h.branches[0];
        if b.frames.len() > 4 {
            let keep = b.frames.split_off(b.frames.len() - 2);
            b.frames = keep;
        }
    }
    let mut counts = std::collections::BTreeMap::new();
    for e in h.events(0) {
        *counts.entry(format!("{:?}", e.kind)).or_insert(0) += 1;
    }
    println!("events: {counts:?}");
    println!("elapsed {:.1?}", t0.elapsed());
}
