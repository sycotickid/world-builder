//! Marine deposition: where the load of the rivers and waves comes to rest in the sea.
//!
//! It fills the inner shelf to wave base, then builds the shelf seaward at the depth of the
//! shelf break. What finds no room on this path keeps moving to the lowest ground, as
//! turbidity currents carry it down the slope to fans and abyssal plains (which are flat,
//! under 1:1000, because it ponds there). It fills each hollow of the sea floor to one
//! level, spills over the lowest sill into the next, and joins hollows whose levels meet:
//! Fill–Spill–Merge (Barnes et al. 2021, Earth Surf. Dynam. 9:105) for sediment instead of
//! water. A sea too small for its load silts up to a coastal plain a little above sea level
//! (`cap`); rivers then cross the plain, and the rest goes over the lowest ground around it
//! to the next sea.
//!
//! Hollows last for one step, so load arriving at a hollow already filled continues from
//! its rim: a step costs O(n log n) at most, however many rivers reach the sea.

use std::collections::BinaryHeap;

use crate::mesh::SphereMesh;

use super::surface::{fill_to_raise, heap_cell, heap_key, level_for_volume, water_volume};
use super::units::Units;

/// Depth of wave base: rivers fill the inner shelf up to this depth below sea level (m).
const WAVE_BASE: f32 = crate::consts::WAVE_BASE_M as f32;
/// Shelf break (m below sea level): the shelf progrades seaward at this depth once its
/// inner part is filled to wave base.
const SHELF_BREAK: f32 = crate::consts::SHELF_BREAK_M as f32;
/// Cells a load crosses on the shelf before it runs on downhill.
const SHELF_PATH: usize = 16;
/// Volume (m·sr) too small to follow further.
const NOTHING: f64 = 1e-12;

/// Lays the load `inflow` (volume per sea cell it enters) on the surface `before`, adding
/// the true metres to `deposit`, and returns the new surface. No sea fills higher than
/// `plain`, the height of a coastal plain, while the planet has lower ground left.
#[allow(clippy::too_many_arguments)]
pub fn deposit(
    mesh: &SphereMesh,
    before: &[f32],
    sea_level: f32,
    plain: f32,
    inflow: &[f64],
    crust: &[u8],
    units: Units,
    deposit: &mut [f32],
) -> Vec<f32> {
    let mut height = before.to_vec();
    let mut onward: Vec<(usize, f64)> = Vec::new();
    for (mouth, &load) in inflow.iter().enumerate() {
        let mut vol = load;
        if vol <= 0.0 {
            continue;
        }
        let mut c = mouth;
        let mut visited = [NONE; SHELF_PATH];
        for hop in 0..SHELF_PATH {
            visited[hop] = c as u32;
            let a = mesh.area[c];
            let fill_depth = if hop == 0 { WAVE_BASE } else { SHELF_BREAK };
            let room = (sea_level - fill_depth - height[c]).max(0.0);
            let take = vol.min(f64::from(fill_to_raise(room, crust[c], units)) * a);
            let d = (take / a) as f32;
            deposit[c] += d;
            height[c] += d * units.sediment_lift(crust[c]);
            vol -= take;
            if vol <= NOTHING {
                break;
            }
            // Next: the shallowest neighbouring sea cell still below the shelf break, else
            // the deepest neighbour (over the shelf edge).
            let mut best_shelf: Option<(f32, usize)> = None;
            let mut best_deep: Option<(f32, usize)> = None;
            for &j in mesh.neighbors(c) {
                let j = j as usize;
                if height[j] >= sea_level || visited.contains(&(j as u32)) {
                    continue;
                }
                let room = sea_level - SHELF_BREAK - height[j];
                if room > 1.0 {
                    if best_shelf.is_none_or(|b| room < b.0) {
                        best_shelf = Some((room, j));
                    }
                } else if best_deep.is_none_or(|b| height[j] < b.0) {
                    best_deep = Some((height[j], j));
                }
            }
            match best_shelf.or(best_deep) {
                Some((_, j)) => c = j,
                None => break,
            }
        }
        if vol > NOTHING {
            onward.push((c, vol));
        }
    }
    if onward.is_empty() {
        return height;
    }

    let per_metre = |c: usize| mesh.area[c] * f64::from(fill_to_raise(1.0, crust[c], units));
    let mut raise = |c: usize, up: f64| deposit[c] += (up * per_metre(c) / mesh.area[c]) as f32;
    let mut seabed = Seabed::new(mesh, &height, plain, &per_metre);
    let rest: f64 = onward.iter().map(|&(c, vol)| seabed.settle(c, vol)).sum();
    let mut raised = height.clone();
    seabed.for_each_deposit(|c, level| {
        raise(c, level - f64::from(height[c]));
        raised[c] = level as f32;
    });
    if rest > NOTHING {
        // No ground below the plain is left: the rest levels the lowest ground.
        let weight: Vec<f64> = (0..mesh.len()).map(per_metre).collect();
        let level = level_for_volume(&raised, &weight, rest);
        let filled = water_volume(&raised, &weight, level);
        // A rest too thin to lift the level in f32 lies evenly on the cells at the level.
        let lowest = |h: f32| h <= level;
        let lowest_weight: f64 = (0..mesh.len())
            .filter(|&c| lowest(raised[c]))
            .map(|c| weight[c])
            .sum();
        for (c, h) in raised.iter_mut().enumerate() {
            let up = if filled > 0.0 {
                f64::from((level - *h).max(0.0)) * rest / filled
            } else if lowest(*h) {
                rest / lowest_weight
            } else {
                0.0
            };
            raise(c, up);
            *h += up as f32;
        }
    }
    raised
}

const NONE: u32 = u32::MAX;

/// Sediment filling one hollow of the sea floor up to `level`.
struct Pond {
    level: f64,
    /// Volume that raises the level by one metre.
    per_metre: f64,
    /// Cells under the sediment.
    cells: Vec<u32>,
    /// Neighbouring cells by height, lowest first.
    rim: BinaryHeap<u64>,
}

/// Sediment settling on the surface `height` (m), no higher than `cap`.
struct Seabed<'a> {
    mesh: &'a SphereMesh,
    height: &'a [f32],
    cap: f64,
    /// Volume that raises a cell by one metre.
    per_metre: &'a dyn Fn(usize) -> f64,
    /// Pond each cell belongs to (follow `parent`), and whether it lies under sediment:
    /// the others are ground the load crosses on its way over a sill.
    owner: Vec<u32>,
    covered: Vec<bool>,
    parent: Vec<u32>,
    ponds: Vec<Pond>,
}

impl<'a> Seabed<'a> {
    fn new(
        mesh: &'a SphereMesh,
        height: &'a [f32],
        cap: f32,
        per_metre: &'a dyn Fn(usize) -> f64,
    ) -> Self {
        Self {
            mesh,
            height,
            cap: f64::from(cap),
            per_metre,
            owner: vec![NONE; mesh.len()],
            covered: vec![false; mesh.len()],
            parent: Vec::new(),
            ponds: Vec::new(),
        }
    }

    fn pond_of(&mut self, cell: usize) -> Option<usize> {
        let mut pond = self.owner[cell];
        if pond == NONE {
            return None;
        }
        while self.parent[pond as usize] != pond {
            let up = self.parent[self.parent[pond as usize] as usize];
            self.parent[pond as usize] = up;
            pond = up;
        }
        self.owner[cell] = pond;
        Some(pond as usize)
    }

    /// Height of a cell with the sediment settled so far.
    fn surface(&mut self, cell: usize) -> f64 {
        match self.pond_of(cell) {
            Some(pond) if self.covered[cell] => self.ponds[pond].level,
            _ => f64::from(self.height[cell]),
        }
    }

    /// The pond that load reaches by running downhill from `cell`; a new one at the bottom
    /// of a hollow that has none.
    fn downhill(&mut self, mut cell: usize) -> usize {
        loop {
            if let Some(pond) = self.pond_of(cell) {
                return pond;
            }
            let mut lowest = (f64::from(self.height[cell]), cell);
            for &j in self.mesh.neighbors(cell) {
                let height = self.surface(j as usize);
                if height < lowest.0 {
                    lowest = (height, j as usize);
                }
            }
            if lowest.1 == cell {
                let pond = self.ponds.len();
                self.parent.push(pond as u32);
                self.ponds.push(Pond {
                    level: lowest.0,
                    per_metre: 0.0,
                    cells: Vec::new(),
                    rim: BinaryHeap::new(),
                });
                self.absorb(pond, cell);
                return pond;
            }
            cell = lowest.1;
        }
    }

    /// Adds a cell at or above the pond's level: under the sediment if it lies below the
    /// cap, else as ground the load crosses.
    fn absorb(&mut self, pond: usize, cell: usize) {
        self.owner[cell] = pond as u32;
        let p = &mut self.ponds[pond];
        if f64::from(self.height[cell]) < self.cap {
            self.covered[cell] = true;
            p.per_metre += (self.per_metre)(cell);
            p.cells.push(cell as u32);
        }
        for &j in self.mesh.neighbors(cell) {
            if self.owner[j as usize] != pond as u32 {
                p.rim.push(heap_key(self.height[j as usize], j));
            }
        }
    }

    /// Joins two ponds that stand at the same level.
    fn merge(&mut self, a: usize, b: usize) -> usize {
        let size = |p: &Pond| p.cells.len() + p.rim.len();
        let (into, from) = if size(&self.ponds[a]) < size(&self.ponds[b]) {
            (b, a)
        } else {
            (a, b)
        };
        self.parent[from] = into as u32;
        let per_metre = self.ponds[from].per_metre;
        let mut cells = std::mem::take(&mut self.ponds[from].cells);
        let mut rim = std::mem::take(&mut self.ponds[from].rim);
        let p = &mut self.ponds[into];
        p.per_metre += per_metre;
        p.cells.append(&mut cells);
        p.rim.append(&mut rim);
        into
    }

    /// Settles the volume `load` downhill from `cell`. Returns what finds no room below the
    /// cap anywhere.
    fn settle(&mut self, cell: usize, mut load: f64) -> f64 {
        let mut pond = self.downhill(cell);
        while load > 0.0 {
            let Some(key) = self.ponds[pond].rim.pop() else {
                // The pond spans the planet.
                let p = &mut self.ponds[pond];
                let rise = (load / p.per_metre).min(self.cap - p.level).max(0.0);
                if p.per_metre > 0.0 {
                    p.level += rise;
                    load -= rise * p.per_metre;
                }
                return if p.level < self.cap { 0.0 } else { load };
            };
            let next = heap_cell(key);
            let other = self.pond_of(next);
            if other == Some(pond) {
                continue;
            }
            let height = self.surface(next);
            if height > f64::from(self.height[next]) && heap_key(height as f32, next as u32) < key {
                // Its own sediment has risen since it was listed.
                self.ponds[pond]
                    .rim
                    .push(heap_key(height as f32, next as u32));
                continue;
            }
            let level = self.ponds[pond].level;
            if height < level {
                // Beyond the sill the ground falls away: the load runs on from there.
                self.ponds[pond].rim.push(key);
                pond = self.downhill(next);
                continue;
            }
            let p = &mut self.ponds[pond];
            let up = height.min(self.cap).max(level);
            let needed = (up - level) * p.per_metre;
            if load < needed {
                p.level += load / p.per_metre;
                p.rim.push(key);
                return 0.0;
            }
            load -= needed;
            p.level = up;
            match other {
                Some(other) => pond = self.merge(pond, other),
                None => self.absorb(pond, next),
            }
        }
        0.0
    }

    /// Calls `lay(cell, height)` with the new height of every cell under sediment.
    fn for_each_deposit(&self, mut lay: impl FnMut(usize, f64)) {
        for (pond, p) in self.ponds.iter().enumerate() {
            if self.parent[pond] == pond as u32 {
                for &c in &p.cells {
                    lay(c as usize, p.level);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tectonics::CrustType;

    const SEA_LEVEL: f32 = 0.0;
    const PLAIN: f32 = 20.0;

    fn mesh() -> SphereMesh {
        SphereMesh::build(2562, crate::rng::Key::from_seed("seabed"), 0.3, 2)
    }

    /// Land at 1000 m with two round seas, `depth` m deep, around the poles.
    fn two_seas(mesh: &SphereMesh, depth: f32) -> Vec<f32> {
        let sea = |z: f64| z.abs() > 0.9;
        mesh.points
            .iter()
            .map(|p| if sea(p[2]) { -depth } else { 1000.0 })
            .collect()
    }

    fn pole(mesh: &SphereMesh, sign: f64) -> usize {
        (0..mesh.len())
            .max_by(|&a, &b| (sign * mesh.points[a][2]).total_cmp(&(sign * mesh.points[b][2])))
            .unwrap()
    }

    /// Continental and oceanic crust in turn: sediment lifts the surface differently on each.
    fn mixed_crust(cell: usize) -> u8 {
        if cell.is_multiple_of(2) {
            CrustType::Continental as u8
        } else {
            CrustType::Oceanic as u8
        }
    }

    /// The surface and deposit after `load` (m·sr) enters the sea at `mouth`.
    fn lay(mesh: &SphereMesh, before: &[f32], mouth: usize, load: f64) -> (Vec<f32>, Vec<f32>) {
        let crust: Vec<u8> = (0..mesh.len()).map(mixed_crust).collect();
        let mut inflow = vec![0.0; mesh.len()];
        inflow[mouth] = load;
        let mut laid = vec![0.0; mesh.len()];
        let units = Units::new(1.0);
        let after = deposit(
            mesh, before, SEA_LEVEL, PLAIN, &inflow, &crust, units, &mut laid,
        );
        let total: f64 = laid
            .iter()
            .zip(&mesh.area)
            .map(|(&d, a)| f64::from(d) * a)
            .sum();
        assert!((total / load - 1.0).abs() < 1e-5, "{total} of {load} laid");
        for c in 0..mesh.len() {
            let up = after[c] - before[c];
            let lift = laid[c] * units.sediment_lift(crust[c]);
            assert!((up - lift).abs() < 0.01, "cell {c}: {up} m from {lift} m");
        }
        (after, laid)
    }

    /// Volume that raises the seas by `metres`.
    fn volume(mesh: &SphereMesh, before: &[f32], cells: impl Fn(usize) -> bool, up: f32) -> f64 {
        let units = Units::new(1.0);
        (0..mesh.len())
            .filter(|&c| before[c] < SEA_LEVEL && cells(c))
            .map(|c| mesh.area[c] * f64::from(up / units.sediment_lift(mixed_crust(c))))
            .sum()
    }

    #[test]
    fn a_shallow_sea_silts_up_evenly_and_not_above_a_coastal_plain() {
        let mesh = mesh();
        let before = two_seas(&mesh, 100.0);
        let north = |c: usize| mesh.points[c][2] > 0.0;
        let load = volume(&mesh, &before, north, 110.0);
        let (after, _) = lay(&mesh, &before, pole(&mesh, 1.0), load);
        for c in 0..mesh.len() {
            let expected = if before[c] < SEA_LEVEL && north(c) {
                10.0
            } else {
                before[c]
            };
            assert!((after[c] - expected).abs() < 0.1, "{} m", after[c]);
        }
    }

    #[test]
    fn what_a_full_sea_cannot_take_goes_to_the_next_one() {
        let mesh = mesh();
        let before = two_seas(&mesh, 100.0);
        let north = |c: usize| mesh.points[c][2] > 0.0;
        let full = volume(&mesh, &before, north, 100.0 + PLAIN);
        let more = volume(&mesh, &before, |c| !north(c), 50.0);
        let (after, _) = lay(&mesh, &before, pole(&mesh, 1.0), full + more);
        for c in (0..mesh.len()).filter(|&c| before[c] < SEA_LEVEL) {
            let expected = if north(c) { PLAIN } else { -50.0 };
            assert!((after[c] - expected).abs() < 0.1, "{} m", after[c]);
        }
        assert!((0..mesh.len()).all(|c| before[c] < SEA_LEVEL || after[c] == before[c]));
    }

    #[test]
    fn load_runs_down_to_the_deepest_floor_and_ponds_flat() {
        let mesh = mesh();
        // A shelf wider than the path along it, too shallow to take load, above a floor that falls away
        // to the far side of the planet.
        let mouth = pole(&mesh, 1.0);
        let before: Vec<f32> = mesh
            .points
            .iter()
            .map(|p| {
                if p[2] > -0.2 {
                    -60.0
                } else {
                    -4000.0 + 1000.0 * p[2] as f32
                }
            })
            .collect();
        let (after, laid) = lay(&mesh, &before, mouth, 50.0);
        let covered: Vec<usize> = (0..mesh.len()).filter(|&c| laid[c] > 0.0).collect();
        assert!(covered.len() > 20 && covered.contains(&pole(&mesh, -1.0)));
        let level = after[covered[0]];
        assert!(covered.iter().all(|&c| (after[c] - level).abs() < 0.01));
        assert!((0..mesh.len()).all(|c| laid[c] > 0.0 || before[c] >= level));
    }

    /// Without lower ground left, the rest levels the lowest ground, as a playa does.
    #[test]
    fn a_planet_without_room_buries_its_lowest_ground_evenly() {
        let mesh = mesh();
        let before = two_seas(&mesh, 10.0);
        let seas = volume(&mesh, &before, |_| true, 210.0);
        let (after, _) = lay(&mesh, &before, pole(&mesh, 1.0), seas);
        for c in 0..mesh.len() {
            let expected = if before[c] < SEA_LEVEL { 200.0 } else { 1000.0 };
            assert!((after[c] - expected).abs() < 0.1, "{} m", after[c]);
        }
    }

    #[test]
    fn a_rest_too_thin_to_lift_the_level_is_laid_all_the_same() {
        let mesh = mesh();
        for sea_level in [0.0, -500.0, -3000.0] {
            let before: Vec<f32> = two_seas(&mesh, 10.0)
                .iter()
                .map(|h| h + sea_level)
                .collect();
            let crust: Vec<u8> = (0..mesh.len()).map(mixed_crust).collect();
            let units = Units::new(1.0);
            let sea = |c: usize| before[c] < sea_level;
            let per_metre = |c: usize| mesh.area[c] / f64::from(units.sediment_lift(crust[c]));
            let seas: f64 = (0..mesh.len()).filter(|&c| sea(c)).map(per_metre).sum();
            let full = seas * f64::from(10.0 + PLAIN);
            for extra in [0.0, 1e-9, 1e-7, 1e-6, 1e-5, 1e-4, 1e-3, 1e-2] {
                let mut inflow = vec![0.0; mesh.len()];
                inflow[pole(&mesh, 1.0)] = full + extra;
                let mut laid = vec![0.0; mesh.len()];
                let plain = sea_level + PLAIN;
                let after = deposit(
                    &mesh, &before, sea_level, plain, &inflow, &crust, units, &mut laid,
                );
                let total: f64 = (0..mesh.len())
                    .map(|c| f64::from(laid[c]) * mesh.area[c])
                    .sum();
                let missing = total / (full + extra) - 1.0;
                assert!(missing.abs() < 1e-6, "{extra} extra: {missing} off");
                for c in 0..mesh.len() {
                    let expected = if sea(c) { plain } else { before[c] };
                    assert!((after[c] - expected).abs() < 0.1, "{} m", after[c]);
                }
            }
        }
    }

    #[test]
    fn a_river_fills_its_mouth_to_wave_base() {
        let mesh = mesh();
        let before = vec![-100.0; mesh.len()];
        let mouth = pole(&mesh, 1.0);
        let lift = Units::new(1.0).sediment_lift(mixed_crust(mouth));
        let load = mesh.area[mouth] * f64::from((100.0 - WAVE_BASE) / lift);
        let (after, _) = lay(&mesh, &before, mouth, load);
        assert!(
            (after[mouth] + WAVE_BASE).abs() < 0.01,
            "{} m",
            after[mouth]
        );
    }

    /// A hollow whose sill leads down to two pits, the deeper one partly filled since.
    #[test]
    fn a_full_hollow_spills_into_the_lower_of_two_pits() {
        let mesh = mesh();
        let sill = (0..mesh.len())
            .find(|&c| mesh.neighbors(c).len() == 6)
            .unwrap();
        let around: Vec<usize> = mesh.neighbors(sill).iter().map(|&j| j as usize).collect();
        let apart = |a: usize, b: usize| a != b && !mesh.neighbors(a).contains(&(b as u32));
        let hollow = around[0];
        let pits: Vec<usize> = around.into_iter().filter(|&c| apart(c, hollow)).collect();
        let deep = pits[0];
        let shallow = *pits.iter().find(|&&c| apart(c, deep)).unwrap();
        let mut before = vec![1000.0; mesh.len()];
        before[hollow] = -500.0;
        before[sill] = -400.0;
        before[deep] = -3000.0;
        before[shallow] = -2000.0;
        let per_metre = |_: usize| 1.0;
        let mut seabed = Seabed::new(&mesh, &before, PLAIN, &per_metre);
        for load in [100.0 + 2000.0, 500.0] {
            assert_eq!(seabed.settle(hollow, load), 0.0);
        }
        assert_eq!(seabed.surface(deep), -1000.0);
        assert_eq!(seabed.surface(shallow), -1500.0);
    }

    /// Many loads on rough ground: no pond stands above the plain or above lower ground it
    /// could still flow to, whatever order the ponds met in.
    #[test]
    fn many_loads_on_a_rough_floor_leave_no_heap() {
        let mesh = mesh();
        let key = crate::rng::Key::from_seed("rough");
        let before: Vec<f32> = (0..mesh.len())
            .map(|c| (-1500.0 + 2000.0 * key.unit(c as u64, 0, 0)) as f32)
            .collect();
        let per_metre = |c: usize| mesh.area[c];
        let mut seabed = Seabed::new(&mesh, &before, PLAIN, &per_metre);
        let mut laid = 0.0;
        for k in 0..400 {
            let c = (key.unit(k, 1, 0) * mesh.len() as f64) as usize;
            if before[c] >= PLAIN {
                continue;
            }
            let load = 8.0 * key.unit(k, 2, 0);
            assert_eq!(seabed.settle(c, load), 0.0);
            laid += load;
        }
        let mut after: Vec<f64> = before.iter().map(|&h| f64::from(h)).collect();
        seabed.for_each_deposit(|c, level| after[c] = level);
        let total: f64 = (0..mesh.len())
            .map(|c| (after[c] - f64::from(before[c])) * mesh.area[c])
            .sum();
        assert!((total / laid - 1.0).abs() < 1e-9, "{total} of {laid}");
        for c in 0..mesh.len() {
            assert!(after[c] >= f64::from(before[c]));
            if after[c] > f64::from(before[c]) {
                assert!(after[c] <= f64::from(PLAIN));
                for &j in mesh.neighbors(c) {
                    let (here, there) = (after[c], after[j as usize]);
                    // Lower ground next to a pond means the pond has reached its sill, over
                    // which the load runs on: the neighbour then lies in a pond of its own.
                    let own_pond = seabed.pond_of(j as usize).is_some();
                    assert!(there >= here - 1e-6 || own_pond, "{here} m above {there} m");
                }
            }
        }
    }
}
