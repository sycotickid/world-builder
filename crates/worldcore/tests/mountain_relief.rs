//! The finished high ground is about as rugged from cell to cell as Earth's.
use worldcore::config::{Quality, WorldConfig};
use worldcore::history::History;
use worldcore::mesh::SphereMesh;
use worldcore::pipeline;
use worldcore::progress::Ctx;

/// Standard deviation (m) of cell heights around the smoothed surface where that stands above
/// 3 km: Earth averaged over the cells of the Draft mesh, without its ice sheets.
const EARTH_HIGHLAND_RELIEF_M: f64 = 266.0;

fn smoothed(mesh: &SphereMesh, elevation: &[f32]) -> Vec<f32> {
    let mut surface = elevation.to_vec();
    for _ in 0..2 {
        surface = (0..surface.len())
            .map(|cell| {
                let neighbors = mesh.neighbors(cell);
                let sum: f32 = neighbors.iter().map(|&other| surface[other as usize]).sum();
                0.5 * surface[cell] + 0.5 * sum / neighbors.len() as f32
            })
            .collect();
    }
    surface
}

#[test]
fn high_ground_is_as_rugged_as_earths() {
    let ctx = Ctx::silent();
    let mut departures = Vec::new();
    for seed in ["slate1", "slate2"] {
        let config = WorldConfig {
            seed: seed.into(),
            quality: Quality::Draft,
            ..Default::default()
        };
        let duration = config.timeline.duration_myr;
        let mut history = History::new(&config);
        history.run(0, duration, &ctx).unwrap();
        let mut world = history.finish_terrain(0, duration, &config);
        pipeline::finish(&mut world, &ctx).unwrap();
        let ice = &world.climate.as_ref().unwrap().ice_thickness;
        let surface = smoothed(&world.mesh, &world.elevation);
        for cell in 0..surface.len() {
            if surface[cell] >= 3000.0 && ice[cell] <= 0.0 {
                departures.push(f64::from(world.elevation[cell] - surface[cell]));
            }
        }
    }
    let cells = departures.len();
    assert!(cells > 100, "only {cells} cells above 3 km");
    let mean = departures.iter().sum::<f64>() / cells as f64;
    let squares: f64 = departures.iter().map(|d| (d - mean).powi(2)).sum();
    let relief = (squares / cells as f64).sqrt();
    let ratio = relief / EARTH_HIGHLAND_RELIEF_M;
    assert!(
        (0.6..1.25).contains(&ratio),
        "relief above 3 km is {relief:.0} m, {ratio:.2} times Earth's"
    );
}
