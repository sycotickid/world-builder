//! Long-run continental compactness, attributed to the simulation stage that changes it.
//! `cargo run -p terraforge-worldcore --release --example compactness_trace -- [seeds,...] [myr] [every]`
//! Prints, per seed and every `every` Myr, the shape metrics of the continental crust and the
//! change of `core_frac` (share of continental area whose two-ring is continental) that each
//! stage of the step made over the interval, with the continental cells each stage added and
//! removed, split by whether they were core or edge crust.

use worldcore::config::WorldConfig;
use worldcore::history::History;
use worldcore::mesh::SphereMesh;
use worldcore::tectonics::is_cont;
use worldcore::tectonics::shape;
use worldcore::tectonics::sim::{SimParams, SimState, StepStage};

const STAGES: [StepStage; 5] = [
    StepStage::Advect,
    StepStage::Interact,
    StepStage::Regularize,
    StepStage::Surface,
    StepStage::PlateEvents,
];

const CRATON: u8 = worldcore::tectonics::CrustType::Craton as u8;

struct Rings(Vec<Vec<u32>>);

impl Rings {
    fn new(mesh: &SphereMesh) -> Self {
        Self(
            (0..mesh.len())
                .map(|cell| {
                    let mut ring = Vec::with_capacity(24);
                    for &first in mesh.neighbors(cell) {
                        ring.push(first);
                        ring.extend_from_slice(mesh.neighbors(first as usize));
                    }
                    ring.sort_unstable();
                    ring.dedup();
                    ring.retain(|&other| other as usize != cell);
                    ring
                })
                .collect(),
        )
    }

    fn core(&self, crust: &[u8]) -> Vec<bool> {
        (0..crust.len())
            .map(|cell| {
                is_cont(crust[cell]) && self.0[cell].iter().all(|&o| is_cont(crust[o as usize]))
            })
            .collect()
    }
}

#[derive(Default, Clone, Copy)]
struct Tally {
    core_change: f64,
    added: f64,
    removed_core: f64,
    removed_edge: f64,
    lost_boundary: f64,
    lost_interior: f64,
    gained_boundary: f64,
    gained_interior: f64,
    lost_by_kind: [f64; 4],
    craton_lost: f64,
    added_off_margin: f64,
}

impl Tally {
    fn add(&mut self, other: &Tally) {
        self.core_change += other.core_change;
        self.added += other.added;
        self.removed_core += other.removed_core;
        self.removed_edge += other.removed_edge;
        self.lost_boundary += other.lost_boundary;
        self.lost_interior += other.lost_interior;
        self.gained_boundary += other.gained_boundary;
        self.gained_interior += other.gained_interior;
        self.craton_lost += other.craton_lost;
        self.added_off_margin += other.added_off_margin;
        for (mine, theirs) in self.lost_by_kind.iter_mut().zip(other.lost_by_kind) {
            *mine += theirs;
        }
    }
}

/// 0: the continent straddles a convergent boundary (collision), 1: a divergent one
/// (rift), 2: a transform or unclassified one, 3: the other plate carries no continent nearby.
fn boundary_kind(rings: &Rings, state: &SimState, cell: usize) -> usize {
    let plate = state.plate[cell];
    let mut kind = 3;
    for &other in &rings.0[cell] {
        let other = other as usize;
        if state.plate[other] == plate || !is_cont(state.crust[other]) {
            continue;
        }
        let rank = |value: u8| match value {
            1 | 4 => 0,
            2 => 1,
            _ => 2,
        };
        kind = kind
            .min(rank(state.boundary[other]))
            .min(rank(state.boundary[cell]));
    }
    kind
}

/// Edge (non-core) continental area by crust type, and how the continental area and its edge
/// split between fragments by size.
fn print_composition(mesh: &SphereMesh, rings: &Rings, state: &SimState) {
    let core = rings.core(&state.crust);
    let total_area: f64 = mesh.area.iter().sum();
    let cells = |value: f64| value / total_area * mesh.len() as f64;
    let mut edge_by_type = [0.0; 6];
    let mut all_by_type = [0.0; 6];
    for cell in 0..mesh.len() {
        let crust = state.crust[cell] as usize;
        if !is_cont(state.crust[cell]) {
            continue;
        }
        all_by_type[crust] += mesh.area[cell];
        if !core[cell] {
            edge_by_type[crust] += mesh.area[cell];
        }
    }
    let (_, components) = worldcore::graph::components(mesh, |c| is_cont(state.crust[c]));
    let continental: f64 = all_by_type.iter().sum();
    let mut sizes = [(0.0, 0.0); 3];
    for component in &components {
        let area: f64 = component.iter().map(|&c| mesh.area[c as usize]).sum();
        let edge: f64 = component
            .iter()
            .filter(|&&c| !core[c as usize])
            .map(|&c| mesh.area[c as usize])
            .sum();
        let share = area / continental;
        let bin = if share >= 0.2 {
            0
        } else if share >= 0.02 {
            1
        } else {
            2
        };
        sizes[bin].0 += area;
        sizes[bin].1 += edge;
    }
    let names = ["", "cont", "oro", "arc", "rift", "craton"];
    let types: Vec<String> = (1..6)
        .map(|k| {
            format!(
                "{} {:.0}/{:.0}",
                names[k],
                cells(edge_by_type[k]),
                cells(all_by_type[k])
            )
        })
        .collect();
    println!(
        "      edge/all {} | big {:.0}/{:.0} mid {:.0}/{:.0} small {:.0}/{:.0}",
        types.join(" "),
        cells(sizes[0].1),
        cells(sizes[0].0),
        cells(sizes[1].1),
        cells(sizes[1].0),
        cells(sizes[2].1),
        cells(sizes[2].0)
    );
}

/// Earth's continental shape on the history mesh: the ETOPO1 fixture with the continental
/// crust taken as everything above a depth contour (shelf break, upper and lower slope).
fn print_earth() {
    let config = WorldConfig::default();
    let history = History::new(&config);
    let mesh = &history.mesh;
    let bytes = std::fs::read(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/fixtures/earth_etopo1_0p5deg.i16"
    ))
    .expect("ETOPO1 fixture");
    let dem = worldcore::scorecard::parse_dem(&bytes);
    let elevation: Vec<f64> = mesh
        .points
        .iter()
        .map(|&point| {
            let (lat, lon) = worldcore::math::to_lat_lon(point);
            worldcore::scorecard::dem_bilinear(&dem, lat, lon)
        })
        .collect();
    for contour in [0.0, -200.0, -1000.0, -2000.0] {
        let metrics = shape::shape_metrics_by(mesh, |c| elevation[c] >= contour);
        println!(
            "earth above {contour:>6.0} m: core {:.3} thin {:.3} fat {:.3} frag {} cont {:.3} largest {:.2}",
            metrics.core_frac,
            metrics.thin_frac,
            metrics.fatness,
            metrics.fragments,
            metrics.cont_frac,
            metrics.largest_share
        );
    }
}

fn describe(tally: &Tally, cells: &dyn Fn(f64) -> f64) -> String {
    format!(
        "{:+.3} [+{:.0} -{:.0}c -{:.0}e core -{:.0}b -{:.0}i +{:.0}b +{:.0}i bk {:.0}/{:.0}/{:.0}/{:.0} craton -{:.0} offmargin +{:.0}]",
        tally.core_change,
        cells(tally.added),
        cells(tally.removed_core),
        cells(tally.removed_edge),
        cells(tally.lost_boundary),
        cells(tally.lost_interior),
        cells(tally.gained_boundary),
        cells(tally.gained_interior),
        cells(tally.lost_by_kind[0]),
        cells(tally.lost_by_kind[1]),
        cells(tally.lost_by_kind[2]),
        cells(tally.lost_by_kind[3]),
        cells(tally.craton_lost),
        cells(tally.added_off_margin)
    )
}

fn main() {
    let mut arguments = std::env::args().skip(1);
    let seeds: Vec<String> = arguments
        .next()
        .unwrap_or_else(|| "terraforge,alpha,kepler,beta,gamma,delta,omega,zeta".into())
        .split(',')
        .map(str::to_owned)
        .collect();
    let duration: f64 = arguments
        .next()
        .and_then(|value| value.parse().ok())
        .unwrap_or(3000.0);
    let every: f64 = arguments
        .next()
        .and_then(|value| value.parse().ok())
        .unwrap_or(100.0);
    for seed in &seeds {
        if seed == "earth" {
            print_earth();
            continue;
        }
        let mut config = WorldConfig {
            seed: seed.clone(),
            ..Default::default()
        };
        config.timeline.duration_myr = duration;
        let history = History::new(&config);
        let mesh = &history.mesh;
        let rings = Rings::new(mesh);
        let params = SimParams::from_config(&config);
        let key = history.branches[0].key;
        let mut state: SimState = history.branches[0].head.clone();
        let area = |mask: &dyn Fn(usize) -> bool| -> f64 {
            (0..mesh.len())
                .filter(|&c| mask(c))
                .map(|c| mesh.area[c])
                .sum()
        };
        let core_frac = |crust: &[u8], core: &[bool]| {
            area(&|c| core[c]) / area(&|c| is_cont(crust[c])).max(1e-12)
        };
        let total_area: f64 = mesh.area.iter().sum();
        let cells = |value: f64| value / total_area * mesh.len() as f64;
        let mut tallies = [Tally::default(); 5];
        let mut totals = [Tally::default(); 5];
        println!("seed {seed}");
        println!(
            "{:>5} {:>5} {:>5} {:>5} {:>4} {:>5} | core change per stage (advect interact regularize surface events)",
            "t", "core", "thin", "fat", "frag", "cont"
        );
        let mut time = 0.0;
        while time <= duration + 1e-9 {
            while state.time_myr + 1e-9 < time {
                let mut crust = state.crust.clone();
                let mut core = rings.core(&crust);
                let mut fraction = core_frac(&crust, &core);
                state.step_observed(mesh, &params, key, |stage, after| {
                    let index = STAGES.iter().position(|&s| s == stage).unwrap();
                    let new_core = rings.core(&after.crust);
                    let new_fraction = core_frac(&after.crust, &new_core);
                    let tally = &mut tallies[index];
                    tally.core_change += new_fraction - fraction;
                    for cell in 0..mesh.len() {
                        if core[cell] != new_core[cell] {
                            let plate = after.plate[cell];
                            let boundary = rings.0[cell]
                                .iter()
                                .any(|&other| after.plate[other as usize] != plate);
                            let slot = match (core[cell], boundary) {
                                (true, true) => &mut tally.lost_boundary,
                                (true, false) => &mut tally.lost_interior,
                                (false, true) => &mut tally.gained_boundary,
                                (false, false) => &mut tally.gained_interior,
                            };
                            *slot += mesh.area[cell];
                            if core[cell] && boundary {
                                tally.lost_by_kind[boundary_kind(&rings, after, cell)] +=
                                    mesh.area[cell];
                            }
                        }
                        if crust[cell] == CRATON && after.crust[cell] != CRATON {
                            tally.craton_lost += mesh.area[cell];
                        }
                        let was = is_cont(crust[cell]);
                        let is = is_cont(after.crust[cell]);
                        if is && !was {
                            tally.added += mesh.area[cell];
                            let near_margin = rings.0[cell]
                                .iter()
                                .any(|&other| matches!(after.boundary[other as usize], 1 | 4));
                            if !near_margin {
                                tally.added_off_margin += mesh.area[cell];
                            }
                        } else if was && !is {
                            if core[cell] {
                                tally.removed_core += mesh.area[cell];
                            } else {
                                tally.removed_edge += mesh.area[cell];
                            }
                        }
                    }
                    crust.clone_from(&after.crust);
                    core = new_core;
                    fraction = new_fraction;
                });
            }
            let metrics = shape::shape_metrics(mesh, &state.crust);
            let parts: Vec<String> = tallies.iter().map(|t| describe(t, &cells)).collect();
            let continental_cells = (0..mesh.len()).filter(|&c| is_cont(state.crust[c]));
            let on_boundary = continental_cells
                .filter(|&c| {
                    mesh.neighbors(c)
                        .iter()
                        .any(|&o| state.plate[o as usize] != state.plate[c])
                })
                .count();
            println!(
                "{:>5.0} {:>5.3} {:>5.3} {:>5.3} {:>4} {:>5.3} pl {:>2} cb {:>4} | {}",
                state.time_myr,
                metrics.core_frac,
                metrics.thin_frac,
                metrics.fatness,
                metrics.fragments,
                metrics.cont_frac,
                state.alive_plates(),
                on_boundary,
                parts.join(" ")
            );
            print_composition(mesh, &rings, &state);
            for (total, tally) in totals.iter_mut().zip(&tallies) {
                total.add(tally);
            }
            tallies = [Tally::default(); 5];
            time += every;
        }
        let parts: Vec<String> = totals.iter().map(|t| describe(t, &cells)).collect();
        println!("total {seed} | {}", parts.join(" "));
    }
}
