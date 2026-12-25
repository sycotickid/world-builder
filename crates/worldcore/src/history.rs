//! Tectonic history: frames, checkpoints, metrics, markers and branching (SPEC §6.3).
//!
//! History runs on the Draft mesh. Frames are lightweight snapshots for scrubbing;
//! checkpoints are exact `SimState` clones, so any time can be reproduced bit-for-bit by
//! re-simulating forward from the nearest earlier checkpoint.

use std::sync::{Arc, Mutex, Weak};

use serde::Serialize;

use crate::config::{Quality, WorldConfig};
use crate::graph;
use crate::math;
use crate::mesh::{self, SphereMesh};
use crate::progress::{Ctx, StageResult};
use crate::rng::Key;
use crate::sealevel;
use crate::tectonics::sim::{EventKind, SimParams, SimState, TectonicEvent};
use crate::tectonics::{self, CrustType, Geology, init};
use crate::world::World;

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Metrics {
    pub time_myr: f64,
    pub land_fraction: f64,
    pub continent_count: u32,
    pub largest_landmass_share: f64,
    pub orogen_km: f64,
    pub mean_plate_speed_cm_yr: f64,
    pub plate_count: u32,
    pub co2_ppm: f64,
    pub est_global_temp_c: f64,
}

#[derive(Clone, Debug)]
pub struct Frame {
    pub time_myr: f64,
    pub plate: Vec<u16>,
    pub crust: Vec<u8>,
    /// m relative to sea level.
    pub elevation: Vec<i16>,
    /// Myr, saturating.
    pub age: Vec<u16>,
    /// km.
    pub thick: Vec<u8>,
    pub boundary: Vec<u8>,
    /// Euler vector of every plate id (rad/Myr), for the scorecard's plate-speed diagnostics.
    pub plate_w: Vec<crate::math::Vec3>,
    pub metrics: Metrics,
    /// Continental mass budget at this frame (diagnostic).
    pub budget: tectonics::ledger::Budget,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Marker {
    pub time_myr: f64,
    pub kind: &'static str,
    pub label: String,
    pub lat: Option<f64>,
    pub lon: Option<f64>,
}

#[derive(Clone, Debug)]
pub struct Branch {
    pub id: u32,
    pub name: String,
    pub parent: Option<u32>,
    pub fork_myr: f64,
    pub key: Key,
    pub config: WorldConfig,
    pub frames: Vec<Frame>,
    pub checkpoints: Vec<SimState>,
    /// State at the end of the simulated range.
    pub head: SimState,
}

impl Branch {
    pub fn end_myr(&self) -> f64 {
        self.head.time_myr
    }
}

pub struct History {
    pub mesh: Arc<SphereMesh>,
    pub branches: Vec<Branch>,
    /// Phase F meshes already built, by (seed, quality). Weak: a mesh is reused only while
    /// a finished world still holds it, so the cache itself costs no memory. The mesh is a
    /// pure function of seed and quality, so reuse is bit-identical (Ultra: ~7 s saved per
    /// re-finish).
    fine_meshes: Mutex<Vec<(String, Quality, Weak<SphereMesh>)>>,
}

/// History always runs at Draft resolution (SPEC §13 mitigation); Phase F upsamples.
pub fn history_mesh(config: &WorldConfig) -> SphereMesh {
    let key = Key::from_seed(&config.seed).derive("history-mesh");
    SphereMesh::build(mesh::cells_for_quality(Quality::Draft), key, 0.5, 1)
}

impl History {
    pub fn new(config: &WorldConfig) -> Self {
        let mesh = Arc::new(history_mesh(config));
        let root = Key::from_seed(&config.seed);
        let mut state = init::initial_state(config, &mesh, root.derive("tectonics-init"));
        let mut b = Branch {
            id: 0,
            name: "main".into(),
            parent: None,
            fork_myr: 0.0,
            key: root.derive("tectonics"),
            config: config.clone(),
            frames: Vec::new(),
            checkpoints: vec![checkpoint(&mut state)],
            head: state,
        };
        let f = make_frame(&mesh, &b.head, &b.config);
        b.frames.push(f);
        Self {
            mesh,
            branches: vec![b],
            fine_meshes: Mutex::new(Vec::new()),
        }
    }

    pub fn branch(&self, id: u32) -> Option<&Branch> {
        self.branches.iter().find(|b| b.id == id)
    }

    fn branch_mut(&mut self, id: u32) -> &mut Branch {
        self.branches
            .iter_mut()
            .find(|b| b.id == id)
            .expect("unknown branch")
    }

    /// Simulates `branch` forward until `until_myr`, recording frames and checkpoints.
    pub fn run(&mut self, branch: u32, until_myr: f64, ctx: &Ctx) -> StageResult<()> {
        let mesh = self.mesh.clone();
        let b = self.branch_mut(branch);
        let params = SimParams::from_config(&b.config);
        let fi = b.config.timeline.frame_interval_myr.max(params.dt);
        let ci = b.config.timeline.checkpoint_interval_myr.max(params.dt);
        let start = b.head.time_myr;
        let span = (until_myr - start).max(1e-9);
        while b.head.time_myr + 1e-9 < until_myr {
            ctx.check()?;
            let before = b.head.time_myr;
            b.head.step(&mesh, &params, b.key);
            let now = b.head.time_myr;
            let crossed = |iv: f64| (now / iv + 1e-9).floor() > (before / iv + 1e-9).floor();
            if crossed(fi) || now + 1e-9 >= until_myr {
                let f = make_frame(&mesh, &b.head, &b.config);
                b.frames.push(f);
            }
            if crossed(ci) {
                b.checkpoints.push(checkpoint(&mut b.head));
                thin_checkpoints(&mut b.checkpoints);
            }
            ctx.report("tectonics", (now - start) / span);
        }
        Ok(())
    }

    /// Creates a new branch starting at `t_myr` on `from`, with its own config (e.g. a
    /// patched mantle heat). Returns the new branch id.
    pub fn fork(&mut self, from: u32, t_myr: f64, config: WorldConfig, name: String) -> u32 {
        let mut state = self.state_at(from, t_myr);
        let parent = self.branch(from).expect("unknown branch");
        let fork_index = self
            .branches
            .iter()
            .filter(|b| b.parent == Some(from))
            .count() as u64;
        let key = parent
            .key
            .child(((state.step) << 16) ^ fork_index ^ 0xF0_4C);
        let id = self.branches.iter().map(|b| b.id).max().unwrap_or(0) + 1;
        let mut b = Branch {
            id,
            name,
            parent: Some(from),
            fork_myr: state.time_myr,
            key,
            config,
            frames: Vec::new(),
            checkpoints: vec![checkpoint(&mut state)],
            head: state,
        };
        let f = make_frame(&self.mesh, &b.head, &b.config);
        b.frames.push(f);
        self.branches.push(b);
        id
    }

    /// Exact simulation state at (or just after) `t_myr`, re-simulated from the nearest
    /// earlier checkpoint. Times before a fork resolve through the parent branch.
    pub fn state_at(&self, branch: u32, t_myr: f64) -> SimState {
        let b = self.branch(branch).expect("unknown branch");
        if t_myr < b.fork_myr - 1e-9
            && let Some(p) = b.parent
        {
            return self.state_at(p, t_myr);
        }
        let t = t_myr.min(b.end_myr());
        let cp = b
            .checkpoints
            .iter()
            .rev()
            .find(|c| c.time_myr <= t + 1e-9)
            .unwrap_or(&b.checkpoints[0]);
        let mut st = cp.clone();
        // Checkpoints leave the event log out (copying it every 25 Myr grew quadratically);
        // the branch head holds every event up to its time.
        st.events = b
            .head
            .events
            .iter()
            .filter(|e| e.time_myr <= cp.time_myr + 1e-9)
            .cloned()
            .collect();
        let params = SimParams::from_config(&b.config);
        while st.time_myr + 1e-9 < t {
            st.step(&self.mesh, &params, b.key);
        }
        st
    }

    /// Frames of a branch including inherited parent frames before the fork.
    pub fn frames(&self, branch: u32) -> Vec<&Frame> {
        let b = self.branch(branch).expect("unknown branch");
        let mut out = match b.parent {
            Some(p) => self
                .frames(p)
                .into_iter()
                .filter(|f| f.time_myr < b.fork_myr - 1e-9)
                .collect(),
            None => Vec::new(),
        };
        out.extend(b.frames.iter());
        out
    }

    /// Nearest frame at or before `t_myr`.
    pub fn frame_at(&self, branch: u32, t_myr: f64) -> Option<&Frame> {
        let frames = self.frames(branch);
        frames
            .iter()
            .rev()
            .find(|f| f.time_myr <= t_myr + 1e-9)
            .or(frames.first())
            .copied()
    }

    pub fn events(&self, branch: u32) -> Vec<TectonicEvent> {
        self.branch(branch)
            .map(|b| b.head.events.clone())
            .unwrap_or_default()
    }

    /// Auto markers (SPEC §6.3): supercontinent, max dispersal, snowball risk, rifts, collisions.
    pub fn markers(&self, branch: u32) -> Vec<Marker> {
        let frames = self.frames(branch);
        let mut out = Vec::new();
        let mut in_super = false;
        for (i, f) in frames.iter().enumerate() {
            let m = &f.metrics;
            let sup = m.largest_landmass_share > 0.75 && m.land_fraction > 0.05;
            if sup && !in_super {
                out.push(Marker {
                    time_myr: f.time_myr,
                    kind: "supercontinent",
                    label: format!(
                        "Supercontinent ({:.0}% of land)",
                        m.largest_landmass_share * 100.0
                    ),
                    lat: None,
                    lon: None,
                });
            }
            in_super = sup;
            if i > 0 && i + 1 < frames.len() {
                let (a, c) = (
                    frames[i - 1].metrics.continent_count,
                    frames[i + 1].metrics.continent_count,
                );
                if m.continent_count >= 4 && m.continent_count > a && m.continent_count >= c {
                    out.push(Marker {
                        time_myr: f.time_myr,
                        kind: "dispersal",
                        label: format!("Max dispersal ({} continents)", m.continent_count),
                        lat: None,
                        lon: None,
                    });
                }
            }
            if m.est_global_temp_c < -5.0 {
                out.push(Marker {
                    time_myr: f.time_myr,
                    kind: "snowball",
                    label: "Snowball risk".into(),
                    lat: None,
                    lon: None,
                });
            }
        }
        for e in self.events(branch) {
            let (kind, label) = match e.kind {
                EventKind::Rift => ("rift", "Continental rift"),
                EventKind::Collision | EventKind::Suture => ("collision", "Continental collision"),
                EventKind::Reorganisation => ("reorganisation", "Plate reorganisation"),
                EventKind::SubductionStart { at_margin: true } => {
                    ("subduction", "Subduction begins")
                }
                EventKind::LargeIgneousProvince => ("lip", "Large igneous province"),
                // Recorded in `events` but too frequent for the timeline.
                EventKind::Microplate | EventKind::SubductionStart { at_margin: false } => continue,
            };
            out.push(Marker {
                time_myr: e.time_myr,
                kind,
                label: label.into(),
                lat: Some(e.lat),
                lon: Some(e.lon),
            });
        }
        out.sort_by(|a, b| a.time_myr.total_cmp(&b.time_myr));
        out
    }

    /// A renderable coarse world for a frame (plates, crust, elevation).
    pub fn frame_world(&self, branch: u32, t_myr: f64) -> Option<World> {
        let b = self.branch(branch)?;
        let f = self.frame_at(branch, t_myr)?;
        let mut w = World::new(
            b.config.clone(),
            self.mesh.clone(),
            f.elevation.iter().map(|&e| f32::from(e)).collect(),
        );
        w.time_myr = f.time_myr;
        w.geology = Some(Geology {
            plate: f.plate.clone(),
            crust: f.crust.clone(),
            crust_age: f.age.iter().map(|&a| f32::from(a)).collect(),
            thickness: f.thick.iter().map(|&t| f32::from(t)).collect(),
            boundary: f.boundary.clone(),
            uplift: vec![0.0; f.plate.len()],
            stress_dir: vec![[0.0; 3]; f.plate.len()],
            plates: Vec::new(),
            hotspots: Vec::new(),
            ..Default::default()
        });
        Some(w)
    }

    /// The Phase F mesh for `config` (seed, quality), shared with any live world using it.
    /// Built outside the lock (a rayon job must not block on a lock held across a parallel
    /// build); racing callers build identical meshes.
    fn fine_mesh(&self, config: &WorldConfig) -> Arc<SphereMesh> {
        let find = |cache: &mut Vec<(String, Quality, Weak<SphereMesh>)>| {
            cache.retain(|(_, _, w)| w.strong_count() > 0);
            cache
                .iter()
                .find(|(seed, q, _)| *seed == config.seed && *q == config.quality)
                .and_then(|(_, _, w)| w.upgrade())
        };
        if let Some(m) = find(&mut self.fine_meshes.lock().expect("lock")) {
            return m;
        }
        let m = Arc::new(crate::terrain::build_mesh(config));
        let mut cache = self.fine_meshes.lock().expect("lock");
        if let Some(existing) = find(&mut cache) {
            return existing;
        }
        cache.push((config.seed.clone(), config.quality, Arc::downgrade(&m)));
        m
    }

    /// Phase F, tectonic part: exact state at `t_myr` upsampled to the config quality with
    /// terrain synthesis. Later stages (climate, hydrology, …) run on the returned world.
    pub fn finish_terrain(&self, branch: u32, t_myr: f64, config: &WorldConfig) -> World {
        let st = self.state_at(branch, t_myr);
        let fine = if config.quality == Quality::Draft {
            self.mesh.clone()
        } else {
            self.fine_mesh(config)
        };
        let mut geology =
            tectonics::upsample::upsample(&self.mesh, &st, &fine, config.planet.radius_km());
        // The tectonic carbon cycle's CO₂ at this time drives the finished climate.
        if config.atmosphere.co2_evolution == crate::config::Co2Evolution::Tectonic {
            geology.co2_ppm = Some(st.co2_ppm);
        }
        let elevation = crate::terrain::synthesize(config, &fine, &geology);
        let mut w = World::new(config.clone(), fine, elevation);
        w.time_myr = st.time_myr;
        w.geology = Some(geology);
        w
    }
}

/// Most checkpoints a branch keeps. Beyond it the older half is thinned to every other
/// one (a 4 Gyr run keeps ≈ 64 states instead of 160; resuming re-simulates a little
/// further). Results do not depend on which checkpoints exist.
const MAX_CHECKPOINTS: usize = 64;

/// A checkpoint of `st` without its event log (the branch head keeps the log).
fn checkpoint(st: &mut SimState) -> SimState {
    let events = std::mem::take(&mut st.events);
    let cp = st.clone();
    st.events = events;
    cp
}

fn thin_checkpoints(cps: &mut Vec<SimState>) {
    if cps.len() <= MAX_CHECKPOINTS {
        return;
    }
    let keep_from = cps.len() - MAX_CHECKPOINTS / 4;
    let mut i = 0;
    cps.retain(|_| {
        let k = i == 0 || i % 2 == 0 || i >= keep_from;
        i += 1;
        k
    });
}

/// Elevation of a sim state on its mesh above its own sea level (the configured ocean
/// fraction when the state has no simulated surface).
pub fn state_elevation(mesh: &SphereMesh, st: &SimState, config: &WorldConfig) -> Vec<f32> {
    let raw = st.raw_elevation(config.planet.g_rel());
    let sl = if st.surf.len() == raw.len() {
        st.sea_level
    } else {
        sealevel::solve(&raw, &mesh.area, config.planet.ocean_fraction)
    };
    raw.into_iter().map(|e| e - sl).collect()
}

fn make_frame(mesh: &SphereMesh, st: &SimState, config: &WorldConfig) -> Frame {
    let elev = state_elevation(mesh, st, config);
    let metrics = compute_metrics(mesh, st, &elev, config);
    Frame {
        time_myr: st.time_myr,
        plate: st.plate.clone(),
        crust: st.crust.clone(),
        elevation: elev
            .iter()
            .map(|&e| e.clamp(-32000.0, 32000.0).round() as i16)
            .collect(),
        age: st
            .age
            .iter()
            .map(|&a| a.clamp(0.0, 65535.0) as u16)
            .collect(),
        thick: st
            .thick
            .iter()
            .map(|&t| t.clamp(0.0, 255.0).round() as u8)
            .collect(),
        boundary: st.boundary.clone(),
        plate_w: st.plates.iter().map(|p| p.w).collect(),
        metrics,
        budget: tectonics::ledger::Budget::of(mesh, st),
    }
}

fn compute_metrics(
    mesh: &SphereMesh,
    st: &SimState,
    elev: &[f32],
    config: &WorldConfig,
) -> Metrics {
    let total: f64 = mesh.area.iter().sum();
    let land_area: f64 = (0..mesh.len())
        .filter(|&c| elev[c] >= 0.0)
        .map(|c| mesh.area[c])
        .sum();
    let (_, comps) = graph::components(mesh, |c| elev[c] >= 0.0);
    let areas: Vec<f64> = comps
        .iter()
        .map(|cs| cs.iter().map(|&c| mesh.area[c as usize]).sum())
        .collect();
    let continent_min = 0.004 * total;
    let continents = areas.iter().filter(|&&a| a >= continent_min).count() as u32;
    let largest = areas.iter().copied().fold(0.0, f64::max);
    let orogen_cells = st
        .crust
        .iter()
        .filter(|&&c| c == CrustType::Orogen as u8)
        .count();
    let radius = config.planet.radius_km();
    let mut speed = 0.0;
    for c in 0..mesh.len() {
        let v = st.plates[st.plate[c] as usize].velocity(mesh.points[c]);
        speed += math::len(v) * mesh.area[c];
    }
    let mean_speed = tectonics::rad_per_myr_to_cm_per_yr(speed / total, radius);
    Metrics {
        time_myr: st.time_myr,
        land_fraction: land_area / total,
        continent_count: continents,
        largest_landmass_share: if land_area > 0.0 {
            largest / land_area
        } else {
            0.0
        },
        orogen_km: orogen_cells as f64 * mesh.spacing * radius,
        mean_plate_speed_cm_yr: mean_speed,
        plate_count: st.alive_plates() as u32,
        co2_ppm: st.co2_ppm,
        est_global_temp_c: if config.atmosphere.co2_evolution
            == crate::config::Co2Evolution::Tectonic
        {
            st.global_temp_c
        } else {
            tectonics::carbon::temp_proxy_c(st.co2_ppm)
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::{ContinentSeed, Drift};

    fn cfg() -> WorldConfig {
        WorldConfig {
            seed: "history-test".into(),
            quality: Quality::Draft,
            ..Default::default()
        }
    }

    #[test]
    fn resume_from_checkpoint_is_exact() {
        let c = cfg();
        let mut h = History::new(&c);
        h.run(0, 80.0, &Ctx::silent()).unwrap();
        let resumed = h.state_at(0, 54.0);
        // Re-simulate from scratch to the same time and compare bit-for-bit.
        let fresh = History::new(&c);
        let direct = fresh.state_at(0, 0.0);
        let mut st = direct;
        let params = SimParams::from_config(&c);
        while st.time_myr + 1e-9 < 54.0 {
            st.step(&fresh.mesh, &params, fresh.branches[0].key);
        }
        assert_eq!(resumed, st);
    }

    #[test]
    fn history_is_deterministic_and_forks_diverge() {
        let c = cfg();
        let mut a = History::new(&c);
        let mut b = History::new(&c);
        a.run(0, 60.0, &Ctx::silent()).unwrap();
        b.run(0, 60.0, &Ctx::silent()).unwrap();
        assert_eq!(a.branches[0].head, b.branches[0].head);
        let mut hot = c.clone();
        hot.tectonics.mantle_heat = 2.0;
        let f = a.fork(0, 30.0, hot, "hot".into());
        a.run(f, 60.0, &Ctx::silent()).unwrap();
        assert_ne!(a.branch(f).unwrap().head.plate, a.branches[0].head.plate);
        // Before the fork, the fork resolves through its parent.
        assert_eq!(a.state_at(f, 20.0), a.state_at(0, 20.0));
        assert!(!a.frames(f).is_empty());
    }

    #[test]
    fn the_timeline_marks_subduction_starts_at_continental_margins_only() {
        let mut h = History::new(&cfg());
        let start = |time_myr: f64, at_margin: bool| TectonicEvent {
            time_myr,
            kind: EventKind::SubductionStart { at_margin },
            lat: 0.0,
            lon: 0.0,
            plates: (0, 1),
        };
        h.branches[0].head.events = vec![start(2.0, false), start(4.0, true), start(6.0, false)];
        let marked: Vec<f64> = h
            .markers(0)
            .iter()
            .filter(|marker| marker.kind == "subduction")
            .map(|marker| marker.time_myr)
            .collect();
        assert_eq!(marked, [4.0]);
        assert_eq!(h.events(0).len(), 3);
    }

    #[test]
    fn user_seeds_place_continents() {
        let mut c = cfg();
        c.tectonics.continental_seeds = vec![
            ContinentSeed {
                lat: 40.0,
                lon: 10.0,
                size: 1.0,
                craton_age_myr: 2000.0,
                drift: Some(Drift {
                    bearing_deg: 90.0,
                    cm_per_yr: 5.0,
                }),
            },
            ContinentSeed {
                lat: -30.0,
                lon: -120.0,
                size: 1.0,
                craton_age_myr: 2000.0,
                drift: None,
            },
        ];
        let h = History::new(&c);
        let f = &h.branches[0].frames[0];
        for (lat, lon) in [(40.0, 10.0), (-30.0, -120.0)] {
            let cell = h.mesh.nearest(math::from_lat_lon(lat, lon), None) as usize;
            assert!(
                tectonics::is_cont(f.crust[cell]),
                "seed at {lat},{lon} should be continental"
            );
            assert!(f.elevation[cell] > 0, "seed at {lat},{lon} should be land");
        }
    }

    #[test]
    fn fine_mesh_is_shared_while_alive_and_identical() {
        let c = WorldConfig {
            quality: Quality::Standard,
            ..cfg()
        };
        let mut h = History::new(&c);
        h.run(0, 10.0, &Ctx::silent()).unwrap();
        let a = h.finish_terrain(0, 10.0, &c);
        let b = h.finish_terrain(0, 10.0, &c);
        assert!(Arc::ptr_eq(&a.mesh, &b.mesh), "live mesh is reused");
        let fresh = crate::terrain::build_mesh(&c);
        assert_eq!(a.mesh.points, fresh.points);
        assert_eq!(a.mesh.triangles, fresh.triangles);
        assert_eq!(a.elevation, b.elevation);
        drop((a, b));
        // Dropped worlds release it: the next finish rebuilds the same mesh.
        let d = h.finish_terrain(0, 10.0, &c);
        assert_eq!(d.mesh.points, fresh.points);
        assert_eq!(h.fine_meshes.lock().unwrap().len(), 1);
    }
}
