//! Maps a coarse history state onto a (usually finer) Phase F mesh as `Geology`.

use rayon::prelude::*;

use crate::graph;
use crate::math::{self, Vec3};
use crate::mesh::SphereMesh;

use super::sim::{SimState, classify_boundaries};
use super::{Boundary, Geology, Plate};

/// Categorical fields come from the nearest coarse cell; continuous fields are
/// barycentrically interpolated. Convergence directions are spread a few hundred km
/// from convergent boundaries so orogen detail can align with them.
///
/// Lookups use a domain-warped position (about one coarse cell, coherent over several), so
/// crust boundaries (and hence coastlines) follow organic curves instead of the coarse
/// mesh's triangles, without fragmenting into specks.
pub fn upsample(coarse: &SphereMesh, st: &SimState, fine: &SphereMesh, radius_km: f64) -> Geology {
    let info = classify_boundaries(coarse, st, radius_km);
    // Seeded from the state itself (there is no config here): deterministic, world-specific.
    let mut seed = crate::rng::mix64(0x7570_7361_6d70_6c65 ^ st.crust.len() as u64);
    for (c, &k) in st.crust.iter().enumerate().step_by(97) {
        seed = crate::rng::mix64(seed ^ (u64::from(k) << 32) ^ u64::from(st.plate[c]) ^ c as u64);
    }
    // Displacement is typically ≈ 0.7 coarse spacings, coherent over ≈ 4.
    let warp_freq = 0.25 / coarse.spacing;
    let warp_amp = 2.0 * coarse.spacing * warp_freq;

    // Spread convergence direction inward (≈ 700 km) on the coarse mesh.
    let max_rad = 700.0 / radius_km;
    let conv: Vec<usize> = (0..coarse.len())
        .filter(|&c| {
            info.kind[c] == Boundary::Convergent as u8 || info.kind[c] == Boundary::Subduction as u8
        })
        .collect();
    let mut stress: Vec<Vec3> = vec![[0.0; 3]; coarse.len()];
    if !conv.is_empty() {
        let seeds: Vec<(usize, u32)> = conv.iter().map(|&c| (c, c as u32)).collect();
        let owner = graph::grow_regions(
            coarse,
            &seeds,
            |_, a, b| coarse.dist(a, b),
            |l, c| coarse.dist(l as usize, c) <= max_rad,
        );
        for c in 0..coarse.len() {
            if owner[c] != u32::MAX {
                let d = info.dir[owner[c] as usize];
                // Project onto local tangent plane.
                let p = coarse.points[c];
                stress[c] = math::normalize(math::sub(d, math::scale(p, math::dot(d, p))));
                if math::len(d) == 0.0 {
                    stress[c] = [0.0; 3];
                }
            }
        }
    }

    struct Out {
        plate: u16,
        crust: u8,
        age: f32,
        thick: f32,
        boundary: u8,
        uplift: f32,
        stress: [f32; 3],
    }
    let out: Vec<Out> = fine
        .points
        .par_iter()
        .map(|&p0| {
            let q = math::scale(p0, warp_freq);
            let p = math::normalize(crate::noise::warp(seed, q, warp_amp, 3));
            let (t, w, nearest) = coarse.locate(p, None);
            let near = nearest as usize;
            let lerp = |f: &[f32]| {
                (f64::from(f[t[0] as usize]) * w[0]
                    + f64::from(f[t[1] as usize]) * w[1]
                    + f64::from(f[t[2] as usize]) * w[2]) as f32
            };
            // Interpolate thickness and age only among same-crust-class vertices to keep
            // coasts crisp (and continental ages free of a fake young rim).
            let class = super::is_cont(st.crust[near]);
            let class_lerp = |f: &[f32]| {
                let (mut tw, mut tv) = (0.0, 0.0);
                for k in 0..3 {
                    let v = t[k] as usize;
                    if super::is_cont(st.crust[v]) == class {
                        tw += w[k];
                        tv += w[k] * f64::from(f[v]);
                    }
                }
                if tw > 0.0 { (tv / tw) as f32 } else { f[near] }
            };
            let thick = class_lerp(&st.thick);
            let s = stress[near];
            Out {
                plate: st.plate[near],
                crust: st.crust[near],
                age: class_lerp(&st.age),
                thick,
                boundary: info.kind[near],
                uplift: lerp(&st.uplift),
                stress: [s[0] as f32, s[1] as f32, s[2] as f32],
            }
        })
        .collect();

    let plates = st
        .plates
        .iter()
        .enumerate()
        .filter(|(_, p)| p.alive)
        .map(|(i, p)| Plate {
            id: i as u16,
            pole: math::normalize(p.w),
            omega: p.omega(),
            continental: false,
        })
        .collect();

    let mut g = Geology {
        plates,
        hotspots: st.hotspots.clone(),
        ..Default::default()
    };
    for o in out {
        g.plate.push(o.plate);
        g.crust.push(o.crust);
        g.crust_age.push(o.age);
        g.thickness.push(o.thick);
        g.boundary.push(o.boundary);
        g.uplift.push(o.uplift);
        g.stress_dir.push(o.stress);
    }
    // Mark continental plates.
    let mut cont_cells = vec![0usize; st.plates.len()];
    for c in 0..coarse.len() {
        if super::is_cont(st.crust[c]) {
            cont_cells[st.plate[c] as usize] += 1;
        }
    }
    for pl in &mut g.plates {
        pl.continental = cont_cells[pl.id as usize] > coarse.len() / 200;
    }
    g
}
