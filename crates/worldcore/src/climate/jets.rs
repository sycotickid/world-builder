//! Jet streams (SPEC §6.6.3): the subtropical jet at the Hadley edge and the polar-front jet
//! at the latitude of maximum meridional temperature gradient, both shifting with the
//! seasons and meandering with deterministic Rossby waves plus simplex noise. The polar
//! jets define the storm tracks used by the moisture model.

use super::circulation::{Belts, Itcz, OMEGA_EARTH};
use super::geom::Geo;
use crate::math::{self, PI};
use crate::noise;
use crate::rng::Key;

/// Polyline vertex spacing in longitude (degrees).
const STEP_DEG: f64 = 5.0;
const NPTS: usize = (360.0 / STEP_DEG) as usize + 1;

#[derive(Clone, Debug)]
pub struct Jet {
    /// +1 north, −1 south.
    pub hemisphere: f64,
    pub polar: bool,
    /// Latitude at longitudes −180, −175, …, 180.
    pub lat: [f64; NPTS],
    pub speed: [f64; NPTS],
}

impl Jet {
    pub fn lat_at(&self, lon_deg: f64) -> f64 {
        let x = ((lon_deg + 180.0) / STEP_DEG).clamp(0.0, (NPTS - 1) as f64);
        let k = (x as usize).min(NPTS - 2);
        let t = x - k as f64;
        self.lat[k] * (1.0 - t) + self.lat[k + 1] * t
    }
    pub fn mean_speed(&self) -> f64 {
        self.speed.iter().sum::<f64>() / NPTS as f64
    }
    pub fn polyline(&self) -> Vec<[f32; 3]> {
        (0..NPTS)
            .map(|k| {
                [
                    self.lat[k] as f32,
                    (-180.0 + k as f64 * STEP_DEG) as f32,
                    self.speed[k] as f32,
                ]
            })
            .collect()
    }
}

/// 1° zonal-mean temperature profile (index 0 = −89.5°), lightly smoothed.
fn zonal_1deg(geo: &Geo, t: &[[f64; 12]], m: usize) -> [f64; 180] {
    let mut s = [0.0; 180];
    let mut w = [0.0; 180];
    for c in 0..geo.len() {
        let b = ((geo.lat[c].to_degrees() + 90.0) as usize).min(179);
        s[b] += t[c][m] * geo.mesh.area[c];
        w[b] += geo.mesh.area[c];
    }
    let mut prof = [0.0; 180];
    let mut last = f64::NAN;
    for b in 0..180 {
        if w[b] > 0.0 {
            last = s[b] / w[b];
        }
        prof[b] = last;
    }
    // Back-fill leading gaps (tiny meshes).
    let first = prof.iter().copied().find(|v| !v.is_nan()).unwrap_or(0.0);
    for v in &mut prof {
        if v.is_nan() {
            *v = first;
        }
    }
    for _ in 0..3 {
        let p = prof;
        for b in 0..180 {
            prof[b] = 0.25 * p[b.saturating_sub(1)] + 0.5 * p[b] + 0.25 * p[(b + 1).min(179)];
        }
    }
    prof
}

fn at_lat(prof: &[f64; 180], lat: f64) -> f64 {
    let x = (lat + 89.5).clamp(0.0, 179.0);
    let k = (x as usize).min(178);
    let t = x - k as f64;
    prof[k] * (1.0 - t) + prof[k + 1] * t
}

/// Jets per month.
#[allow(clippy::too_many_arguments)]
pub fn jets(
    geo: &Geo,
    t: &[[f64; 12]],
    belts: &Belts,
    itcz: &Itcz,
    key: Key,
    omega: f64,
    decl_deg: &[f64; 12],
    tilt_deg: f64,
) -> Vec<Vec<Jet>> {
    let rot = math::sqrt(omega / OMEGA_EARTH).clamp(0.3, 3.0);
    let seed = key.derive("jet-noise").0;
    (0..12)
        .map(|m| {
            let prof = zonal_1deg(geo, t, m);
            let season = if tilt_deg > 0.5 {
                (decl_deg[m] / tilt_deg).clamp(-1.0, 1.0)
            } else {
                0.0
            };
            let mut out = Vec::new();
            for (hi, h) in [1.0f64, -1.0].into_iter().enumerate() {
                let winter = -season * h;
                let c = h * itcz.zonal(m);
                let edge = |beta: f64| beta + c * 0.5 * (1.0 - beta / 90.0);
                let b1 = edge(belts.bounds[0]).min(70.0);
                let t_eq = at_lat(&prof, itcz.zonal(m).clamp(-10.0, 10.0));
                let t_pole = at_lat(&prof, h * 70.0);
                let contrast = (t_eq - t_pole).max(0.0);
                let stj_speed = ((12.0 + 0.6 * contrast) * rot).clamp(8.0, 90.0);
                let mut specs = vec![(false, h * b1, stj_speed)];
                if belts.cells >= 2 {
                    // Ferrel-cell latitudes; prefer its middle so the sharp sea-ice edge does
                    // not capture the jet.
                    let b2 = edge(belts.bounds[1]).min(88.0);
                    let lo = (b1 + 4.0).min(80.0);
                    let hi_lat = (b2 + 5.0).clamp(lo, 82.0);
                    let pref = 0.5 * (b1 + b2);
                    let (mut best, mut best_score, mut best_g) = (pref, 0.0, 0.0);
                    let mut la = lo;
                    while la <= hi_lat {
                        let g = (at_lat(&prof, h * (la - 3.0)) - at_lat(&prof, h * (la + 3.0)))
                            .abs()
                            / 6.0;
                        let d = (la - pref) / 12.0;
                        let score = g * math::exp(-d * d);
                        if score > best_score {
                            best_score = score;
                            best_g = g;
                            best = la;
                        }
                        la += 1.0;
                    }
                    let speed = (45.0 * best_g * rot).clamp(8.0, 90.0);
                    specs.push((true, h * best, speed));
                }
                for (ji, (polar, lat0, speed)) in specs.into_iter().enumerate() {
                    let id = (hi * 2 + ji) as u64;
                    let amp = if polar { 5.0 } else { 2.5 } * (1.0 + 0.4 * winter.max(0.0));
                    let mut jet = Jet {
                        hemisphere: h,
                        polar,
                        lat: [0.0; NPTS],
                        speed: [0.0; NPTS],
                    };
                    let waves: Vec<(f64, f64, f64)> = [(4.0, 0.5), (5.0, 0.3), (6.0, 0.2)]
                        .iter()
                        .enumerate()
                        .map(|(k, &(wn, w))| {
                            let phase = 2.0 * PI * key.unit(id, k as u64, 0) + m as f64 * 0.45 * wn;
                            (wn, w, phase)
                        })
                        .collect();
                    for k in 0..NPTS {
                        let lon = (-180.0 + k as f64 * STEP_DEG).to_radians();
                        let mut s = 0.0;
                        for &(wn, w, ph) in &waves {
                            s += w * math::sin(wn * lon + ph);
                        }
                        let q = [
                            1.5 * math::cos(lon),
                            1.5 * math::sin(lon),
                            m as f64 * 0.3 + id as f64 * 7.0,
                        ];
                        let nz = noise::simplex3(seed, q);
                        let lat = lat0 + amp * s + 0.6 * amp * nz;
                        jet.lat[k] = if h > 0.0 {
                            lat.clamp(5.0, 85.0)
                        } else {
                            lat.clamp(-85.0, -5.0)
                        };
                        let nz2 = noise::simplex3(seed ^ 0x51, [q[0], q[1], q[2] + 3.0]);
                        jet.speed[k] = speed * (1.0 + 0.2 * nz2);
                    }
                    out.push(jet);
                }
            }
            out
        })
        .collect()
}

/// Storm-track intensity (≈0..1.5) at a position: a band just poleward of each polar-front
/// jet (or of the only jet on single-cell planets).
pub fn storm_factor(jets: &[Jet], lat: f64, lon: f64) -> f64 {
    let any_polar = jets.iter().any(|j| j.polar);
    let mut s: f64 = 0.0;
    for j in jets {
        if j.polar != any_polar || j.hemisphere * lat < 0.0 {
            continue;
        }
        let centre = j.lat_at(lon) + j.hemisphere * 5.0;
        // Broader on the poleward side (fronts and polar lows).
        let poleward = (lat - centre) * j.hemisphere > 0.0;
        let d = (lat - centre) / if poleward { 20.0 } else { 11.0 };
        s = s.max(math::exp(-d * d) * (j.mean_speed() / 35.0).clamp(0.3, 1.5));
    }
    s
}
