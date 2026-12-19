//! Tier A simulation mesh (SPEC §3.2): a spherical Delaunay triangulation of a jittered
//! Fibonacci lattice, and its Voronoi dual (one simulation cell per point).
//!
//! Construction: stereographic projection from one point, planar Delaunay (delaunator,
//! robust predicates, no transcendentals), then the convex-hull ring is closed with fan
//! triangles to the projection pole. All triangles are oriented counter-clockwise when
//! seen from outside the sphere.

use rayon::prelude::*;

use crate::math::{self, Vec3};
use crate::rng::Key;

#[derive(Clone, Debug)]
pub struct SphereMesh {
    /// Cell sites on the unit sphere.
    pub points: Vec<Vec3>,
    /// Delaunay triangles, CCW from outside.
    pub triangles: Vec<[u32; 3]>,
    /// Spherical circumcenters (= Voronoi vertices), one per triangle.
    pub circumcenters: Vec<Vec3>,
    /// CSR offsets shared by `nbr` and `tris` (a closed mesh has degree == incident triangles).
    pub off: Vec<u32>,
    /// Neighbours of each cell in CCW order. `nbr[k]` is the edge shared by `tris[k-1]` and `tris[k]`.
    pub nbr: Vec<u32>,
    /// Incident triangles of each cell in CCW order.
    pub tris: Vec<u32>,
    /// Voronoi cell areas in steradians (sum ≈ 4π).
    pub area: Vec<f64>,
    /// Mean angular spacing between sites (radians).
    pub spacing: f64,
    /// Nearest-cell hints on an equirectangular grid of `lookup_w × lookup_h` bins.
    lookup: Vec<u32>,
    lookup_w: usize,
    lookup_h: usize,
}

/// Minimum lookup grid height. Finer meshes get a proportionally finer grid (bins about
/// one cell spacing at the equator) so unhinted walks stay O(1) steps at any resolution.
const LOOKUP_MIN_H: usize = 256;

/// Cell counts for the quality presets (SPEC §3.2).
pub fn cells_for_quality(q: crate::config::Quality) -> usize {
    use crate::config::Quality::*;
    match q {
        Draft => 40_962,
        Standard => 163_842,
        High => 655_362,
        Ultra => 2_621_442,
    }
}

impl SphereMesh {
    /// Builds a mesh with `n` cells. `jitter` ∈ [0, 1] perturbs the lattice; `relax` Lloyd passes.
    pub fn build(n: usize, key: Key, jitter: f64, relax: u32) -> Self {
        assert!(n >= 12, "mesh needs at least 12 points");
        let mut points = fibonacci(n, key, jitter);
        let mut mesh = Self::from_points_inner(points.clone(), relax == 0);
        for i in 0..relax {
            points.par_iter_mut().enumerate().for_each(|(c, p)| {
                let mut acc = [0.0; 3];
                for &t in mesh.cell_tris(c) {
                    acc = math::add(acc, mesh.circumcenters[t as usize]);
                }
                *p = math::normalize(acc);
            });
            // Keep the projection pole stable so the triangulation stays well-conditioned.
            mesh = Self::from_points_inner(points.clone(), i + 1 == relax);
        }
        mesh
    }

    pub fn len(&self) -> usize {
        self.points.len()
    }

    pub fn is_empty(&self) -> bool {
        self.points.is_empty()
    }

    #[inline]
    pub fn neighbors(&self, c: usize) -> &[u32] {
        &self.nbr[self.off[c] as usize..self.off[c + 1] as usize]
    }

    #[inline]
    pub fn cell_tris(&self, c: usize) -> &[u32] {
        &self.tris[self.off[c] as usize..self.off[c + 1] as usize]
    }

    /// Builds the triangulation and adjacency for given unit-sphere sites.
    pub fn from_points(points: Vec<Vec3>) -> Self {
        Self::from_points_inner(points, true)
    }

    /// `full == false` skips the Voronoi areas and the lookup grid (an intermediate mesh
    /// that only feeds a Lloyd relaxation step).
    fn from_points_inner(points: Vec<Vec3>, full: bool) -> Self {
        let n = points.len();
        let triangles = triangulate(&points);
        let circumcenters: Vec<Vec3> = triangles
            .par_iter()
            .map(|t| {
                let (a, b, c) = (
                    points[t[0] as usize],
                    points[t[1] as usize],
                    points[t[2] as usize],
                );
                math::normalize(math::cross(math::sub(b, a), math::sub(c, a)))
            })
            .collect();

        // CSR of incident triangles, each vertex's triangles in ascending index order:
        // (vertex, triangle) pairs sorted in parallel (unique keys, fixed result).
        let mut pairs: Vec<u64> = triangles
            .par_iter()
            .enumerate()
            .flat_map_iter(|(ti, t)| t.iter().map(move |&v| (u64::from(v) << 32) | ti as u64))
            .collect();
        pairs.par_sort_unstable();
        let off: Vec<u32> = (0..=n)
            .into_par_iter()
            .map(|v| pairs.partition_point(|&p| (p >> 32) < v as u64) as u32)
            .collect();
        let raw_tris: Vec<u32> = pairs.par_iter().map(|&p| p as u32).collect();
        drop(pairs);

        // Order incident triangles CCW around each vertex by chaining shared edges:
        // for vertex a, tri (a, nx, pv) is followed by the tri whose `nx` equals this `pv`.
        let rot = |t: &[u32; 3], a: u32| -> (u32, u32) {
            if t[0] == a {
                (t[1], t[2])
            } else if t[1] == a {
                (t[2], t[0])
            } else {
                (t[0], t[1])
            }
        };
        // Vertices are processed in blocks that own contiguous slot ranges (reordered in
        // place, no per-vertex allocation).
        let mut tris = raw_tris;
        let mut nbr = vec![0u32; tris.len()];
        const BLOCK: usize = 4096;
        type Part<'a> = (usize, usize, &'a mut [u32], &'a mut [u32]);
        let mut parts: Vec<Part> = Vec::with_capacity(n.div_ceil(BLOCK));
        {
            let (mut tr, mut nr) = (&mut tris[..], &mut nbr[..]);
            for a0 in (0..n).step_by(BLOCK) {
                let a1 = (a0 + BLOCK).min(n);
                let len = (off[a1] - off[a0]) as usize;
                let (x, r) = std::mem::take(&mut tr).split_at_mut(len);
                tr = r;
                let (y, r) = std::mem::take(&mut nr).split_at_mut(len);
                nr = r;
                parts.push((a0, a1, x, y));
            }
        }
        parts.into_par_iter().for_each(|(a0, a1, tr, nr)| {
            let base = off[a0] as usize;
            let mut local = Vec::new();
            for a in a0..a1 {
                let (s, e) = (off[a] as usize - base, off[a + 1] as usize - base);
                local.clear();
                local.extend_from_slice(&tr[s..e]);
                // Deterministic start: the incident triangle with the smallest index.
                let mut cur = *local.iter().min().expect("vertex without triangles");
                for k in 0..(e - s) {
                    let (nx, pv) = rot(&triangles[cur as usize], a as u32);
                    tr[s + k] = cur;
                    nr[s + k] = nx;
                    if k + 1 < e - s {
                        cur = *local
                            .iter()
                            .find(|&&t| rot(&triangles[t as usize], a as u32).0 == pv)
                            .expect("non-manifold triangulation");
                    }
                }
            }
        });

        // Voronoi cell areas: fan of spherical triangles (site, cc_k, cc_k+1).
        let area: Vec<f64> = (0..if full { n } else { 0 })
            .into_par_iter()
            .map(|c| {
                let p = points[c];
                let ts = &tris[off[c] as usize..off[c + 1] as usize];
                let mut ar = 0.0;
                for k in 0..ts.len() {
                    let a = circumcenters[ts[k] as usize];
                    let b = circumcenters[ts[(k + 1) % ts.len()] as usize];
                    ar += spherical_triangle_area(p, a, b);
                }
                ar
            })
            .collect();

        let spacing = math::sqrt(4.0 * math::PI / n as f64);
        let mut mesh = SphereMesh {
            points,
            triangles,
            circumcenters,
            off,
            nbr,
            tris,
            area,
            spacing,
            lookup: Vec::new(),
            lookup_w: 0,
            lookup_h: 0,
        };
        if full {
            mesh.build_lookup();
        }
        mesh
    }

    fn build_lookup(&mut self) {
        let h = LOOKUP_MIN_H.max(math::sqrt(self.len() as f64 / 2.0) as usize);
        let w = 2 * h;
        let lat = |y: usize| 90.0 - (y as f64 + 0.5) * 180.0 / h as f64;
        let lon = |x: usize| (x as f64 + 0.5) * 360.0 / w as f64 - 180.0;
        // Each row walks left to right starting from the first bin of the row above;
        // resolving the first column serially makes the rows independent.
        let mut first = Vec::with_capacity(h);
        let mut hint = 0u32;
        for y in 0..h {
            hint = self.walk(math::from_lat_lon(lat(y), lon(0)), hint);
            first.push(hint);
        }
        let mut lookup = vec![0u32; w * h];
        lookup
            .par_chunks_mut(w)
            .zip(first.par_iter())
            .enumerate()
            .for_each(|(y, (row, &f))| {
                let mut hint = f;
                row[0] = f;
                for (x, v) in row.iter_mut().enumerate().skip(1) {
                    hint = self.walk(math::from_lat_lon(lat(y), lon(x)), hint);
                    *v = hint;
                }
            });
        self.lookup = lookup;
        self.lookup_w = w;
        self.lookup_h = h;
    }

    /// Greedy walk on the Delaunay graph; converges to the nearest site.
    pub fn walk(&self, p: Vec3, start: u32) -> u32 {
        let mut cur = start as usize;
        let mut best = math::dot(self.points[cur], p);
        loop {
            let mut next = cur;
            for &nb in self.neighbors(cur) {
                let d = math::dot(self.points[nb as usize], p);
                if d > best {
                    best = d;
                    next = nb as usize;
                }
            }
            if next == cur {
                return cur as u32;
            }
            cur = next;
        }
    }

    /// Coarse starting cell for a position (lat/lon grid lookup).
    pub fn lookup_hint(&self, p: Vec3) -> u32 {
        let (lat, lon) = math::to_lat_lon(p);
        let (w, h) = (self.lookup_w, self.lookup_h);
        let y = (((90.0 - lat) / 180.0 * h as f64) as usize).min(h - 1);
        let x = (((lon + 180.0) / 360.0 * w as f64) as usize).min(w - 1);
        self.lookup[y * w + x]
    }

    /// Nearest cell to `p`. Pass the previous result as `hint` for coherent queries, or `None`.
    pub fn nearest(&self, p: Vec3, hint: Option<u32>) -> u32 {
        self.walk(p, hint.unwrap_or_else(|| self.lookup_hint(p)))
    }

    /// Delaunay triangle containing `p` and barycentric weights for its vertices.
    /// Returns `(vertices, weights, nearest_cell)`.
    pub fn locate(&self, p: Vec3, hint: Option<u32>) -> ([u32; 3], [f64; 3], u32) {
        let c = self.nearest(p, hint);
        let check = |cell: u32| -> Option<([u32; 3], [f64; 3])> {
            for &t in self.cell_tris(cell as usize) {
                let tri = self.triangles[t as usize];
                let (a, b, cc) = (
                    self.points[tri[0] as usize],
                    self.points[tri[1] as usize],
                    self.points[tri[2] as usize],
                );
                let wa = math::dot(math::cross(b, cc), p);
                let wb = math::dot(math::cross(cc, a), p);
                let wc = math::dot(math::cross(a, b), p);
                if wa >= -1e-15 && wb >= -1e-15 && wc >= -1e-15 {
                    let s = wa + wb + wc;
                    if s > 0.0 {
                        return Some((tri, [wa / s, wb / s, wc / s]));
                    }
                }
            }
            None
        };
        if let Some((t, w)) = check(c) {
            return (t, w, c);
        }
        for &nb in self.neighbors(c as usize) {
            if let Some((t, w)) = check(nb) {
                return (t, w, c);
            }
        }
        ([c, c, c], [1.0, 0.0, 0.0], c)
    }

    /// Barycentric interpolation of a per-cell field at `p`.
    pub fn sample(&self, field: &[f32], p: Vec3, hint: Option<u32>) -> (f32, u32) {
        let (t, w, c) = self.locate(p, hint);
        let v = f64::from(field[t[0] as usize]) * w[0]
            + f64::from(field[t[1] as usize]) * w[1]
            + f64::from(field[t[2] as usize]) * w[2];
        (v as f32, c)
    }

    /// Great-circle distance between two cells in radians.
    #[inline]
    pub fn dist(&self, a: usize, b: usize) -> f64 {
        math::angle(self.points[a], self.points[b])
    }
}

/// Jittered Fibonacci lattice with `n` points.
pub fn fibonacci(n: usize, key: Key, jitter: f64) -> Vec<Vec3> {
    let golden = math::PI * (3.0 - math::sqrt(5.0));
    let spacing = math::sqrt(4.0 * math::PI / n as f64);
    (0..n)
        .into_par_iter()
        .map(|i| {
            let z = 1.0 - 2.0 * (i as f64 + 0.5) / n as f64;
            let r = math::sqrt(1.0 - z * z);
            let th = golden * i as f64;
            let p = [r * math::cos(th), r * math::sin(th), z];
            if jitter <= 0.0 {
                return p;
            }
            let (e, nn) = math::tangent_basis(p);
            let a = key.signed(i as u64, 0, 0) * 0.5 * jitter * spacing;
            let b = key.signed(i as u64, 1, 0) * 0.5 * jitter * spacing;
            math::normalize(math::add(
                p,
                math::add(math::scale(e, a), math::scale(nn, b)),
            ))
        })
        .collect()
}

fn triangulate(points: &[Vec3]) -> Vec<[u32; 3]> {
    let n = points.len();
    let pole = points[n - 1];
    let (u, v) = math::tangent_basis(pole);
    let proj: Vec<delaunator::Point> = points[..n - 1]
        .par_iter()
        .map(|&q| {
            let d = 1.0 - math::dot(q, pole);
            delaunator::Point {
                x: math::dot(q, u) / d,
                y: math::dot(q, v) / d,
            }
        })
        .collect();
    let t = delaunator::triangulate(&proj);
    let mut tris: Vec<[u32; 3]> = t
        .triangles
        .as_chunks::<3>()
        .0
        .iter()
        .map(|c| [c[0] as u32, c[1] as u32, c[2] as u32])
        .collect();
    let h = t.hull.len();
    for i in 0..h {
        tris.push([t.hull[i] as u32, t.hull[(i + 1) % h] as u32, (n - 1) as u32]);
    }
    tris.par_iter_mut().for_each(|tri| {
        let (a, b, c) = (
            points[tri[0] as usize],
            points[tri[1] as usize],
            points[tri[2] as usize],
        );
        let nrm = math::cross(math::sub(b, a), math::sub(c, a));
        if math::dot(nrm, math::add(math::add(a, b), c)) < 0.0 {
            tri.swap(1, 2);
        }
    });
    tris
}

/// Area of the spherical triangle (a, b, c) on the unit sphere (Van Oosterom–Strackee).
pub fn spherical_triangle_area(a: Vec3, b: Vec3, c: Vec3) -> f64 {
    let num = math::dot(a, math::cross(b, c)).abs();
    let den = 1.0 + math::dot(a, b) + math::dot(b, c) + math::dot(c, a);
    2.0 * math::atan2(num, den)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mesh(n: usize) -> SphereMesh {
        SphereMesh::build(n, Key::from_seed("mesh-test"), 0.4, 1)
    }

    #[test]
    fn topology_is_closed_sphere() {
        let m = mesh(2562);
        assert_eq!(m.triangles.len(), 2 * m.len() - 4, "Euler characteristic");
        let total: f64 = m.area.iter().sum();
        assert!((total - 4.0 * math::PI).abs() < 1e-6, "area {total}");
        for c in 0..m.len() {
            assert!(m.neighbors(c).len() >= 3);
            for &nb in m.neighbors(c) {
                assert!(
                    m.neighbors(nb as usize).contains(&(c as u32)),
                    "adjacency symmetric"
                );
            }
        }
    }

    #[test]
    fn locate_finds_containing_triangle() {
        let m = mesh(2562);
        let k = Key::from_seed("probe");
        let mut rng = k.rng();
        for _ in 0..2000 {
            let p = rng.unit_vector();
            let (_, w, c) = m.locate(p, None);
            assert!(w.iter().all(|&x| x >= -1e-9), "weights {w:?}");
            // nearest must be a true nearest neighbour
            let brute = (0..m.len())
                .max_by(|&a, &b| math::dot(m.points[a], p).total_cmp(&math::dot(m.points[b], p)))
                .unwrap();
            assert_eq!(
                math::dot(m.points[c as usize], p),
                math::dot(m.points[brute], p)
            );
        }
    }

    #[test]
    fn deterministic() {
        let a = mesh(1000);
        let b = mesh(1000);
        assert_eq!(a.points, b.points);
        assert_eq!(a.triangles, b.triangles);
    }
}
