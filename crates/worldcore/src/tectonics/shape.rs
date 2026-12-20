//! Continental shape diagnostics (SPEC §6.2 "Continental coherence"): how compact the
//! continental crust is. Used by QA examples and the long-run regression test to catch
//! continents degrading into thin strips ("spaghettification") over billions of years.

use crate::graph;
use crate::math;
use crate::mesh::SphereMesh;

use super::is_cont;

/// Shape statistics of a continental-crust mask.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ShapeMetrics {
    /// Continental crust share of the sphere.
    pub cont_frac: f64,
    /// Continental fragments of at least 0.5 % of the continental area.
    pub fragments: u32,
    /// Fragments of at least 5 % of the continental area.
    pub major: u32,
    /// Largest fragment's share of the continental area.
    pub largest_share: f64,
    /// Area-weighted isoperimetric quotient of the fragments (spherical `(4πA − A²)/P²`;
    /// a disk on the cell lattice scores ≈ 0.6, a strip ≈ 0.1).
    pub ipq: f64,
    /// Share of continental area whose whole two-ring neighbourhood is continental
    /// (crust that survives a morphological opening of radius 2 cells).
    pub core_frac: f64,
    /// Share of continental cells with fewer than 10 continental cells in their two-ring.
    pub thin_frac: f64,
    /// Area-weighted mean distance inland from the nearest ocean cell (cells).
    pub depth: f64,
    /// Share of continental area at least 5 cells (≈ 550 km on the Draft mesh) inland.
    pub deep_frac: f64,
    /// Area-weighted mean depth of each fragment relative to an equal-area disk's
    /// (≈ 1 for round continents on the lattice, ≈ 0.3 for long strips), independent of
    /// how many fragments there are.
    pub fatness: f64,
}

/// Shape statistics of the cells where `cont` holds.
pub fn shape_metrics_by(mesh: &SphereMesh, cont: impl Fn(usize) -> bool) -> ShapeMetrics {
    let n = mesh.len();
    let total: f64 = mesh.area.iter().sum();
    let is_c: Vec<bool> = (0..n).map(&cont).collect();
    let cont_area: f64 = (0..n).filter(|&c| is_c[c]).map(|c| mesh.area[c]).sum();
    if cont_area <= 0.0 {
        return ShapeMetrics::default();
    }
    // Hexagonal Voronoi edge length for the mean cell area.
    let edge = math::sqrt(2.0 * (total / n as f64) / (3.0 * math::sqrt(3.0)));
    let (_, comps) = graph::components(mesh, |c| is_c[c]);
    let mut m = ShapeMetrics {
        cont_frac: cont_area / total,
        ..Default::default()
    };
    let (mut ipq_w, mut ipq_a) = (0.0, 0.0);
    for comp in &comps {
        let a: f64 = comp.iter().map(|&c| mesh.area[c as usize]).sum();
        let share = a / cont_area;
        m.largest_share = m.largest_share.max(share);
        if share < 0.005 {
            continue;
        }
        m.fragments += 1;
        if share >= 0.05 {
            m.major += 1;
        }
        let edges = comp
            .iter()
            .map(|&c| {
                mesh.neighbors(c as usize)
                    .iter()
                    .filter(|&&nb| !is_c[nb as usize])
                    .count()
            })
            .sum::<usize>() as f64;
        let p = edges * edge;
        if p > 0.0 {
            let q = ((4.0 * math::PI * a - a * a) / (p * p)).clamp(0.0, 1.0);
            ipq_w += q * a;
            ipq_a += a;
        }
    }
    m.ipq = if ipq_a > 0.0 { ipq_w / ipq_a } else { 0.0 };
    let (mut core, mut thin, mut k) = (0.0, 0usize, 0usize);
    let mut ring: Vec<u32> = Vec::with_capacity(24);
    for c in 0..n {
        if !is_c[c] {
            continue;
        }
        k += 1;
        ring.clear();
        for &a in mesh.neighbors(c) {
            ring.push(a);
            for &b in mesh.neighbors(a as usize) {
                ring.push(b);
            }
        }
        ring.sort_unstable();
        ring.dedup();
        let mut cc = 0usize;
        let mut all = true;
        for &r in &ring {
            if r as usize == c {
                continue;
            }
            if is_c[r as usize] {
                cc += 1;
            } else {
                all = false;
            }
        }
        if all {
            core += mesh.area[c];
        }
        if cc < 10 {
            thin += 1;
        }
    }
    m.core_frac = core / cont_area;
    // Distance inland (cells, through continental crust) from the nearest ocean cell.
    let mut d = vec![u32::MAX; n];
    let mut frontier: Vec<usize> = (0..n).filter(|&c| !is_c[c]).collect();
    for &c in &frontier {
        d[c] = 0;
    }
    let mut k_d = 0;
    while !frontier.is_empty() {
        k_d += 1;
        let mut next = Vec::new();
        for &c in &frontier {
            for &nb in mesh.neighbors(c) {
                let nb = nb as usize;
                if d[nb] == u32::MAX {
                    d[nb] = k_d;
                    next.push(nb);
                }
            }
        }
        frontier = next;
    }
    let (mut dsum, mut deep) = (0.0, 0.0);
    for c in 0..n {
        if is_c[c] && d[c] != u32::MAX {
            dsum += f64::from(d[c]) * mesh.area[c];
            if d[c] >= 5 {
                deep += mesh.area[c];
            }
        }
    }
    m.depth = dsum / cont_area;
    m.deep_frac = deep / cont_area;
    // Fatness: each fragment's mean depth against an equal-area disk's (radius / 3).
    let (mut fat_w, mut fat_a) = (0.0, 0.0);
    for comp in &comps {
        let a: f64 = comp.iter().map(|&c| mesh.area[c as usize]).sum();
        if a / cont_area < 0.005 {
            continue;
        }
        let dm: f64 = comp
            .iter()
            .map(|&c| f64::from(d[c as usize]) * mesh.area[c as usize])
            .sum::<f64>()
            / a;
        let r_cells = math::sqrt(a / math::PI) / mesh.spacing;
        fat_w += dm / (r_cells / 3.0).max(1.0) * a;
        fat_a += a;
    }
    m.fatness = if fat_a > 0.0 { fat_w / fat_a } else { 0.0 };
    m.thin_frac = thin as f64 / k.max(1) as f64;
    m
}

/// Shape statistics of the continental crust (`crust` codes per cell).
pub fn shape_metrics(mesh: &SphereMesh, crust: &[u8]) -> ShapeMetrics {
    shape_metrics_by(mesh, |c| is_cont(crust[c]))
}

/// Largest-landmass share of the continental crust at which a supercontinent counts as
/// assembled: about three quarters of the continental crust (Meert 2012).
pub const ASSEMBLED_SHARE: f64 = 0.75;
/// Share below which an assembled supercontinent counts as broken up. The gap to
/// [`ASSEMBLED_SHARE`] keeps a sliver rifting off and re-docking from counting as a new cycle.
pub const BROKEN_UP_SHARE: f64 = 0.65;
/// Gap (Myr) within which a supercontinent that broke up and re-assembled counts as the
/// same one: assembling Pangaea took ≈ 100 Myr of successive collisions.
pub const REDOCKING_MYR: f64 = 100.0;
/// Largest-landmass share below which the continents count as dispersed for the shape check.
pub const DISPERSED_SHARE: f64 = 0.6;

/// Supercontinent episodes along a sampled timeline.
#[derive(Clone, Debug, Default)]
pub struct SupercontinentCycle {
    episodes: Vec<(f64, f64)>,
    open: Option<f64>,
    sampled_myr: f64,
    dispersed_fatness: Vec<f64>,
}

/// Cadence statistics of a [`SupercontinentCycle`].
#[derive(Clone, Debug, Default)]
pub struct CycleSummary {
    pub assemblies: usize,
    /// Assembly times (Myr).
    pub starts: Vec<f64>,
    /// Time each supercontinent stayed assembled (Myr; the last one may be cut by the end).
    pub tenures: Vec<f64>,
    /// Shortest time between two successive assemblies (Myr; infinite with fewer than two).
    pub min_spacing: f64,
    /// Share of the sampled time spent assembled.
    pub assembled_share: f64,
    pub dispersed_fatness_min: f64,
    pub dispersed_fatness_mean: f64,
}

impl CycleSummary {
    /// Times between successive assemblies (Myr).
    pub fn spacings(&self) -> Vec<f64> {
        self.starts.windows(2).map(|w| w[1] - w[0]).collect()
    }
}

impl SupercontinentCycle {
    /// Records the shape at `time_myr`, standing for the next `interval_myr`.
    pub fn record(&mut self, time_myr: f64, interval_myr: f64, metrics: &ShapeMetrics) {
        let share = metrics.largest_share;
        match self.open {
            None if share >= ASSEMBLED_SHARE => self.open = Some(time_myr),
            Some(start) if share < BROKEN_UP_SHARE => {
                self.episodes.push((start, time_myr));
                self.open = None;
            }
            _ => {}
        }
        if self.open.is_none() && share < DISPERSED_SHARE {
            self.dispersed_fatness.push(metrics.fatness);
        }
        self.sampled_myr = time_myr + interval_myr;
    }

    pub fn summary(&self) -> CycleSummary {
        let mut closed = self.episodes.clone();
        if let Some(start) = self.open {
            closed.push((start, self.sampled_myr));
        }
        let mut episodes: Vec<(f64, f64)> = Vec::new();
        for episode in closed {
            match episodes.last_mut() {
                Some(last) if episode.0 - last.1 < REDOCKING_MYR => last.1 = episode.1,
                _ => episodes.push(episode),
            }
        }
        let starts: Vec<f64> = episodes.iter().map(|e| e.0).collect();
        let tenures: Vec<f64> = episodes.iter().map(|e| e.1 - e.0).collect();
        let min_spacing = starts
            .windows(2)
            .map(|w| w[1] - w[0])
            .fold(f64::INFINITY, f64::min);
        let fatness = &self.dispersed_fatness;
        CycleSummary {
            assemblies: episodes.len(),
            assembled_share: tenures.iter().sum::<f64>() / self.sampled_myr.max(1e-9),
            starts,
            tenures,
            min_spacing,
            dispersed_fatness_min: fatness.iter().copied().fold(f64::INFINITY, f64::min),
            dispersed_fatness_mean: fatness.iter().sum::<f64>() / fatness.len().max(1) as f64,
        }
    }
}
