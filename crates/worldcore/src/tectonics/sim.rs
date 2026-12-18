//! Time-stepped plate simulation (SPEC §6.2 "Per step").
//!
//! Crust lives on the fixed mesh. Each sub-step, every cell traces each nearby plate's
//! rotation backwards to find where that plate's crust came from:
//! * exactly one plate claims the cell → crust is copied;
//! * several claim it → overlap: subduction (denser crust consumed) or, for two
//!   continents, collision orogeny (crust stacks, plates eventually suture);
//! * none claims it → gap: new oceanic crust at a ridge, or a thinning continental rift.
//!
//! Boundary interactions (arcs, orogeny, trenches), hotspots, erosion of thick crust,
//! ageing, rifting, suturing, pole wander and an optional carbon cycle follow each step.

use std::collections::BTreeMap;

use rayon::prelude::*;

use crate::math::{self, Vec3};
use crate::mesh::SphereMesh;
use crate::noise;
use crate::rng::Key;

use super::{
    Boundary, CONT_THICKNESS, CrustType, OCEAN_THICKNESS, PlateState, cm_per_yr_to_rad_per_myr,
    is_cont, rad_per_myr_to_cm_per_yr,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EventKind {
    Rift,
    Collision,
    Suture,
}

#[derive(Clone, Debug, PartialEq)]
pub struct TectonicEvent {
    pub time_myr: f64,
    pub kind: EventKind,
    pub lat: f64,
    pub lon: f64,
    pub plates: (u16, u16),
}

/// Exact, resumable simulation state (a checkpoint is a clone of this).
#[derive(Clone, Debug, PartialEq)]
pub struct SimState {
    pub step: u64,
    pub time_myr: f64,
    pub plate: Vec<u16>,
    pub crust: Vec<u8>,
    /// Myr.
    pub age: Vec<f32>,
    /// km.
    pub thick: Vec<f32>,
    /// m/Myr, smoothed.
    pub uplift: Vec<f32>,
    pub boundary: Vec<u8>,
    pub plates: Vec<PlateState>,
    pub hotspots: Vec<Vec3>,
    pub co2_ppm: f64,
    /// Accumulated collision area between plate pairs (steradians, decaying).
    pub contact: BTreeMap<(u16, u16), f64>,
    pub events: Vec<TectonicEvent>,
    /// Lagrangian reference crust (state at the last resample). Current crust is looked up
    /// through each plate's accumulated rotation, so sub-cell motion accumulates exactly.
    pub reference: CrustRef,
    /// Accumulated rotation matrix per plate since the last resample.
    pub rot: Vec<Mat3>,
    /// Reference cell each current cell was taken from (`u32::MAX` = newly formed crust).
    pub src: Vec<u32>,
    pub since_resample: u32,
    /// Plate count the rifting process regulates toward (initial count).
    pub target_plates: u32,
}

pub type Mat3 = [[f64; 3]; 3];
pub const IDENTITY: Mat3 = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];

/// Resample the reference crust every this many steps (and after plate events).
const RESAMPLE_EVERY: u32 = 5;

#[derive(Clone, Debug, PartialEq, Default)]
pub struct CrustRef {
    pub plate: Vec<u16>,
    pub crust: Vec<u8>,
    pub age: Vec<f32>,
    pub thick: Vec<f32>,
    pub uplift: Vec<f32>,
}

/// Rotation matrix about unit `axis` by `ang` radians.
pub fn rot_matrix(axis: Vec3, ang: f64) -> Mat3 {
    let (s, c) = (math::sin(ang), math::cos(ang));
    let t = 1.0 - c;
    let [x, y, z] = axis;
    [
        [t * x * x + c, t * x * y - s * z, t * x * z + s * y],
        [t * x * y + s * z, t * y * y + c, t * y * z - s * x],
        [t * x * z - s * y, t * y * z + s * x, t * z * z + c],
    ]
}

fn mat_mul(a: &Mat3, b: &Mat3) -> Mat3 {
    let mut r = [[0.0; 3]; 3];
    for (i, row) in r.iter_mut().enumerate() {
        for (j, v) in row.iter_mut().enumerate() {
            *v = a[i][0] * b[0][j] + a[i][1] * b[1][j] + a[i][2] * b[2][j];
        }
    }
    r
}

/// `Mᵀ·v` (inverse rotation).
fn mat_t_vec(m: &Mat3, v: Vec3) -> Vec3 {
    [
        m[0][0] * v[0] + m[1][0] * v[1] + m[2][0] * v[2],
        m[0][1] * v[0] + m[1][1] * v[1] + m[2][1] * v[2],
        m[0][2] * v[0] + m[1][2] * v[1] + m[2][2] * v[2],
    ]
}

/// Parameters fixed for a run (derived from config).
#[derive(Clone, Debug)]
pub struct SimParams {
    pub dt: f64,
    pub radius_km: f64,
    pub g_rel: f64,
    pub mantle_heat: f64,
    pub co2_tectonic: bool,
    pub co2_base: f64,
}

impl SimParams {
    pub fn from_config(cfg: &crate::config::WorldConfig) -> Self {
        Self {
            dt: cfg.timeline.step_myr.clamp(0.5, 10.0),
            radius_km: cfg.planet.radius_km(),
            g_rel: cfg.planet.g_rel(),
            mantle_heat: cfg.tectonics.mantle_heat.clamp(0.1, 4.0),
            co2_tectonic: cfg.atmosphere.co2_evolution == crate::config::Co2Evolution::Tectonic,
            co2_base: cfg.atmosphere.co2_ppm,
        }
    }
}

/// Per-cell boundary classification shared by the sim and Phase F upsampling.
pub struct BoundaryInfo {
    pub kind: Vec<u8>,
    /// Unit tangent of relative motion across the boundary (zero if none).
    pub dir: Vec<Vec3>,
    /// Closing rate in cm/yr (positive = convergent).
    pub closing_cm: Vec<f32>,
    /// For convergent cells: is the plate across the boundary continental?
    pub across_cont: Vec<bool>,
}

pub fn classify_boundaries(mesh: &SphereMesh, st: &SimState, radius_km: f64) -> BoundaryInfo {
    let n = mesh.len();
    let res: Vec<(u8, Vec3, f32, bool)> = (0..n)
        .into_par_iter()
        .map(|c| {
            let pc = mesh.points[c];
            let a = st.plate[c];
            let mut best: (u8, Vec3, f32, bool) = (Boundary::None as u8, [0.0; 3], 0.0, false);
            let mut best_mag = 0.0;
            for &nb in mesh.neighbors(c) {
                let nb = nb as usize;
                let b = st.plate[nb];
                if b == a {
                    continue;
                }
                let va = st.plates[a as usize].velocity(pc);
                let vb = st.plates[b as usize].velocity(pc);
                let rel = math::sub(vb, va);
                let to_n = math::sub(mesh.points[nb], pc);
                let dir = math::normalize(math::sub(to_n, math::scale(pc, math::dot(to_n, pc))));
                let normal = math::dot(rel, dir); // < 0: neighbour moves toward c
                let tang = math::len(math::sub(rel, math::scale(dir, normal)));
                let mag = math::len(rel);
                if mag < best_mag {
                    continue;
                }
                best_mag = mag;
                let closing = rad_per_myr_to_cm_per_yr(-normal, radius_km) as f32;
                let kind = if normal.abs() < 0.5 * tang {
                    Boundary::Transform
                } else if normal < 0.0 {
                    let me_cont = is_cont(st.crust[c]);
                    let nb_cont = is_cont(st.crust[nb]);
                    let i_sink = !me_cont && (nb_cont || st.age[c] > st.age[nb]);
                    if i_sink {
                        Boundary::Subduction
                    } else {
                        Boundary::Convergent
                    }
                } else {
                    Boundary::Divergent
                };
                let rd = if mag > 0.0 {
                    math::scale(rel, 1.0 / mag)
                } else {
                    [0.0; 3]
                };
                best = (kind as u8, rd, closing, is_cont(st.crust[nb]));
            }
            best
        })
        .collect();
    let mut info = BoundaryInfo {
        kind: Vec::with_capacity(n),
        dir: Vec::with_capacity(n),
        closing_cm: Vec::with_capacity(n),
        across_cont: Vec::with_capacity(n),
    };
    for (k, d, cl, ac) in res {
        info.kind.push(k);
        info.dir.push(d);
        info.closing_cm.push(cl);
        info.across_cont.push(ac);
    }
    info
}

/// Result of advecting one cell.
#[derive(Clone, Copy)]
struct Cell {
    plate: u16,
    crust: u8,
    age: f32,
    thick: f32,
    uplift: f32,
    /// Collision between (winner, loser) plates, if any.
    collision: Option<(u16, u16)>,
    src: u32,
}

impl SimState {
    pub fn alive_plates(&self) -> usize {
        self.plates.iter().filter(|p| p.alive).count()
    }

    /// Advances one full time step.
    pub fn step(&mut self, mesh: &SphereMesh, params: &SimParams, key: Key) {
        let dt = params.dt;
        let k = key.child(self.step);
        let max_w = self
            .plates
            .iter()
            .filter(|p| p.alive)
            .map(PlateState::omega)
            .fold(0.0, f64::max);
        let nsub = ((max_w * dt) / (0.7 * mesh.spacing)).ceil().max(1.0) as u32;
        for _ in 0..nsub {
            self.advect(mesh, dt / f64::from(nsub));
        }
        self.interact(mesh, params, k);
        self.write_back();
        let changed = self.plate_events(mesh, params, k);
        self.since_resample += 1;
        if changed || self.since_resample >= RESAMPLE_EVERY {
            self.resample();
        }
        self.step += 1;
        self.time_myr += dt;
    }

    /// Makes the current crust the new Lagrangian reference.
    pub fn resample(&mut self) {
        self.reference = CrustRef {
            plate: self.plate.clone(),
            crust: self.crust.clone(),
            age: self.age.clone(),
            thick: self.thick.clone(),
            uplift: self.uplift.clone(),
        };
        self.rot = vec![IDENTITY; self.plates.len()];
        self.src = (0..self.plate.len() as u32).collect();
        self.since_resample = 0;
    }

    /// Persists per-step crust changes (ageing, thickening) into the reference cells.
    fn write_back(&mut self) {
        for c in 0..self.plate.len() {
            let s = self.src[c];
            if s == u32::MAX {
                continue;
            }
            let s = s as usize;
            if self.reference.plate[s] != self.plate[c] {
                continue;
            }
            self.reference.crust[s] = self.crust[c];
            self.reference.age[s] = self.age[c];
            self.reference.thick[s] = self.thick[c];
            self.reference.uplift[s] = self.uplift[c];
        }
    }

    fn advect(&mut self, mesh: &SphereMesh, h: f64) {
        let n = mesh.len();
        if self.rot.len() < self.plates.len() {
            self.rot.resize(self.plates.len(), IDENTITY);
        }
        for (p, pl) in self.plates.iter().enumerate() {
            let om = pl.omega();
            if pl.alive && om > 0.0 {
                self.rot[p] = mat_mul(
                    &rot_matrix(math::scale(pl.w, 1.0 / om), om * h),
                    &self.rot[p],
                );
            }
        }
        let st = &*self;
        let rf = &self.reference;
        let cells: Vec<Cell> = (0..n)
            .into_par_iter()
            .map(|c| {
                let pc = mesh.points[c];
                // Candidate plates: own plate and neighbours' plates (sorted, unique).
                let mut cands = [u16::MAX; 16];
                let mut nc = 0usize;
                let mut push = |p: u16| {
                    if !cands[..nc].contains(&p) && nc < cands.len() {
                        cands[nc] = p;
                        nc += 1;
                    }
                };
                push(st.plate[c]);
                for &nb in mesh.neighbors(c) {
                    push(st.plate[nb as usize]);
                }
                cands[..nc].sort_unstable();
                let mut found = [(0u16, 0u32); 16];
                let mut nf = 0usize;
                for &p in &cands[..nc] {
                    let pl = &st.plates[p as usize];
                    if !pl.alive {
                        continue;
                    }
                    let src = mat_t_vec(&st.rot[p as usize], pc);
                    let s = mesh.walk(src, c as u32);
                    if rf.plate[s as usize] == p {
                        found[nf] = (p, s);
                        nf += 1;
                    }
                }
                let copy = |p: u16, s: usize| Cell {
                    plate: p,
                    crust: rf.crust[s],
                    age: rf.age[s],
                    thick: rf.thick[s],
                    uplift: rf.uplift[s],
                    collision: None,
                    src: s as u32,
                };
                match nf {
                    0 => {
                        // Gap: ridge or rift.
                        let keep = st.plate[c];
                        let plate = if st.plates[keep as usize].alive {
                            keep
                        } else {
                            cands[0]
                        };
                        let cont_nb = mesh
                            .neighbors(c)
                            .iter()
                            .filter(|&&nb| is_cont(st.crust[nb as usize]))
                            .count();
                        if is_cont(st.crust[c]) && cont_nb >= 3 && st.thick[c] * 0.8 > 20.0 {
                            Cell {
                                plate,
                                crust: CrustType::Rift as u8,
                                age: st.age[c],
                                thick: (st.thick[c] - 1.5 * h as f32).max(15.0),
                                uplift: 0.0,
                                collision: None,
                                src: u32::MAX,
                            }
                        } else {
                            Cell {
                                plate,
                                crust: CrustType::Oceanic as u8,
                                age: 0.0,
                                thick: OCEAN_THICKNESS,
                                uplift: 0.0,
                                collision: None,
                                src: u32::MAX,
                            }
                        }
                    }
                    1 => copy(found[0].0, found[0].1 as usize),
                    _ => {
                        // Overlap: most buoyant crust stays on top.
                        let score = |s: usize| -> f64 {
                            if is_cont(rf.crust[s]) {
                                1.0e6 + f64::from(rf.thick[s])
                            } else {
                                -f64::from(rf.age[s])
                            }
                        };
                        let mut wi = 0;
                        for i in 1..nf {
                            let (si, sw) = (found[i].1 as usize, found[wi].1 as usize);
                            if score(si) > score(sw) {
                                wi = i;
                            }
                        }
                        let (wp, ws) = (found[wi].0, found[wi].1 as usize);
                        let mut cell = copy(wp, ws);
                        for (i, &(lp, ls)) in found[..nf].iter().enumerate() {
                            let ls = ls as usize;
                            if i == wi || !is_cont(rf.crust[ls]) || !is_cont(rf.crust[ws]) {
                                continue;
                            }
                            // Continental collision: crust stacks at a finite rate (capped), orogen forms.
                            cell.thick = (cell.thick + 0.012 * h as f32 * rf.thick[ls]).min(75.0);
                            cell.crust = CrustType::Orogen as u8;
                            cell.collision = Some((wp, lp));
                        }
                        cell
                    }
                }
            })
            .collect();
        for (c, cell) in cells.iter().enumerate() {
            self.plate[c] = cell.plate;
            self.crust[c] = cell.crust;
            self.age[c] = cell.age;
            self.thick[c] = cell.thick;
            self.uplift[c] = cell.uplift;
            self.src[c] = cell.src;
            if let Some((a, b)) = cell.collision {
                *self.contact.entry((a.min(b), a.max(b))).or_insert(0.0) += mesh.area[c];
            }
        }
    }

    fn interact(&mut self, mesh: &SphereMesh, params: &SimParams, key: Key) {
        let dt = params.dt;
        let n = mesh.len();
        let info = classify_boundaries(mesh, self, params.radius_km);
        let before = self.thick.clone();

        // Arc and orogen growth: BFS (≤ 3 hops) into the overriding plate from convergent cells.
        let mut hop = vec![u8::MAX; n];
        let mut rate = vec![0f32; n];
        let mut collide = vec![false; n];
        let mut frontier: Vec<usize> = Vec::new();
        for c in 0..n {
            if info.kind[c] == Boundary::Convergent as u8 && info.closing_cm[c] > 0.2 {
                hop[c] = 0;
                rate[c] = info.closing_cm[c].min(15.0);
                collide[c] = info.across_cont[c] && is_cont(self.crust[c]);
                frontier.push(c);
            }
        }
        for h in 1..=3u8 {
            let mut next = Vec::new();
            for &c in &frontier {
                for &nb in mesh.neighbors(c) {
                    let nb = nb as usize;
                    if hop[nb] == u8::MAX && self.plate[nb] == self.plate[c] {
                        hop[nb] = h;
                        rate[nb] = rate[c];
                        collide[nb] = collide[c];
                        next.push(nb);
                    }
                }
            }
            frontier = next;
        }
        let mh = params.mantle_heat as f32;
        for c in 0..n {
            if hop[c] == u8::MAX {
                continue;
            }
            let r = rate[c] / 5.0;
            let growth = if collide[c] {
                // Continental collision: broad thickening peaking near the suture.
                [0.70, 0.55, 0.32, 0.12][hop[c] as usize]
            } else {
                // Subduction arc: volcanic belt 1–3 cells inland.
                [0.06, 0.24, 0.30, 0.14][hop[c] as usize]
            } * r
                * mh
                * dt as f32;
            self.thick[c] = (self.thick[c] + growth).min(75.0);
            let ct = CrustType::from_u8(self.crust[c]);
            if collide[c] {
                if ct.is_continental() && self.thick[c] > 40.0 {
                    self.crust[c] = CrustType::Orogen as u8;
                }
            } else if ct == CrustType::Oceanic && self.thick[c] > 14.0 {
                self.crust[c] = CrustType::VolcanicArc as u8; // island arc → accreted crust
            } else if ct.is_continental() && ct != CrustType::Orogen && self.thick[c] > 38.0 {
                self.crust[c] = CrustType::VolcanicArc as u8;
            }
        }

        // Hotspots: thicken crust above plumes (islands / seamount chains, flood basalts).
        for h in &self.hotspots {
            let c = mesh.nearest(*h, None) as usize;
            let target = if is_cont(self.crust[c]) {
                self.thick[c] + 0.05 * dt as f32
            } else {
                30.0
            };
            self.thick[c] = self.thick[c].max(target).min(75.0);
        }

        // Erosion / thermal subsidence, ageing, rift healing.
        let tau_cont = 110.0;
        let tau_sea = 60.0;
        let ek = (1.0 - math::exp(-dt / tau_cont)) as f32;
        let es = (1.0 - math::exp(-dt / tau_sea)) as f32;
        for c in 0..n {
            let ct = CrustType::from_u8(self.crust[c]);
            if ct.is_continental() {
                if self.thick[c] > CONT_THICKNESS {
                    self.thick[c] -= (self.thick[c] - CONT_THICKNESS) * ek;
                }
                if ct == CrustType::Orogen && self.thick[c] < 38.0 {
                    self.crust[c] = CrustType::Continental as u8;
                }
                if ct == CrustType::Rift
                    && info.kind[c] == Boundary::None as u8
                    && key.unit(c as u64, 11, 0) < dt / 40.0
                {
                    self.crust[c] = CrustType::Continental as u8;
                }
                if self.thick[c] < 18.0 {
                    // Over-thinned rift floor becomes ocean.
                    self.crust[c] = CrustType::Oceanic as u8;
                    self.age[c] = 0.0;
                }
            } else if self.thick[c] > OCEAN_THICKNESS {
                self.thick[c] -= (self.thick[c] - OCEAN_THICKNESS) * es;
            }
            self.age[c] += dt as f32;
            let dthick = ((self.thick[c] - before[c]) / dt as f32).max(0.0);
            self.uplift[c] = 0.6 * self.uplift[c] + 0.4 * dthick * 150.0 / params.g_rel as f32;
        }
        self.boundary = info.kind;

        // Carbon cycle: outgassing (ridges, arcs) vs. silicate weathering (mountains).
        if params.co2_tectonic {
            let (mut ridge, mut arc, mut mtn) = (0.0, 0.0, 0.0);
            for c in 0..n {
                match self.boundary[c] {
                    b if b == Boundary::Divergent as u8 => ridge += 1.0,
                    b if b == Boundary::Subduction as u8 => arc += 1.0,
                    _ => {}
                }
                if is_cont(self.crust[c]) && self.thick[c] > 38.0 {
                    mtn += f64::from(self.thick[c] - 38.0);
                }
            }
            let nf = n as f64;
            let outgas = 0.6 * ridge / (0.02 * nf) + 0.4 * arc / (0.01 * nf);
            let weather = 0.4 + 0.6 * mtn / (0.01 * nf * 10.0);
            let target = (params.co2_base * outgas / weather).clamp(100.0, 5000.0);
            self.co2_ppm += (target - self.co2_ppm) * (1.0 - math::exp(-dt / 20.0));
        } else {
            self.co2_ppm = params.co2_base;
        }
    }

    fn plate_events(&mut self, mesh: &SphereMesh, params: &SimParams, key: Key) -> bool {
        let mut changed = false;
        let dt = params.dt;
        let np = self.plates.len();
        let mut area = vec![0.0; np];
        let mut cont_area = vec![0.0; np];
        let mut cont_c = vec![[0.0; 3]; np];
        let mut all_c = vec![[0.0; 3]; np];
        for c in 0..mesh.len() {
            let p = self.plate[c] as usize;
            area[p] += mesh.area[c];
            all_c[p] = math::add(all_c[p], math::scale(mesh.points[c], mesh.area[c]));
            if is_cont(self.crust[c]) {
                cont_area[p] += mesh.area[c];
                cont_c[p] = math::add(cont_c[p], math::scale(mesh.points[c], mesh.area[c]));
            }
        }
        for (p, pl) in self.plates.iter_mut().enumerate() {
            if pl.alive && area[p] <= 0.0 {
                pl.alive = false;
            }
        }

        // Suturing: sustained continental collision merges the smaller plate into the larger.
        let merge_area = 20.0 * 4.0 * math::PI / mesh.len() as f64;
        let ready: Vec<(u16, u16)> = self
            .contact
            .iter()
            .filter(|(_, v)| **v > merge_area)
            .map(|(k, _)| *k)
            .collect();
        for (a, b) in ready {
            let (a, b) = (a as usize, b as usize);
            if !self.plates[a].alive || !self.plates[b].alive {
                self.contact.remove(&(a as u16, b as u16));
                continue;
            }
            let (keep, gone) = if area[a] >= area[b] { (a, b) } else { (b, a) };
            let tot = area[keep] + area[gone];
            let w = math::add(
                math::scale(self.plates[keep].w, area[keep] / tot),
                math::scale(self.plates[gone].w, area[gone] / tot),
            );
            self.plates[keep].w = w;
            self.plates[gone].alive = false;
            let mut loc = [0.0; 3];
            for c in 0..mesh.len() {
                if self.plate[c] as usize == gone {
                    self.plate[c] = keep as u16;
                    if self.crust[c] == CrustType::Orogen as u8 {
                        loc = math::add(loc, mesh.points[c]);
                    }
                }
            }
            area[keep] = tot;
            cont_area[keep] += cont_area[gone];
            cont_c[keep] = math::add(cont_c[keep], cont_c[gone]);
            area[gone] = 0.0;
            let (lat, lon) = math::to_lat_lon(math::normalize(if math::len(loc) > 0.0 {
                loc
            } else {
                cont_c[keep]
            }));
            self.events.push(TectonicEvent {
                time_myr: self.time_myr + dt,
                kind: EventKind::Suture,
                lat,
                lon,
                plates: (keep as u16, gone as u16),
            });
            self.contact
                .retain(|k, _| k.0 as usize != gone && k.1 as usize != gone);
            changed = true;
        }
        for v in self.contact.values_mut() {
            *v *= 0.85;
        }
        self.contact.retain(|_, v| *v > 1e-9);

        // Rifting: large continental plates break up (supercontinent instability).
        let sphere = 4.0 * math::PI;
        let a_min = 0.04 * sphere;
        let alive_count = self.alive_plates();
        for p in 0..np {
            if alive_count >= 40 || !self.plates[p].alive {
                continue;
            }
            let age = self.time_myr - self.plates[p].born_myr;
            let cont = cont_area[p] >= a_min && age > 50.0;
            let starved = (alive_count as u32) < self.target_plates;
            let ocean_big = area[p] > if starved { 0.08 } else { 0.22 } * sphere
                && age > if starved { 10.0 } else { 50.0 };
            if !cont && !ocean_big {
                continue;
            }
            let prob = if cont {
                dt / 200.0 * params.mantle_heat * (cont_area[p] / a_min).min(3.0)
            } else if starved {
                dt / 20.0 * params.mantle_heat
            } else {
                dt / 250.0 * params.mantle_heat
            };
            if key.unit(p as u64, 21, 0) >= prob {
                continue;
            }
            let c0 = math::normalize(if cont { cont_c[p] } else { all_c[p] });
            let (e, nn) = math::tangent_basis(c0);
            let th = key.unit(p as u64, 22, 0) * math::TAU;
            let t = math::add(
                math::scale(e, math::cos(th)),
                math::scale(nn, math::sin(th)),
            );
            let m = math::normalize(math::cross(c0, t));
            let nseed = key.derive("rift-noise").child(p as u64).0;
            let new_id = self.plates.len() as u16;
            let mut moved = 0usize;
            for c in 0..mesh.len() {
                if self.plate[c] as usize != p {
                    continue;
                }
                let q = mesh.points[c];
                let side =
                    math::dot(q, m) + 0.08 * noise::fbm(nseed, math::scale(q, 3.0), 3, 2.0, 0.5);
                if side > 0.0 {
                    self.plate[c] = new_id;
                    moved += 1;
                }
            }
            if moved == 0 {
                continue;
            }
            let s =
                cm_per_yr_to_rad_per_myr(key.unit(p as u64, 23, 0) * 3.0 + 2.0, params.radius_km)
                    * params.mantle_heat;
            let r = math::scale(math::cross(c0, m), 0.5 * s);
            let w_old = self.plates[p].w;
            self.plates[p].w = math::sub(w_old, r);
            self.plates[p].born_myr = self.time_myr;
            self.plates.push(PlateState {
                w: math::add(w_old, r),
                alive: true,
                born_myr: self.time_myr,
            });
            if cont {
                let (lat, lon) = math::to_lat_lon(c0);
                self.events.push(TectonicEvent {
                    time_myr: self.time_myr + dt,
                    kind: EventKind::Rift,
                    lat,
                    lon,
                    plates: (p as u16, new_id),
                });
            }
            changed = true;
            if !starved {
                break; // at most one rift per step unless plates are scarce
            }
        }

        // Pole wander and speed limits.
        let kw = key.derive("wander");
        let vmin = cm_per_yr_to_rad_per_myr(0.5, params.radius_km);
        let vmax = cm_per_yr_to_rad_per_myr(12.0 * params.mantle_heat, params.radius_km);
        for (p, pl) in self.plates.iter_mut().enumerate() {
            if !pl.alive {
                continue;
            }
            let sigma = 0.04 * pl.omega().max(vmin) * dt.sqrt();
            let jitter = [
                kw.signed(p as u64, 0, 0),
                kw.signed(p as u64, 1, 0),
                kw.signed(p as u64, 2, 0),
            ];
            let w = math::add(pl.w, math::scale(jitter, sigma));
            let om = math::len(w).clamp(vmin, vmax);
            pl.w = math::scale(math::normalize(w), om);
        }
        changed
    }

    /// Fast isostatic elevation (m, relative to mantle reference) — before sea-level solve.
    pub fn raw_elevation(&self, g_rel: f64) -> Vec<f32> {
        (0..self.plate.len())
            .map(|c| isostasy(self.crust[c], self.thick[c], self.age[c], g_rel as f32))
            .collect()
    }
}

/// Isostatic elevation of a crust column (m, arbitrary datum; sea level is solved later).
#[inline]
pub fn isostasy(crust: u8, thick: f32, age: f32, g_rel: f32) -> f32 {
    let lift = 150.0 / g_rel; // m per km of extra crust (Airy, ρc/ρm ≈ 0.85)
    if is_cont(crust) {
        400.0 + (thick - CONT_THICKNESS) * lift
    } else {
        let a = age.max(0.0);
        let depth = if a <= 80.0 {
            2600.0 + 345.0 * a.sqrt()
        } else {
            2600.0 + 345.0 * 80f32.sqrt() + (a - 80.0) * 4.0
        };
        -depth.min(6500.0) + (thick - OCEAN_THICKNESS).max(0.0) * lift
    }
}
