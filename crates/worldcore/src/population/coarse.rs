//! Coarse aggregation graph: a low-resolution sphere mesh whose cells ("units") carry the
//! per-unit time series for regional eras and host the Extreme-tier band agents.

use crate::mesh::SphereMesh;
use crate::rng::Key;
use crate::world::World;

#[derive(Clone, Debug)]
pub struct Coarse {
    pub mesh: SphereMesh,
    /// Coarse unit of every fine cell.
    pub of_fine: Vec<u32>,
    /// Fine cells per unit (ascending).
    pub members: Vec<Vec<u32>>,
    pub spacing_km: f64,
}

impl Coarse {
    pub fn build(world: &World, key: Key) -> Coarse {
        let n_fine = world.mesh.len();
        let n = if n_fine <= 50_000 { 2562 } else { 10_242 };
        let mesh = SphereMesh::build(n, key.derive("coarse-mesh"), 0.5, 1);
        let mut of_fine = Vec::with_capacity(n_fine);
        let mut hint = None;
        for p in &world.mesh.points {
            let c = mesh.nearest(*p, hint);
            hint = Some(c);
            of_fine.push(c);
        }
        let mut members = vec![Vec::new(); mesh.len()];
        for (f, &u) in of_fine.iter().enumerate() {
            members[u as usize].push(f as u32);
        }
        let spacing_km = mesh.spacing * world.radius_km();
        Coarse {
            mesh,
            of_fine,
            members,
            spacing_km,
        }
    }
}
