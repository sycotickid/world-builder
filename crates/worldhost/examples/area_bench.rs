//! Time, disk and memory of a large high-detail area, through the same calls as the app:
//! plan, generate, poll until ready (or `seconds` are over), reopen, export.
//!
//! `cargo run -p terraforge-worldhost --release --example area_bench -- <dir> <seed>
//! <width km> <height km> <level 0-3> <seconds> <out.png | ->`

use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::time::{Duration, Instant};

use worldcore::config::WorldConfig;
use worldcore::detail::GeoBox;
use worldcore::detail::cover::DetailCover;
use worldcore::math;
use worldhost::api;
use worldhost::detail::{RegionState, RegionStatus};
use worldhost::export::UiExportRequest;
use worldhost::patchcache::DirStore;
use worldhost::state::AppState;

fn memory() -> String {
    let status = std::fs::read_to_string("/proc/self/status").unwrap_or_default();
    status
        .lines()
        .filter(|l| l.starts_with("VmHWM") || l.starts_with("VmRSS"))
        .map(|l| l.split_whitespace().collect::<Vec<_>>().join(" "))
        .collect::<Vec<_>>()
        .join(", ")
}

/// The most rugged window of a size (`[west, south, east, north]`).
fn best_window(state: &AppState, id: &str, width: f64, height: f64) -> [f64; 4] {
    let world = state.get(id).expect("world");
    let started = Instant::now();
    let cover = DetailCover::new(&world);
    println!("cover map in {:.1?}", started.elapsed());
    let radius = world.radius_km();
    if width > 39_000.0 {
        return [-180.0, -89.9, 180.0, 89.9];
    }
    (0..world.mesh.len())
        .step_by(97)
        .map(|c| math::to_lat_lon(world.mesh.points[c]))
        .filter(|(lat, _)| lat.abs() < 55.0)
        .map(|(lat, lon)| {
            let dlat = height / radius * 90.0 / math::PI;
            let widest = (lat.abs() - dlat).max(0.0);
            let dlon = width / radius * 90.0 / math::PI / math::cos(widest.to_radians());
            let west = lon - dlon;
            let west = if west < -180.0 { west + 360.0 } else { west };
            let box_ = [
                west,
                (lat - dlat).max(-89.9),
                west + 2.0 * dlon,
                (lat + dlat).min(89.9),
            ];
            // Exports cannot cross the 180° meridian.
            let inside = box_[2] <= 180.0;
            let weight = cover.mean_weight(&GeoBox::from_bounds(box_));
            (if inside { weight } else { -1.0 }, box_)
        })
        .max_by(|a, b| a.0.total_cmp(&b.0))
        .expect("land")
        .1
}

fn region(state: &AppState) -> RegionStatus {
    state.detail.status().regions.last().expect("area").clone()
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [dir, seed, width, height, level, seconds, out] = &args[..] else {
        panic!("see the usage in the source");
    };
    let number = |s: &String| s.parse::<f64>().expect("a number");
    let config = WorldConfig {
        seed: seed.clone(),
        ..Default::default()
    };
    let open = || {
        let state = AppState::default();
        let store = DirStore::new(dir.into(), 1 << 30);
        state.detail.set_store(Some(Arc::new(store)));
        let info = api::try_create_project(&state, config.clone(), "bench".into()).expect("new");
        let project = state.project(&info.id).expect("project");
        let flag = AtomicBool::new(false);
        let end = api::history_target(&project, 0.0);
        api::run_branch(&project, 0, end, &|_, _, _| {}, &flag, &|| {}).expect("history");
        let world = api::finish_world(&state, &info.id, 0, end, None, &|_, _, _| {}, &flag)
            .expect("finished");
        (state, world.id)
    };
    let (state, id) = open();
    println!("world ready, {}", memory());
    let bounds = best_window(&state, &id, number(width), number(height));
    for _ in 0..2 {
        let started = Instant::now();
        let plan = api::detail_region_plan(&state, &id, bounds).expect("plan");
        println!(
            "plan in {:.1?}: {:.0} x {:.0} km at {bounds:.1?}, {:.1}% reshaped, suggested {} m",
            started.elapsed(),
            plan.width_km,
            plan.height_km,
            plan.benefit * 100.0,
            plan.res_m
        );
        for o in &plan.options {
            println!(
                "  {} m: {:?} patches, {:.0} s, {:.2} GB, {:?}",
                o.res_m,
                o.patches,
                o.estimate_seconds,
                o.bytes as f64 / 1e9,
                o.refused
            );
        }
    }
    let level = number(level) as usize;
    let started = Instant::now();
    let listed = state.detail.status().regions;
    if listed
        .iter()
        .all(|r| r.level != level || r.state == RegionState::Outdated)
    {
        api::detail_region_generate(&state, &id, bounds, Some(level)).expect("generate");
    }
    let mut next = 0.0;
    loop {
        std::thread::sleep(Duration::from_millis(500));
        let r = region(&state);
        let elapsed = started.elapsed().as_secs_f64();
        let done = r.state != RegionState::Queued && r.state != RegionState::Solving;
        if elapsed >= next || done {
            println!(
                "{elapsed:.0} s: {:?} {}/{}, {:.2} GB stored, {}",
                r.state,
                r.done,
                r.total,
                r.stored_bytes as f64 / 1e9,
                memory()
            );
            next = elapsed + 60.0;
        }
        if done {
            break;
        }
        if elapsed > number(seconds) {
            state.detail.pause_region(r.id);
            return;
        }
    }
    drop(state);
    let (state, id) = open();
    let r = region(&state);
    println!("reopened: {:?} {}/{}", r.state, r.done, r.total);
    if out == "-" {
        return;
    }
    let km_per_px = [2.5, 0.8, 0.25, 0.0625][level];
    let radius = state.get(&id).expect("world").radius_km();
    let km_per_degree = radius * math::PI / 180.0;
    let middle = math::cos((0.5 * (bounds[1] + bounds[3])).to_radians());
    let px = |degrees: f64, scale: f64| (degrees * km_per_degree * scale / km_per_px).ceil() as u32;
    let request: UiExportRequest = serde_json::from_value(serde_json::json!({
        "kind": "heightmapPng16",
        "projection": "equirectangular",
        "width": px(bounds[2] - bounds[0], middle),
        "height": px(bounds[3] - bounds[1], 1.0),
        "crop": bounds,
        "detailErosion": true,
        "outPath": out,
    }))
    .expect("request");
    println!("export {} x {} px", request.width, request.height);
    let started = Instant::now();
    let flag = Arc::new(AtomicBool::new(false));
    let made = worldhost::export::run_cancellable(&state, &id, &request, false, &|_, _| {}, &flag)
        .expect("exported");
    println!(
        "exported in {:.0?}: {:?}, {:.0} MB, {}, {} patches solved since reopening",
        started.elapsed(),
        made.detail,
        std::fs::metadata(out).map_or(0.0, |m| m.len() as f64 / 1e6),
        memory(),
        state.detail.status().solved
    );
}
