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
        relief: f32,
        sed: f32,
        erod: f32,
        upl: f32,
        exhum: f32,
        strata: super::strata::Column,
        volc: Option<(f32, f32, f32, f32, f32, u8)>,
    }
    // Surface-evolution fields (absent on states that predate them).
    let has_surface = st.surf.len() == coarse.len();
    let has_volc = st.volc.len() == coarse.len();
    let relief: Vec<f32> = if has_surface {
        st.surf.iter().map(|&h| h - st.sea_level).collect()
    } else {
        Vec::new()
    };
    let erod: Vec<f32> = if has_surface {
        (0..coarse.len())
            .map(|c| super::surface::erodibility_of(st, c))
            .collect()
    } else {
        Vec::new()
    };
    // Stratigraphy: the top unit and what lies beneath it come from the nearest parcel
    // (categorical, like crust type).
    let has_strata = st.strata.len() == coarse.len();
    // Volcanic fields: pile, its silicic share, recent flux and its silicic share.
    let vf = |f: fn(&super::volcanism::Volc) -> f32| -> Vec<f32> {
        if has_volc {
            st.volc.iter().map(f).collect()
        } else {
            Vec::new()
        }
    };
    let v_pile = vf(|v| v.pile);
    let v_sil = vf(|v| v.silicic);
    let v_flux = vf(|v| v.flux);
    let v_fsil = vf(|v| v.flux * v.flux_silicic);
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
                relief: if has_surface { lerp(&relief) } else { 0.0 },
                sed: if has_surface {
                    class_lerp(&st.sed)
                } else {
                    0.0
                },
                erod: if has_surface { class_lerp(&erod) } else { 0.0 },
                upl: if has_surface {
                    class_lerp(&st.upl)
                } else {
                    0.0
                },
                exhum: if has_surface {
                    class_lerp(&st.exhum)
                } else {
                    0.0
                },
                strata: if has_strata {
                    st.strata[near]
                } else {
                    Default::default()
                },
                // Piles and fluxes interpolate; the eruption clock and source come from
                // the nearest parcel (the most recent activity nearby).
                volc: has_volc.then(|| {
                    let v = &st.volc[near];
                    let since = (0..3)
                        .map(|k| st.volc[t[k] as usize].since)
                        .fold(v.since, f32::min);
                    (
                        lerp(&v_pile),
                        lerp(&v_sil),
                        lerp(&v_flux),
                        lerp(&v_fsil),
                        since,
                        // Source of the largest pile among the enclosing parcels.
                        (0..3)
                            .map(|k| &st.volc[t[k] as usize])
                            .fold(v, |a, b| if b.pile > a.pile { b } else { a })
                            .source,
                    )
                }),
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
        hotspots: super::volcanism::active_hotspots(st, st.time_myr),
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
        if has_surface {
            g.relief_m.push(o.relief);
            g.sediment_m.push(o.sed);
            g.erodibility.push(o.erod);
            g.uplift_recent_m.push(o.upl);
            g.exhumation_m.push(o.exhum);
        }
        if has_strata {
            let s = &o.strata;
            g.lith_top.push(s.top() as u8);
            g.lith_top_m.push(s.top_m());
            g.weak_below_m.push(s.weak_below());
            g.karst_myr.push(s.exposed_myr);
        }
        if let Some((pile, sil, flux, fsil, since, src)) = o.volc {
            g.volcanic_m.push(pile);
            g.volcanic_silicic.push(if pile > 1.0 {
                (sil / pile).clamp(0.0, 1.0)
            } else {
                0.0
            });
            g.magma_flux.push(flux);
            g.magma_silicic.push(if flux > 1e-3 {
                (fsil / flux).clamp(0.0, 1.0)
            } else {
                0.0
            });
            g.eruption_age_myr.push(since);
            g.volcanic_source.push(src);
        }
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
