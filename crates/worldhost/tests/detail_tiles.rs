//! Detail-erosion map tiles: non-blocking first response, and a final tile that does not
//! depend on which tiles were requested before.

use std::time::Instant;

use worldcore::config::{Quality, WorldConfig};
use worldcore::math;
use worldcore::world::World;
use worldhost::state::{AppState, WorldMeta};
use worldhost::tiles::route;

fn world() -> World {
    worldcore::terrain::noise_world(&WorldConfig {
        quality: Quality::Draft,
        ..Default::default()
    })
}

fn peak(w: &World) -> (f64, f64) {
    let (i, _) = w
        .elevation
        .iter()
        .enumerate()
        .fold((0, f32::MIN), |a, (i, &e)| if e > a.1 { (i, e) } else { a });
    math::to_lat_lon(w.mesh.points[i])
}

fn tile_at(lat: f64, lon: f64, z: u8) -> (u32, u32) {
    let n = f64::from(1u32 << z);
    let x = ((lon + 180.0) / 360.0 * n).floor() as u32;
    let lr = lat.to_radians();
    let y =
        ((1.0 - math::ln(math::tan(lr) + 1.0 / math::cos(lr)) / math::PI) * 0.5 * n).floor() as u32;
    (x, y)
}

fn state() -> (AppState, String, (f64, f64)) {
    let st = AppState::default();
    let w = world();
    let pk = peak(&w);
    let id = st.insert_world(
        w,
        WorldMeta {
            project: None,
            branch: 0,
            time_myr: 0.0,
            finished: true,
        },
    );
    (st, id, pk)
}

fn path(id: &str, layer: &str, z: u8, (x, y): (u32, u32), detail: bool) -> String {
    format!(
        "/{id}/{layer}/{z}/{x}/{y}.png?detail={}&v=0",
        u8::from(detail)
    )
}

#[test]
fn detail_tile_is_request_order_independent() {
    let z = 8;
    // A: the tile alone.
    let (a, ida, (lat, lon)) = state();
    let t = tile_at(lat, lon, z);
    let plain = route(&a, &path(&ida, "dem-bathy", z, t, false)).unwrap();
    let t0 = Instant::now();
    let first = route(&a, &path(&ida, "dem-bathy", z, t, true)).unwrap();
    let first_ms = t0.elapsed().as_millis();
    // Nothing solved yet: the first response is the plain tile, served immediately.
    assert_eq!(first, plain);
    assert!(a.detail.status().pending > 0);
    let t1 = Instant::now();
    a.detail.drain();
    let solve_ms = t1.elapsed().as_millis();
    let da = route(&a, &path(&ida, "dem-bathy", z, t, true)).unwrap();
    assert_ne!(da, plain, "detail erosion should reshape a mountain tile");
    let st = a.detail.status();
    println!(
        "first tile {first_ms} ms; detail ready after {solve_ms} ms; {} patches, {:.1} MB",
        st.patches,
        st.bytes as f64 / 1048576.0
    );

    // B: neighbours (and another zoom) first, then the tile.
    let (b, idb, _) = state();
    for (dz, dx, dy) in [(0, 1, 0), (0, 0, 1), (-1, 0, 0), (0, -1, -1)] {
        let zz = (i32::from(z) + dz) as u8;
        let (x, y) = tile_at(lat, lon, zz);
        let tt = ((x as i32 + dx) as u32, (y as i32 + dy) as u32);
        route(&b, &path(&idb, "satellite", zz, tt, true)).unwrap();
        b.detail.drain();
    }
    route(&b, &path(&idb, "dem-bathy", z, t, true)).unwrap();
    b.detail.drain();
    let db = route(&b, &path(&idb, "dem-bathy", z, t, true)).unwrap();
    assert_eq!(da, db);
}

#[test]
fn plain_routes_ignore_query_and_coarse_zooms() {
    let (a, id, (lat, lon)) = state();
    let t = tile_at(lat, lon, 4);
    // Too coarse for detail: identical with and without, nothing queued.
    let p = route(&a, &path(&id, "elevation", 4, t, false)).unwrap();
    let d = route(&a, &path(&id, "elevation", 4, t, true)).unwrap();
    assert_eq!(p, d);
    assert_eq!(a.detail.status().pending, 0);
    let bare = route(&a, &format!("/{id}/elevation/4/{}/{}.png", t.0, t.1)).unwrap();
    assert_eq!(bare, p);
}

/// Latency report (run with `--ignored --nocapture`): time from the first request of a
/// deep-zoom tile until the background solver makes its final detailed version available.
#[test]
#[ignore]
fn detail_latency() {
    for z in [7u8, 8, 10] {
        let (a, id, (lat, lon)) = state();
        let t = tile_at(lat, lon, z);
        let p = path(&id, "elevation", z, t, true);
        let t0 = Instant::now();
        route(&a, &p).unwrap();
        let first = t0.elapsed().as_millis();
        let mut polls = Vec::new();
        loop {
            std::thread::sleep(std::time::Duration::from_millis(100));
            let bytes = route(&a, &p).unwrap();
            polls.push((t0.elapsed().as_millis(), bytes));
            let st = a.detail.status();
            if st.pending == 0 || t0.elapsed().as_secs() > 300 {
                break;
            }
        }
        a.detail.drain();
        let fin = route(&a, &p).unwrap();
        let ready = polls
            .iter()
            .find(|(_, b)| *b == fin)
            .map_or(t0.elapsed().as_millis(), |(ms, _)| *ms);
        let st = a.detail.status();
        println!(
            "z{z}: first response {first} ms, final detail tile after {ready} ms \
             ({} patches, {:.1} MB cached, last batch {} ms)",
            st.patches,
            st.bytes as f64 / 1048576.0,
            st.last_batch_ms
        );
    }
}
