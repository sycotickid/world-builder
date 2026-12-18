//! Finite-volume geometry on the Voronoi mesh (edge lengths, gradient stencils, divergence,
//! curl) and the coarse "climate grid" with its remapping to the world mesh.

use std::sync::Arc;

use rayon::prelude::*;

use crate::math::{self, Vec3};
use crate::mesh::SphereMesh;
use crate::rng::Key;

/// Cells of the coarse grid that carries the EBM, pressure and ocean solvers.
pub const GRID_CELLS: usize = 10_242;

/// Per-mesh geometry cache. Vectors are on the unit sphere; per-radian derivatives must be
/// divided by the planet radius (m) for physical units.
pub struct Geo<'m> {
    pub mesh: &'m SphereMesh,
    /// Latitude (radians).
    pub lat: Vec<f64>,
    /// Longitude (degrees, −180..180).
    pub lon_deg: Vec<f64>,
    pub east: Vec<Vec3>,
    pub north: Vec<Vec3>,
    /// Per CSR slot: diffusion weight ℓ/d (Voronoi edge length over centre distance).
    pub kw: Vec<f64>,
    /// Per CSR slot: Voronoi edge length (radians).
    pub edge: Vec<f64>,
    /// Per CSR slot: unit tangent at the cell pointing to the neighbour.
    pub dir: Vec<Vec3>,
    /// Per CSR slot: least-squares gradient coefficients (east, north), per radian.
    pub gc: Vec<[f64; 2]>,
    /// Σ kw per cell.
    pub kw_sum: Vec<f64>,
}

struct CellGeo {
    kw: Vec<f64>,
    edge: Vec<f64>,
    dir: Vec<Vec3>,
    gc: Vec<[f64; 2]>,
}

impl<'m> Geo<'m> {
    pub fn new(mesh: &'m SphereMesh) -> Self {
        let n = mesh.len();
        let cells: Vec<CellGeo> = (0..n)
            .into_par_iter()
            .map(|c| {
                let p = mesh.points[c];
                let (e, no) = math::tangent_basis(p);
                let nb = mesh.neighbors(c);
                let ts = mesh.cell_tris(c);
                let deg = nb.len();
                let mut cg = CellGeo {
                    kw: Vec::with_capacity(deg),
                    edge: Vec::with_capacity(deg),
                    dir: Vec::with_capacity(deg),
                    gc: Vec::with_capacity(deg),
                };
                let mut disp = Vec::with_capacity(deg);
                let (mut sxx, mut sxy, mut syy) = (0.0, 0.0, 0.0);
                for k in 0..deg {
                    let j = nb[k] as usize;
                    // Triangle k is (c, nb[k], nb[k+1]); k−1 is (c, nb[k−1], nb[k]).
                    let a = mesh.circumcenters[ts[(k + deg - 1) % deg] as usize];
                    let b = mesh.circumcenters[ts[k] as usize];
                    let l = math::angle(a, b);
                    let d = mesh.dist(c, j).max(1e-9);
                    let q = mesh.points[j];
                    let t = math::sub(q, math::scale(p, math::dot(q, p)));
                    let t = math::normalize(t);
                    cg.kw.push(l / d);
                    cg.edge.push(l);
                    cg.dir.push(t);
                    let dx = [d * math::dot(t, e), d * math::dot(t, no)];
                    let w = 1.0 / (d * d);
                    sxx += w * dx[0] * dx[0];
                    sxy += w * dx[0] * dx[1];
                    syy += w * dx[1] * dx[1];
                    disp.push((dx, w));
                }
                let det = sxx * syy - sxy * sxy;
                let inv = if det.abs() > 1e-30 {
                    [syy / det, -sxy / det, sxx / det]
                } else {
                    [0.0; 3]
                };
                for (dx, w) in disp {
                    cg.gc.push([
                        w * (inv[0] * dx[0] + inv[1] * dx[1]),
                        w * (inv[1] * dx[0] + inv[2] * dx[1]),
                    ]);
                }
                cg
            })
            .collect();
        let mut g = Geo {
            mesh,
            lat: Vec::with_capacity(n),
            lon_deg: Vec::with_capacity(n),
            east: Vec::with_capacity(n),
            north: Vec::with_capacity(n),
            kw: Vec::with_capacity(mesh.nbr.len()),
            edge: Vec::with_capacity(mesh.nbr.len()),
            dir: Vec::with_capacity(mesh.nbr.len()),
            gc: Vec::with_capacity(mesh.nbr.len()),
            kw_sum: Vec::with_capacity(n),
        };
        for (c, cg) in cells.into_iter().enumerate() {
            let p = mesh.points[c];
            let (la, lo) = math::to_lat_lon(p);
            let (e, no) = math::tangent_basis(p);
            g.lat.push(la.to_radians());
            g.lon_deg.push(lo);
            g.east.push(e);
            g.north.push(no);
            g.kw_sum.push(cg.kw.iter().sum());
            g.kw.extend(cg.kw);
            g.edge.extend(cg.edge);
            g.dir.extend(cg.dir);
            g.gc.extend(cg.gc);
        }
        g
    }

    pub fn is_empty(&self) -> bool {
        self.lat.is_empty()
    }

    pub fn len(&self) -> usize {
        self.lat.len()
    }

    #[inline]
    pub fn slots(&self, c: usize) -> std::ops::Range<usize> {
        self.mesh.off[c] as usize..self.mesh.off[c + 1] as usize
    }

    /// Gradient (east, north) per radian of a scalar field.
    #[inline]
    pub fn grad(&self, f: &[f64], c: usize) -> [f64; 2] {
        let fc = f[c];
        let mut g = [0.0, 0.0];
        for s in self.slots(c) {
            let df = f[self.mesh.nbr[s] as usize] - fc;
            g[0] += self.gc[s][0] * df;
            g[1] += self.gc[s][1] * df;
        }
        g
    }

    #[inline]
    pub fn to3(&self, c: usize, v: [f64; 2]) -> Vec3 {
        math::add(
            math::scale(self.east[c], v[0]),
            math::scale(self.north[c], v[1]),
        )
    }

    #[inline]
    pub fn to2(&self, c: usize, v: Vec3) -> [f64; 2] {
        [math::dot(v, self.east[c]), math::dot(v, self.north[c])]
    }

    /// Divergence (per radian) of a tangent vector field given as 3D vectors.
    #[inline]
    pub fn div(&self, u: &[Vec3], c: usize) -> f64 {
        let mut s = 0.0;
        for k in self.slots(c) {
            let j = self.mesh.nbr[k] as usize;
            let m = math::scale(math::add(u[c], u[j]), 0.5);
            s += self.edge[k] * math::dot(m, self.dir[k]);
        }
        s / self.mesh.area[c]
    }

    /// Vertical curl (per radian, counter-clockwise positive seen from outside).
    #[inline]
    pub fn curl(&self, u: &[Vec3], c: usize) -> f64 {
        let p = self.mesh.points[c];
        let mut s = 0.0;
        for k in self.slots(c) {
            let j = self.mesh.nbr[k] as usize;
            let m = math::scale(math::add(u[c], u[j]), 0.5);
            s += self.edge[k] * math::dot(m, math::cross(p, self.dir[k]));
        }
        s / self.mesh.area[c]
    }

    /// Diffusive smoothing passes (`f ← f + rate·∇²f`-like neighbour averaging).
    pub fn smooth(&self, f: &mut Vec<f64>, passes: usize, mask: Option<&[bool]>) {
        for _ in 0..passes {
            let next: Vec<f64> = (0..self.len())
                .into_par_iter()
                .map(|c| {
                    if mask.is_some_and(|m| !m[c]) {
                        return f[c];
                    }
                    let (mut s, mut w) = (0.0, 0.0);
                    for k in self.slots(c) {
                        let j = self.mesh.nbr[k] as usize;
                        if mask.is_some_and(|m| !m[j]) {
                            continue;
                        }
                        s += self.kw[k] * f[j];
                        w += self.kw[k];
                    }
                    if w > 0.0 {
                        0.5 * f[c] + 0.5 * s / w
                    } else {
                        f[c]
                    }
                })
                .collect();
            *f = next;
        }
    }

    /// Area-weighted mean (sequential sum: deterministic).
    pub fn mean(&self, f: &[f64]) -> f64 {
        let (mut s, mut w) = (0.0, 0.0);
        for (c, &v) in f.iter().enumerate() {
            s += v * self.mesh.area[c];
            w += self.mesh.area[c];
        }
        s / w
    }
}

/// Coarse→fine interpolation.
pub enum Remap {
    Identity,
    Bary(Vec<([u32; 3], [f64; 3])>),
}

/// The coarse climate grid with its mapping onto the world mesh.
pub struct Grid {
    pub mesh: Arc<SphereMesh>,
    /// Nearest coarse cell for each fine cell.
    pub fine_to_coarse: Vec<u32>,
    pub remap: Remap,
}

impl Grid {
    pub fn new(fine: &Arc<SphereMesh>, key: Key) -> Self {
        if fine.len() <= GRID_CELLS {
            return Self {
                mesh: fine.clone(),
                fine_to_coarse: (0..fine.len() as u32).collect(),
                remap: Remap::Identity,
            };
        }
        let mesh = Arc::new(SphereMesh::build(GRID_CELLS, key, 0.5, 1));
        let located: Vec<([u32; 3], [f64; 3], u32)> = fine
            .points
            .par_iter()
            .map(|&p| mesh.locate(p, None))
            .collect();
        let fine_to_coarse = located.iter().map(|l| l.2).collect();
        let remap = Remap::Bary(located.into_iter().map(|(t, w, _)| (t, w)).collect());
        Self {
            mesh,
            fine_to_coarse,
            remap,
        }
    }

    pub fn is_identity(&self) -> bool {
        matches!(self.remap, Remap::Identity)
    }

    /// Interpolates a coarse field onto the fine mesh.
    pub fn to_fine(&self, f: &[f64]) -> Vec<f64> {
        match &self.remap {
            Remap::Identity => f.to_vec(),
            Remap::Bary(v) => v
                .par_iter()
                .map(|(t, w)| {
                    f[t[0] as usize] * w[0] + f[t[1] as usize] * w[1] + f[t[2] as usize] * w[2]
                })
                .collect(),
        }
    }

    /// Interpolates a coarse 3D vector field onto the fine mesh (not re-projected).
    pub fn to_fine3(&self, f: &[Vec3]) -> Vec<Vec3> {
        match &self.remap {
            Remap::Identity => f.to_vec(),
            Remap::Bary(v) => v
                .par_iter()
                .map(|(t, w)| {
                    let mut o = [0.0; 3];
                    for k in 0..3 {
                        o = math::add(o, math::scale(f[t[k] as usize], w[k]));
                    }
                    o
                })
                .collect(),
        }
    }

    /// Area-weighted aggregation of a fine field onto the coarse grid. Coarse cells that
    /// received no fine cell take the value of the fine cell nearest to them.
    pub fn to_coarse(&self, fine: &SphereMesh, f: &[f64]) -> Vec<f64> {
        if self.is_identity() {
            return f.to_vec();
        }
        let n = self.mesh.len();
        let mut s = vec![0.0; n];
        let mut w = vec![0.0; n];
        for (i, &c) in self.fine_to_coarse.iter().enumerate() {
            s[c as usize] += f[i] * fine.area[i];
            w[c as usize] += fine.area[i];
        }
        (0..n)
            .map(|c| {
                if w[c] > 0.0 {
                    s[c] / w[c]
                } else {
                    f[fine.nearest(self.mesh.points[c], None) as usize]
                }
            })
            .collect()
    }
}
