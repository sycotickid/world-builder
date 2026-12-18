//! Band agents (SPEC §6.10 Extreme): up to 10k coarse groups on the coarse graph.
//!
//! Bands grow logistically against the unit's carrying capacity, follow the gradient of free
//! capacity, split above a size threshold and ride the density model's sea hops. Each band
//! carries a `culture` id. Cultures split off when a band is isolated from its kin for long
//! or has wandered far from the culture's origin (a culture tree, each new culture adding
//! sound changes to its parent's language), and minority bands sharing a unit with a much
//! larger band of another culture are assimilated (mergers). Steps are decadal, yearly in
//! the final 2 kyr; all draws are counter-based on (step, band, channel).

use crate::math;
use crate::rng::Key;
use crate::world::World;

use super::capacity::Env;
use super::coarse::Coarse;
use super::names::SoundChange;
use super::{CultureEvent, CultureEventKind, Migration, SpawnPoint};

pub const MAX_BANDS: usize = 10_000;
const MAX_CULTURES: usize = 1000;
/// Band drift speed (km/yr) along the free-capacity gradient.
const SPEED_KMYR: f32 = 0.6;

#[derive(Clone, Debug)]
pub struct Band {
    pub id: u32,
    pub unit: u32,
    pub size: f32,
    pub culture: u16,
    pub born: i64,
    pub died: Option<i64>,
    pub parent: Option<u32>,
    /// `(unit, years BP)` waypoints, starting with the birth unit.
    pub path: Vec<(u32, i64)>,
    isolation: f32,
    pub crossed_sea: bool,
}

#[derive(Clone, Debug)]
pub struct CultureNode {
    pub id: u16,
    pub parent: Option<u16>,
    pub root: u16,
    pub depth: u16,
    pub founded: i64,
    pub origin_unit: u32,
    pub extinct: Option<i64>,
    pub absorbed_into: Option<u16>,
    pub changes: Vec<SoundChange>,
}

#[derive(Clone, Debug)]
pub struct BandOutcome {
    pub cultures: Vec<CultureNode>,
    pub events: Vec<CultureEvent>,
    /// Migrations (names are filled in by the naming stage).
    pub migrations: Vec<Migration>,
    /// Dominant culture per coarse unit at the end (u16::MAX = none).
    pub unit_culture: Vec<u16>,
    /// `(years BP, dominant culture per unit)` at each density snapshot.
    pub unit_culture_snapshots: Vec<(i64, Vec<u16>)>,
    /// People per culture at the end.
    pub culture_pop: Vec<f64>,
    pub band_peak: u32,
}

pub struct BandSim {
    key: Key,
    off: Vec<u32>,
    nbr: Vec<u32>,
    points: Vec<[f64; 3]>,
    of_fine: Vec<u32>,
    habitable: Vec<bool>,
    spacing_km: f32,
    radius_km: f64,
    kc: Vec<f32>,
    pub bands: Vec<Band>,
    alive: usize,
    pub cultures: Vec<CultureNode>,
    pub events: Vec<CultureEvent>,
    pending: Vec<(i64, u32, f32, u16)>,
    counter: u64,
    head: Vec<u32>,
    link: Vec<u32>,
    occ: Vec<f32>,
    snapshots: Vec<(i64, Vec<u16>)>,
    band_peak: usize,
    culture_alive: Vec<u32>,
    culture_ever: Vec<bool>,
    last_child: Vec<i64>,
}

impl BandSim {
    pub fn new(world: &World, env: &Env, coarse: &Coarse, spawns: &[SpawnPoint], key: Key) -> Self {
        let cm = &coarse.mesh;
        let nu = cm.len();
        let habitable: Vec<bool> = coarse
            .members
            .iter()
            .map(|m| m.iter().any(|&f| env.k0[f as usize] > 0.0))
            .collect();
        let mut sim = BandSim {
            key: key.derive("bands"),
            off: cm.off.clone(),
            nbr: cm.nbr.clone(),
            points: cm.points.clone(),
            of_fine: coarse.of_fine.clone(),
            habitable,
            spacing_km: coarse.spacing_km as f32,
            radius_km: world.radius_km(),
            kc: vec![0.0; nu],
            bands: Vec::new(),
            alive: 0,
            cultures: Vec::new(),
            events: Vec::new(),
            pending: Vec::new(),
            counter: 0,
            head: vec![u32::MAX; nu],
            link: Vec::new(),
            occ: vec![0.0; nu],
            snapshots: Vec::new(),
            band_peak: 0,
            culture_alive: Vec::new(),
            culture_ever: Vec::new(),
            last_child: Vec::new(),
        };
        for s in spawns {
            let st = (f64::from(s.start_kyr_bp) * 1000.0).round() as i64;
            sim.pending.push((
                st,
                coarse.of_fine[s.cell as usize],
                s.initial_size,
                s.culture,
            ));
        }
        // Root cultures, one per spawn (ids match `SpawnPoint::culture`).
        for s in spawns {
            let st = (f64::from(s.start_kyr_bp) * 1000.0).round() as i64;
            let unit = coarse.of_fine[s.cell as usize];
            sim.cultures.push(CultureNode {
                id: s.culture,
                parent: None,
                root: s.culture,
                depth: 0,
                founded: st,
                origin_unit: unit,
                extinct: None,
                absorbed_into: None,
                changes: Vec::new(),
            });
            sim.culture_alive.push(0);
            sim.culture_ever.push(false);
            sim.last_child.push(st);
        }
        sim
    }

    fn neighbors(&self, u: u32) -> &[u32] {
        &self.nbr[self.off[u as usize] as usize..self.off[u as usize + 1] as usize]
    }

    fn dist_km(&self, a: u32, b: u32) -> f32 {
        (math::angle(self.points[a as usize], self.points[b as usize]) * self.radius_km) as f32
    }

    pub fn set_capacity(&mut self, kc: &[f32]) {
        self.kc.copy_from_slice(kc);
    }

    fn rebuild_index(&mut self) {
        self.head.iter_mut().for_each(|h| *h = u32::MAX);
        self.occ.iter_mut().for_each(|o| *o = 0.0);
        self.link.resize(self.bands.len(), u32::MAX);
        for i in (0..self.bands.len()).rev() {
            let b = &self.bands[i];
            if b.died.is_some() {
                continue;
            }
            let u = b.unit as usize;
            self.link[i] = self.head[u];
            self.head[u] = i as u32;
            self.occ[u] += b.size;
        }
    }

    fn spawn_band(
        &mut self,
        unit: u32,
        size: f32,
        culture: u16,
        t: i64,
        parent: Option<u32>,
    ) -> u32 {
        let id = self.bands.len() as u32;
        self.bands.push(Band {
            id,
            unit,
            size,
            culture,
            born: t,
            died: None,
            parent,
            path: vec![(unit, t)],
            isolation: 0.0,
            crossed_sea: false,
        });
        self.alive += 1;
        self.band_peak = self.band_peak.max(self.alive);
        self.culture_alive[culture as usize] += 1;
        self.culture_ever[culture as usize] = true;
        id
    }

    fn kill(&mut self, i: usize, t: i64) {
        if self.bands[i].died.is_none() {
            self.bands[i].died = Some(t);
            self.alive -= 1;
            let c = self.bands[i].culture as usize;
            self.culture_alive[c] -= 1;
        }
    }

    fn new_culture(&mut self, parent: u16, unit: u32, t: i64) -> Option<u16> {
        if self.cultures.len() >= MAX_CULTURES {
            return None;
        }
        let id = self.cultures.len() as u16;
        let p = &self.cultures[parent as usize];
        let nchanges = 1 + usize::from(self.key.unit(u64::from(id), 0x5C, 0) < 0.5);
        let changes = (0..nchanges)
            .map(|i| SoundChange::draw(self.key, u64::from(id), i as u64))
            .collect();
        let node = CultureNode {
            id,
            parent: Some(parent),
            root: p.root,
            depth: p.depth + 1,
            founded: t,
            origin_unit: unit,
            extinct: None,
            absorbed_into: None,
            changes,
        };
        self.cultures.push(node);
        self.culture_alive.push(0);
        self.culture_ever.push(false);
        self.last_child.push(t);
        self.last_child[parent as usize] = t;
        let ll = self.unit_latlon(unit);
        self.events.push(CultureEvent {
            kyr_bp: t as f32 / 1000.0,
            kind: CultureEventKind::Split,
            culture: id,
            other: Some(parent),
            lat: ll[0],
            lon: ll[1],
        });
        Some(id)
    }

    fn unit_latlon(&self, u: u32) -> [f32; 2] {
        let (la, lo) = math::to_lat_lon(self.points[u as usize]);
        [la as f32, lo as f32]
    }

    fn set_culture(&mut self, i: usize, c: u16) {
        let old = self.bands[i].culture;
        if old == c {
            return;
        }
        self.culture_alive[old as usize] -= 1;
        self.culture_alive[c as usize] += 1;
        self.culture_ever[c as usize] = true;
        self.bands[i].culture = c;
    }

    /// Free-capacity attractiveness of a unit.
    fn free(&self, u: u32) -> f32 {
        let k = self.kc[u as usize];
        if k <= 0.0 || !self.habitable[u as usize] {
            return -1.0;
        }
        (k - self.occ[u as usize]) / k
    }

    /// Mirrors a successful sea hop of the density model: a party from the source unit's
    /// largest band founds a new band across the water.
    pub fn sea_hop(&mut self, src_fine: u32, dst_fine: u32, t: i64) {
        let su = self.of_fine[src_fine as usize];
        let du = self.of_fine[dst_fine as usize];
        if su == du || self.alive >= MAX_BANDS {
            return;
        }
        self.rebuild_index();
        let mut best = u32::MAX;
        let mut i = self.head[su as usize];
        while i != u32::MAX {
            if best == u32::MAX || self.bands[i as usize].size > self.bands[best as usize].size {
                best = i;
            }
            i = self.link[i as usize];
        }
        if best == u32::MAX {
            return;
        }
        let b = best as usize;
        let size = (self.bands[b].size * 0.1).max(100.0);
        self.bands[b].size = (self.bands[b].size - size).max(50.0);
        let mut culture = self.bands[b].culture;
        self.counter += 1;
        if self.key.unit(self.counter, b as u64, 0x5EA) < 0.5
            && let Some(c) = self.new_culture(culture, du, t)
        {
            culture = c;
        }
        let id = self.spawn_band(du, size, culture, t, Some(b as u32)) as usize;
        self.bands[id].path = vec![(su, t), (du, t)];
        self.bands[id].crossed_sea = true;
    }

    /// Advances all bands by `dt` years, ending at `t - dt` years BP.
    /// Social interactions (kin contact, assimilation, culture drift, fusion, splits) run
    /// only when `social_dt > 0`, covering that many years.
    pub fn step(&mut self, t: i64, dt: f32, social_dt: f32) {
        self.counter += 1;
        let step = self.counter;
        // Pending spawns.
        let mut k = 0;
        while k < self.pending.len() {
            if self.pending[k].0 >= t {
                let (_, unit, size, culture) = self.pending.remove(k);
                self.spawn_band(unit, size, culture, t, None);
                let ll = self.unit_latlon(unit);
                self.events.push(CultureEvent {
                    kyr_bp: t as f32 / 1000.0,
                    kind: CultureEventKind::Founded,
                    culture,
                    other: None,
                    lat: ll[0],
                    lon: ll[1],
                });
            } else {
                k += 1;
            }
        }
        if self.alive == 0 {
            return;
        }
        self.rebuild_index();
        let now = t - dt.round() as i64;
        let p_base = SPEED_KMYR * dt / self.spacing_km;
        let nb = self.bands.len();
        let key = self.key;
        for i in 0..nb {
            if self.bands[i].died.is_some() {
                continue;
            }
            let u = self.bands[i].unit;
            let kcap = self.kc[u as usize];
            // Logistic growth against the unit's free capacity.
            {
                let occ = self.occ[u as usize];
                let b = &mut self.bands[i];
                let old = b.size;
                if kcap <= 0.0 {
                    b.size *= 1.0 - (dt / 40.0).min(1.0);
                } else {
                    let g = super::spread::GROWTH_R as f32 * dt * (1.0 - occ / kcap);
                    b.size = (b.size * (1.0 + g.max(-0.5))).max(0.0);
                }
                self.occ[u as usize] += self.bands[i].size - old;
            }
            if self.bands[i].size < 50.0 {
                self.kill(i, now);
                continue;
            }
            let pressure = if kcap > 0.0 {
                (self.occ[u as usize] / kcap - 1.0).clamp(0.0, 1.0)
            } else {
                1.0
            };
            // Gradient-following movement.
            let pm = (p_base * (1.0 + 3.0 * pressure)).min(1.0);
            if key.unit(step, i as u64, 1) < f64::from(pm) {
                let own = self.free(u);
                let mut best = (own + 0.05, u32::MAX);
                for (ni, &v) in self.neighbors(u).iter().enumerate() {
                    let s = self.free(v) + 0.05 * key.unit(step, i as u64, 10 + ni as u64) as f32;
                    if s > best.0 {
                        best = (s, v);
                    }
                }
                if best.1 != u32::MAX {
                    let v = best.1;
                    let size = self.bands[i].size;
                    self.occ[u as usize] -= size;
                    self.occ[v as usize] += size;
                    self.bands[i].unit = v;
                    self.bands[i].path.push((v, now));
                }
            }
            if social_dt <= 0.0 {
                continue;
            }
            let u = self.bands[i].unit;
            // Kin contact → isolation clock.
            let culture = self.bands[i].culture;
            let mut kin = false;
            let mut bigger_other: Option<(f32, u16)> = None;
            let mut same_unit_kin: Option<usize> = None;
            for v in std::iter::once(u).chain(self.neighbors(u).iter().copied()) {
                let mut j = self.head[v as usize];
                while j != u32::MAX {
                    let jb = &self.bands[j as usize];
                    if j as usize != i && jb.died.is_none() {
                        if jb.culture == culture {
                            kin = true;
                            if v == u && jb.unit == u && same_unit_kin.is_none() && (j as usize) < i
                            {
                                same_unit_kin = Some(j as usize);
                            }
                        } else if jb.unit == u
                            && jb.size > 3.0 * self.bands[i].size
                            && bigger_other.is_none_or(|(s, _)| jb.size > s)
                        {
                            bigger_other = Some((jb.size, jb.culture));
                        }
                    }
                    j = self.link[j as usize];
                }
            }
            if kin {
                self.bands[i].isolation = 0.0;
            } else {
                self.bands[i].isolation += social_dt;
            }
            // Assimilation by a much larger neighbour culture.
            if let Some((_, oc)) = bigger_other
                && key.unit(step, i as u64, 2) < f64::from(social_dt / 400.0)
            {
                let old = self.bands[i].culture;
                self.set_culture(i, oc);
                if self.culture_alive[old as usize] == 0
                    && self.cultures[old as usize].extinct.is_none()
                {
                    self.cultures[old as usize].extinct = Some(now);
                    self.cultures[old as usize].absorbed_into = Some(oc);
                    let ll = self.unit_latlon(u);
                    self.events.push(CultureEvent {
                        kyr_bp: now as f32 / 1000.0,
                        kind: CultureEventKind::Merged,
                        culture: old,
                        other: Some(oc),
                        lat: ll[0],
                        lon: ll[1],
                    });
                }
            }
            // Same-culture bands in one unit fuse when the agent budget is tight.
            if let Some(j) = same_unit_kin
                && self.alive > MAX_BANDS * 8 / 10
            {
                let s = self.bands[i].size;
                self.bands[j].size += s;
                self.kill(i, now);
                continue;
            }
            // Culture drift: isolated or far-travelled bands found a new culture.
            let c = self.bands[i].culture as usize;
            let age = (self.cultures[c].founded - now) as f32;
            let far = self.dist_km(self.cultures[c].origin_unit, u)
                > 1500.0 * (self.radius_km / 6371.0) as f32;
            let quiet = (self.last_child[c] - now) as f32 > 2000.0;
            if age > 3000.0
                && quiet
                && (self.bands[i].isolation > 1500.0 || far)
                && key.unit(step, i as u64, 3) < f64::from(social_dt / 3000.0)
                && let Some(nc) = self.new_culture(c as u16, u, now)
            {
                self.set_culture(i, nc);
            }
            // Split at the size threshold into the best free neighbour.
            let split_at = (0.6 * self.kc[u as usize]).max(2000.0);
            if self.bands[i].size > split_at && self.alive < MAX_BANDS {
                let mut best = (0.2f32, u32::MAX);
                for &v in self.neighbors(u) {
                    let s = self.free(v);
                    if s > best.0 {
                        best = (s, v);
                    }
                }
                if best.1 != u32::MAX {
                    let half = self.bands[i].size * 0.5;
                    self.bands[i].size = half;
                    let cul = self.bands[i].culture;
                    let id = self.spawn_band(best.1, half, cul, now, Some(i as u32)) as usize;
                    self.bands[id].path = vec![(u, now), (best.1, now)];
                    self.occ[u as usize] -= half;
                    self.occ[best.1 as usize] += half;
                    self.link.push(u32::MAX);
                }
            }
        }
        // Extinctions without assimilation.
        for c in 0..self.cultures.len() {
            if self.culture_alive[c] == 0
                && self.culture_ever[c]
                && self.cultures[c].extinct.is_none()
            {
                self.cultures[c].extinct = Some(now);
                let ll = self.unit_latlon(self.cultures[c].origin_unit);
                self.events.push(CultureEvent {
                    kyr_bp: now as f32 / 1000.0,
                    kind: CultureEventKind::Extinct,
                    culture: c as u16,
                    other: None,
                    lat: ll[0],
                    lon: ll[1],
                });
            }
        }
    }

    fn dominant(&self) -> Vec<u16> {
        let nu = self.kc.len();
        let mut best = vec![(0.0f32, u16::MAX); nu];
        for b in &self.bands {
            if b.died.is_none() {
                let e = &mut best[b.unit as usize];
                if b.size > e.0 {
                    *e = (b.size, b.culture);
                }
            }
        }
        best.into_iter().map(|x| x.1).collect()
    }

    pub fn snapshot(&mut self, t: i64) {
        let d = self.dominant();
        self.snapshots.push((t, d));
    }

    pub fn finish(self) -> BandOutcome {
        let unit_culture = self.dominant();
        let mut culture_pop = vec![0.0f64; self.cultures.len()];
        for b in &self.bands {
            if b.died.is_none() {
                culture_pop[b.culture as usize] += f64::from(b.size);
            }
        }
        // Migrations: per culture, the band lineage that travelled farthest since the
        // culture's founding.
        let mut best: Vec<Option<(f32, usize)>> = vec![None; self.cultures.len()];
        for (i, b) in self.bands.iter().enumerate() {
            let c = b.culture as usize;
            let last = b.path.last().map_or(b.unit, |p| p.0);
            let d = self.dist_km(self.cultures[c].origin_unit, last);
            if best[c].is_none_or(|(bd, _)| d > bd) {
                best[c] = Some((d, i));
            }
        }
        let mut cand: Vec<(f32, usize, usize)> = best
            .iter()
            .enumerate()
            .filter_map(|(c, x)| x.map(|(d, i)| (d, c, i)))
            .filter(|&(d, _, _)| d >= 3.0 * self.spacing_km)
            .collect();
        cand.sort_by(|a, b| b.0.total_cmp(&a.0).then(a.1.cmp(&b.1)));
        cand.truncate(24);
        let mut migrations = Vec::new();
        for (d, c, i) in cand {
            let founded = self.cultures[c].founded;
            // Walk the lineage back to the culture's founding.
            let mut segs: Vec<Vec<(u32, i64)>> = Vec::new();
            let mut cur = Some(i);
            // Ancestors contribute only the waypoints before their descendant split off.
            let mut cut = i64::MIN;
            let mut sea = false;
            while let Some(bi) = cur {
                let b = &self.bands[bi];
                sea |= b.crossed_sea && b.born <= founded;
                segs.push(
                    b.path
                        .iter()
                        .copied()
                        .filter(|&(_, t)| t <= founded && t >= cut)
                        .collect(),
                );
                if b.born >= founded {
                    break; // earlier ancestors predate the culture
                }
                cut = b.born;
                cur = b.parent.map(|p| p as usize);
            }
            let mut pts: Vec<(u32, i64)> = vec![(self.cultures[c].origin_unit, founded)];
            pts.extend(segs.into_iter().rev().flatten());
            pts.dedup_by_key(|p| p.0);
            if pts.len() < 2 {
                continue;
            }
            let path: Vec<[f32; 3]> = pts
                .iter()
                .map(|&(u, t)| {
                    let ll = self.unit_latlon(u);
                    [ll[0], ll[1], t as f32 / 1000.0]
                })
                .collect();
            migrations.push(super::Migration {
                id: migrations.len() as u32,
                name: String::new(),
                culture: c as u16,
                start_kyr_bp: path[0][2],
                end_kyr_bp: path[path.len() - 1][2],
                path,
                distance_km: d,
                sea_crossing: sea,
            });
        }
        BandOutcome {
            cultures: self.cultures,
            events: self.events,
            migrations,
            unit_culture,
            unit_culture_snapshots: self.snapshots,
            culture_pop,
            band_peak: self.band_peak as u32,
        }
    }
}
