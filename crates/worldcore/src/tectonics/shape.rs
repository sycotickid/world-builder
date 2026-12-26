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

/// How closely the continental crust is gathered: the length of its mean position vector over
/// that of one round continent of the same area. 1 for a single disk, 0 for crust spread
/// evenly; today's Earth scores ≈ 0.5 and Pangaea 0.73–0.81.
pub fn clustering(mesh: &SphereMesh, crust: &[u8]) -> f64 {
    let (mut sum, mut area) = ([0.0; 3], 0.0);
    for c in (0..mesh.len()).filter(|&c| is_cont(crust[c])) {
        sum = math::add(sum, math::scale(mesh.points[c], mesh.area[c]));
        area += mesh.area[c];
    }
    if area <= 0.0 {
        return 0.0;
    }
    math::len(sum) / area / (1.0 - area / (4.0 * math::PI)).max(1e-9)
}

/// How far the continents are gathered into one supercontinent. Unlike
/// [`ShapeMetrics::largest_share`] it does not count continents strung together by narrow necks. A
/// broad ring around a sea up to ≈ 70° across still passes as gathered; [`enclosed_sea`] tells.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Gathering {
    /// Share of the continental crust in the largest body whose parts are joined over at least
    /// four times `BODY_RIM_RAD` (≈ 500 km on Earth, with the cell between the rims).
    pub body_share: f64,
    /// [`clustering`] of the continental crust.
    pub clustering: f64,
}

/// Width (radians) of the rim taken off continents and seas before looking for bodies: ≈ 225 km on
/// Earth, two rings of the Draft mesh.
const BODY_RIM_RAD: f64 = 0.0353;
/// Values at which a supercontinent counts as gathered. In five published plate reconstructions
/// Pangaea reaches a body share of 0.86–0.98 and a clustering of 0.73–0.81, today's Earth
/// 0.50–0.76 and 0.50–0.52.
pub const GATHERED: Gathering = Gathering {
    body_share: 0.75,
    clustering: 0.70,
};
/// Values below either of which a gathered supercontinent counts as broken up.
pub const DISPERSED: Gathering = Gathering {
    body_share: 0.65,
    clustering: 0.65,
};
/// Gaps (Myr) shorter than this do not end a gathering.
pub const GATHERING_GAP_MYR: f64 = 50.0;

/// Measures how far the continental crust is gathered.
pub fn gathering(mesh: &SphereMesh, crust: &[u8]) -> Gathering {
    let is_land: Vec<bool> = crust.iter().map(|&code| is_cont(code)).collect();
    let total: f64 = (0..mesh.len())
        .filter(|&c| is_land[c])
        .map(|c| mesh.area[c])
        .sum();
    if total <= 0.0 {
        return Gathering::default();
    }
    Gathering {
        body_share: body_areas(mesh, &is_land).into_iter().fold(0.0, f64::max) / total,
        clustering: clustering(mesh, crust),
    }
}

/// Share of the planet covered by seas that continents cut off from the largest ocean, straits
/// narrower than ≈ 500 km on Earth counting as closed.
pub fn enclosed_sea(mesh: &SphereMesh, crust: &[u8]) -> f64 {
    let is_sea: Vec<bool> = crust.iter().map(|&code| !is_cont(code)).collect();
    let seas = body_areas(mesh, &is_sea);
    let largest = seas.iter().copied().fold(0.0, f64::max);
    (seas.iter().sum::<f64>() - largest) / (4.0 * math::PI)
}

/// Area of every part of a region that stays connected once a rim is stripped from the region's
/// edge, each with the rim beside it given back.
fn body_areas(mesh: &SphereMesh, is_inside: &[bool]) -> Vec<f64> {
    let rings = (BODY_RIM_RAD / mesh.spacing).round().max(1.0) as u32;
    let mut core = is_inside.to_vec();
    for _ in 0..rings {
        core = (0..mesh.len())
            .map(|c| core[c] && mesh.neighbors(c).iter().all(|&nb| core[nb as usize]))
            .collect();
    }
    let (mut body, bodies) = graph::components(mesh, |c| core[c]);
    for _ in 0..=rings {
        body = (0..mesh.len())
            .map(|c| {
                if body[c] != u32::MAX || !is_inside[c] {
                    return body[c];
                }
                let beside = mesh.neighbors(c).iter().map(|&nb| body[nb as usize]);
                beside.min().unwrap_or(u32::MAX)
            })
            .collect();
    }
    let mut area = vec![0.0; bodies.len()];
    for (c, &own) in body.iter().enumerate() {
        if own != u32::MAX {
            area[own as usize] += mesh.area[c];
        }
    }
    area
}

/// Gatherings of the continents along a sampled timeline.
#[derive(Clone, Debug, Default)]
pub struct GatheringCycle {
    episodes: Vec<(f64, f64)>,
    open: bool,
}

impl GatheringCycle {
    /// Records the state at `time_myr`, standing for the next `interval_myr`.
    pub fn record(&mut self, time_myr: f64, interval_myr: f64, now: &Gathering) {
        let level = if self.open { &DISPERSED } else { &GATHERED };
        self.open = now.body_share >= level.body_share && now.clustering >= level.clustering;
        if !self.open {
            return;
        }
        let end = time_myr + interval_myr;
        match self.episodes.last_mut() {
            Some(last) if time_myr - last.1 < GATHERING_GAP_MYR => last.1 = end,
            _ => self.episodes.push((time_myr, end)),
        }
    }

    /// Start and end (Myr) of every gathering, gaps under [`GATHERING_GAP_MYR`] joined.
    pub fn episodes(&self) -> &[(f64, f64)] {
        &self.episodes
    }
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

#[cfg(test)]
mod tests {
    use super::super::CrustType;
    use super::*;
    use crate::config::{Quality, WorldConfig};
    use crate::math::Vec3;
    use crate::rng::Key;

    fn draft_mesh() -> SphereMesh {
        let cells = crate::mesh::cells_for_quality(Quality::Draft);
        SphereMesh::build(cells, Key::from_seed("shape-tests"), 0.5, 1)
    }

    fn crust_where(mesh: &SphereMesh, is_land: impl Fn(Vec3) -> bool) -> Vec<u8> {
        mesh.points
            .iter()
            .map(|&point| match is_land(point) {
                true => CrustType::Continental as u8,
                false => CrustType::Oceanic as u8,
            })
            .collect()
    }

    fn within(point: Vec3, longitude: f64, radius: f64) -> bool {
        let center = [math::cos(longitude), math::sin(longitude), 0.0];
        math::dot(point, center) > math::cos(radius)
    }

    #[test]
    fn one_round_continent_is_fully_gathered_and_two_opposite_ones_are_not() {
        let mesh = draft_mesh();
        let one = gathering(&mesh, &crust_where(&mesh, |p| within(p, 0.0, 1.1)));
        assert!((one.body_share - 1.0).abs() < 1e-9, "{one:?}");
        assert!((one.clustering - 1.0).abs() < 0.01, "{one:?}");
        let two = gathering(
            &mesh,
            &crust_where(&mesh, |p| within(p, 0.0, 0.8) || within(p, math::PI, 0.8)),
        );
        assert!((two.body_share - 0.5).abs() < 0.02, "{two:?}");
        assert!(two.clustering < 0.02, "{two:?}");
        assert_eq!(
            gathering(&mesh, &crust_where(&mesh, |_| false)),
            Gathering::default()
        );
    }

    #[test]
    fn a_narrow_neck_joins_a_landmass_but_not_a_body() {
        let mesh = draft_mesh();
        let joined_by = |neck_km: f64| {
            let half = 0.5 * neck_km / WorldConfig::default().planet.radius_km();
            let crust = crust_where(&mesh, |p| {
                let between = p[2].abs() < half && p[0] > 0.0 && p[1] > 0.0;
                within(p, 0.0, 0.5) || within(p, 1.5, 0.5) || between
            });
            let landmass = shape_metrics(&mesh, &crust).largest_share;
            (landmass, gathering(&mesh, &crust).body_share)
        };
        let (landmass, body) = joined_by(420.0);
        assert!(landmass > 0.99 && body < 0.6, "{landmass} {body}");
        let (landmass, body) = joined_by(900.0);
        assert!(landmass > 0.99 && body > 0.99, "{landmass} {body}");
    }

    #[test]
    fn a_broad_ring_counts_as_gathered_but_shows_the_sea_it_encloses() {
        let mesh = draft_mesh();
        let ring_around = |sea_radius: f64, outer_radius: f64, strait_km: f64| {
            let half = 0.5 * strait_km / WorldConfig::default().planet.radius_km();
            crust_where(&mesh, |p| {
                let strait = p[1].abs() < half && p[0] > 0.0;
                p[2] < math::cos(sea_radius) && p[2] > math::cos(outer_radius) && !strait
            })
        };
        let cap = |radius: f64| 0.5 * (1.0 - math::cos(radius));
        for strait_km in [0.0, 350.0] {
            let ring = ring_around(0.61, 1.36, strait_km);
            let now = gathering(&mesh, &ring);
            assert!(
                now.body_share >= GATHERED.body_share && now.clustering >= GATHERED.clustering,
                "{now:?}"
            );
            let sea = enclosed_sea(&mesh, &ring);
            assert!(
                (sea / cap(0.61) - 1.0).abs() < 0.1,
                "{sea} by {strait_km} km"
            );
        }
        let wider = gathering(&mesh, &ring_around(0.79, 1.43, 0.0));
        assert!(wider.clustering < GATHERED.clustering, "{wider:?}");
        assert_eq!(enclosed_sea(&mesh, &ring_around(0.61, 1.36, 900.0)), 0.0);
        assert_eq!(
            enclosed_sea(&mesh, &crust_where(&mesh, |p| p[2] > 0.3)),
            0.0
        );
    }

    #[test]
    fn gatherings_need_both_measures_and_join_across_short_gaps() {
        let mut cycle = GatheringCycle::default();
        let whole = Gathering {
            body_share: 0.9,
            clustering: 0.75,
        };
        let string = Gathering {
            clustering: 0.4,
            ..whole
        };
        let loosening = Gathering {
            clustering: 0.67,
            ..whole
        };
        let swarm = Gathering {
            body_share: 0.6,
            ..whole
        };
        let timeline = [
            string, loosening, whole, loosening, string, whole, swarm, swarm, swarm, whole,
        ];
        for (index, now) in timeline.iter().enumerate() {
            cycle.record(20.0 * index as f64, 20.0, now);
        }
        assert_eq!(cycle.episodes(), [(40.0, 120.0), (180.0, 200.0)]);
    }

    #[test]
    fn a_gathering_starts_at_three_quarters_and_ends_under_two_thirds() {
        let gathered = |samples: &[(f64, f64)]| {
            let mut cycle = GatheringCycle::default();
            for (index, &(body_share, clustering)) in samples.iter().enumerate() {
                let now = Gathering {
                    body_share,
                    clustering,
                };
                cycle.record(100.0 * index as f64, 20.0, &now);
            }
            cycle.episodes().len()
        };
        assert_eq!(gathered(&[(0.74, 0.90), (0.90, 0.69)]), 0);
        assert_eq!(gathered(&[(0.76, 0.71)]), 1);
        assert_eq!(gathered(&[(0.76, 0.71), (0.66, 0.90), (0.90, 0.66)]), 3);
        assert_eq!(gathered(&[(0.76, 0.71), (0.64, 0.90)]), 1);
        assert_eq!(gathered(&[(0.76, 0.71), (0.90, 0.64)]), 1);
    }
}
