//! Map projections for raster and vector export (SPEC §8).
//!
//! Every projection maps latitude/longitude in degrees to normalised image coordinates
//! `(x, y) ∈ [0, 1]²`, with `x` growing east (left → right) and `y` growing south
//! (top → bottom), matching raster row order. `aspect()` is the natural width / height of
//! the full image. All trigonometry goes through [`crate::math`], so projected exports are
//! bit-reproducible across platforms (SPEC §4).
//!
//! Cube-map faces use a z-up convention (z = north pole, x = lon 0, y = lon 90° E). Each
//! face is the gnomonic projection onto the plane tangent at its axis, seen from outside:
//!
//! | Face | Centre      | Image right (+x) | Image up (−y) |
//! |------|-------------|------------------|---------------|
//! | +X   | 0° N, 0° E  | +Y (east)        | +Z (north)    |
//! | +Y   | 0° N, 90° E | −X (east)        | +Z            |
//! | −X   | 0° N, 180°  | −Y (east)        | +Z            |
//! | −Y   | 0° N, 90° W | +X (east)        | +Z            |
//! | +Z   | north pole  | +Y               | −X            |
//! | −Z   | south pole  | +Y               | +X            |
//!
//! So the four equatorial faces form an east-going strip `+X, +Y, −X, −Y`; the bottom
//! edge of `+Z` and the top edge of `−Z` both adjoin `+X`.

use crate::math::{self, Vec3};

/// Web-Mercator latitude limit (degrees).
pub const MERCATOR_MAX_LAT: f64 = 85.051_128_779_806_59;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum CubeFace {
    PosX,
    NegX,
    PosY,
    NegY,
    PosZ,
    NegZ,
}

impl CubeFace {
    pub const ALL: [CubeFace; 6] = [
        CubeFace::PosX,
        CubeFace::NegX,
        CubeFace::PosY,
        CubeFace::NegY,
        CubeFace::PosZ,
        CubeFace::NegZ,
    ];

    /// Short file-name friendly id (`px`, `nx`, …).
    pub fn id(self) -> &'static str {
        match self {
            CubeFace::PosX => "px",
            CubeFace::NegX => "nx",
            CubeFace::PosY => "py",
            CubeFace::NegY => "ny",
            CubeFace::PosZ => "pz",
            CubeFace::NegZ => "nz",
        }
    }

    /// `(normal, right, up)` unit vectors of the face.
    pub fn basis(self) -> (Vec3, Vec3, Vec3) {
        const Z: Vec3 = [0.0, 0.0, 1.0];
        match self {
            CubeFace::PosX => ([1.0, 0.0, 0.0], [0.0, 1.0, 0.0], Z),
            CubeFace::PosY => ([0.0, 1.0, 0.0], [-1.0, 0.0, 0.0], Z),
            CubeFace::NegX => ([-1.0, 0.0, 0.0], [0.0, -1.0, 0.0], Z),
            CubeFace::NegY => ([0.0, -1.0, 0.0], [1.0, 0.0, 0.0], Z),
            CubeFace::PosZ => (Z, [0.0, 1.0, 0.0], [-1.0, 0.0, 0.0]),
            CubeFace::NegZ => ([0.0, 0.0, -1.0], [0.0, 1.0, 0.0], [1.0, 0.0, 0.0]),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Projection {
    /// Plate carrée, aspect 2:1.
    Equirectangular,
    /// Spherical (Web) Mercator, square, clipped at ±[`MERCATOR_MAX_LAT`].
    Mercator,
    /// Robinson, standard 5° table with cubic (Catmull–Rom) interpolation.
    Robinson,
    /// Mollweide equal-area, aspect 2:1.
    Mollweide,
    /// Orthographic hemisphere centred on `(lat0, lon0)`, square.
    Orthographic { lat0: f64, lon0: f64 },
    /// Azimuthal equidistant centred on `(lat0, lon0)`, showing everything within
    /// `max_angle_deg` (great-circle degrees, up to 180) of the centre, square.
    AzimuthalEquidistant {
        lat0: f64,
        lon0: f64,
        max_angle_deg: f64,
    },
    /// One gnomonic cube-map face (see module docs for orientation), square.
    CubeFace(CubeFace),
}

// Robinson table (Snyder 1993): latitude 0..90 step 5 → (X, Y).
const ROB_X: [f64; 19] = [
    1.0000, 0.9986, 0.9954, 0.9900, 0.9822, 0.9730, 0.9600, 0.9427, 0.9216, 0.8962, 0.8679, 0.8350,
    0.7986, 0.7597, 0.7186, 0.6732, 0.6213, 0.5722, 0.5322,
];
const ROB_Y: [f64; 19] = [
    0.0000, 0.0620, 0.1240, 0.1860, 0.2480, 0.3100, 0.3720, 0.4340, 0.4958, 0.5571, 0.6176, 0.6769,
    0.7346, 0.7903, 0.8435, 0.8936, 0.9394, 0.9761, 1.0000,
];
const ROB_XS: f64 = 0.8487;
const ROB_YS: f64 = 1.3523;

/// Catmull–Rom value and derivative (per unit `t`) of table `tab` at segment `i`, `t ∈ [0,1]`.
/// End tangents mirror the table (the table is even/odd symmetric about the equator).
fn rob_interp(tab: &[f64; 19], i: usize, t: f64, odd: bool) -> (f64, f64) {
    let at = |k: isize| -> f64 {
        if k < 0 {
            let v = tab[(-k) as usize];
            if odd { -v } else { v }
        } else if k > 18 {
            // Beyond the pole: reflect (value symmetric about 90°).
            tab[(36 - k) as usize]
        } else {
            tab[k as usize]
        }
    };
    let i = i as isize;
    let (p0, p1, p2, p3) = (at(i - 1), at(i), at(i + 1), at(i + 2));
    let (m1, m2) = ((p2 - p0) * 0.5, (p3 - p1) * 0.5);
    let (t2, t3) = (t * t, t * t * t);
    let v = (2.0 * t3 - 3.0 * t2 + 1.0) * p1
        + (t3 - 2.0 * t2 + t) * m1
        + (-2.0 * t3 + 3.0 * t2) * p2
        + (t3 - t2) * m2;
    let d = (6.0 * t2 - 6.0 * t) * p1
        + (3.0 * t2 - 4.0 * t + 1.0) * m1
        + (-6.0 * t2 + 6.0 * t) * p2
        + (3.0 * t2 - 2.0 * t) * m2;
    (v, d)
}

fn rob_seg(alat: f64) -> (usize, f64) {
    let s = (alat / 5.0).clamp(0.0, 18.0);
    let i = (s.floor() as usize).min(17);
    (i, s - i as f64)
}

fn robinson_xy(alat: f64) -> (f64, f64) {
    let (i, t) = rob_seg(alat);
    (
        rob_interp(&ROB_X, i, t, false).0,
        rob_interp(&ROB_Y, i, t, true).0,
    )
}

/// Inverse of the Robinson Y table: |latitude| in degrees for table value `y ∈ [0, 1]`.
fn robinson_lat(y: f64) -> f64 {
    let y = y.clamp(0.0, 1.0);
    let mut i = 0;
    while i < 17 && ROB_Y[i + 1] < y {
        i += 1;
    }
    let (y0, y1) = (ROB_Y[i], ROB_Y[i + 1]);
    let mut t = ((y - y0) / (y1 - y0)).clamp(0.0, 1.0);
    for _ in 0..30 {
        let (v, d) = rob_interp(&ROB_Y, i, t, true);
        if d.abs() < 1e-15 {
            break;
        }
        let step = (v - y) / d;
        t = (t - step).clamp(0.0, 1.0);
        if step.abs() < 1e-15 {
            break;
        }
    }
    (i as f64 + t) * 5.0
}

/// Wraps a longitude into `[-180, 180)`.
pub fn wrap_lon(lon: f64) -> f64 {
    let l = (lon + 180.0).rem_euclid(360.0) - 180.0;
    if l >= 180.0 { l - 360.0 } else { l }
}

/// Local frame `(up, east, north)` at a centre point.
fn frame(lat0: f64, lon0: f64) -> (Vec3, Vec3, Vec3) {
    let up = math::from_lat_lon(lat0, lon0);
    let (e, n) = math::tangent_basis(up);
    (up, e, n)
}

const SQRT2: f64 = core::f64::consts::SQRT_2;

impl Projection {
    /// Natural width / height ratio of the full projected image.
    pub fn aspect(&self) -> f64 {
        match self {
            Projection::Equirectangular | Projection::Mollweide => 2.0,
            Projection::Robinson => ROB_XS * math::PI / ROB_YS,
            _ => 1.0,
        }
    }

    /// True when the whole sphere (minus Mercator's polar caps) is visible.
    pub fn is_global(&self) -> bool {
        matches!(
            self,
            Projection::Equirectangular
                | Projection::Mercator
                | Projection::Robinson
                | Projection::Mollweide
        )
    }

    /// Whether the image is cut along the 180° meridian, its west and east edges.
    pub fn has_seam(&self) -> bool {
        matches!(
            self,
            Projection::Equirectangular
                | Projection::Mercator
                | Projection::Robinson
                | Projection::Mollweide
        )
    }

    /// Projects latitude/longitude (degrees) to normalised image coordinates, or `None`
    /// when the point is outside the projection's domain.
    pub fn forward(&self, lat: f64, lon: f64) -> Option<(f64, f64)> {
        let lon = wrap_lon(lon);
        let lat = lat.clamp(-90.0, 90.0);
        match *self {
            Projection::Equirectangular => Some(((lon + 180.0) / 360.0, (90.0 - lat) / 180.0)),
            Projection::Mercator => {
                if lat.abs() > MERCATOR_MAX_LAT + 1e-9 {
                    return None;
                }
                let phi = lat.clamp(-MERCATOR_MAX_LAT, MERCATOR_MAX_LAT).to_radians();
                let y = math::ln(math::tan(math::PI / 4.0 + phi / 2.0));
                Some(((lon + 180.0) / 360.0, 0.5 - y / (2.0 * math::PI)))
            }
            Projection::Robinson => {
                let (x, y) = robinson_xy(lat.abs());
                let px = ROB_XS * x * lon.to_radians();
                let py = ROB_YS * y * lat.signum();
                let (xm, ym) = (ROB_XS * math::PI, ROB_YS);
                Some(((px / xm + 1.0) * 0.5, (1.0 - py / ym) * 0.5))
            }
            Projection::Mollweide => {
                let phi = lat.to_radians();
                let theta = mollweide_theta(phi);
                let x = 2.0 * SQRT2 / math::PI * lon.to_radians() * math::cos(theta);
                let y = SQRT2 * math::sin(theta);
                Some(((x / (2.0 * SQRT2) + 1.0) * 0.5, (1.0 - y / SQRT2) * 0.5))
            }
            Projection::Orthographic { lat0, lon0 } => {
                let (up, e, n) = frame(lat0, lon0);
                let p = math::from_lat_lon(lat, lon);
                if math::dot(p, up) < -1e-12 {
                    return None;
                }
                Some(((math::dot(p, e) + 1.0) * 0.5, (1.0 - math::dot(p, n)) * 0.5))
            }
            Projection::AzimuthalEquidistant {
                lat0,
                lon0,
                max_angle_deg,
            } => {
                let (up, e, n) = frame(lat0, lon0);
                let p = math::from_lat_lon(lat, lon);
                let c = math::angle(up, p);
                let maxr = max_angle_deg.clamp(1e-6, 180.0).to_radians();
                if c > maxr + 1e-12 {
                    return None;
                }
                let (xd, yd) = (math::dot(p, e), math::dot(p, n));
                let d = math::sqrt(xd * xd + yd * yd);
                let (x, y) = if d < 1e-15 {
                    (0.0, 0.0)
                } else {
                    (c / maxr * xd / d, c / maxr * yd / d)
                };
                Some(((x + 1.0) * 0.5, (1.0 - y) * 0.5))
            }
            Projection::CubeFace(f) => {
                let (nrm, r, u) = f.basis();
                let p = math::from_lat_lon(lat, lon);
                let d = math::dot(p, nrm);
                if d <= 1e-12 {
                    return None;
                }
                let (a, b) = (math::dot(p, r) / d, math::dot(p, u) / d);
                if a.abs() > 1.0 + 1e-12 || b.abs() > 1.0 + 1e-12 {
                    return None;
                }
                Some(((a + 1.0) * 0.5, (1.0 - b) * 0.5))
            }
        }
    }

    /// Inverse projection: normalised image coordinates to `(lat, lon)` in degrees, or
    /// `None` outside the projected domain.
    pub fn inverse(&self, x: f64, y: f64) -> Option<(f64, f64)> {
        self.inverse_vec(x, y).map(math::to_lat_lon)
    }

    /// Inverse projection to a unit vector (avoids a lat/lon round trip in raster loops).
    pub fn inverse_vec(&self, x: f64, y: f64) -> Option<Vec3> {
        match *self {
            Projection::Equirectangular => {
                if !(0.0..=1.0).contains(&x) || !(0.0..=1.0).contains(&y) {
                    return None;
                }
                Some(math::from_lat_lon(
                    90.0 - y * 180.0,
                    wrap_lon(x * 360.0 - 180.0),
                ))
            }
            Projection::Mercator => {
                if !(0.0..=1.0).contains(&x) || !(0.0..=1.0).contains(&y) {
                    return None;
                }
                let lat = math::atan(math::sinh(math::PI * (1.0 - 2.0 * y))).to_degrees();
                Some(math::from_lat_lon(lat, wrap_lon(x * 360.0 - 180.0)))
            }
            Projection::Robinson => {
                let (xm, ym) = (ROB_XS * math::PI, ROB_YS);
                let px = (x * 2.0 - 1.0) * xm;
                let py = (1.0 - y * 2.0) * ym;
                if py.abs() > ym + 1e-12 {
                    return None;
                }
                let alat = robinson_lat(py.abs() / ROB_YS);
                let (tx, _) = robinson_xy(alat);
                let lon = px / (ROB_XS * tx);
                if lon.abs() > math::PI + 1e-12 {
                    return None;
                }
                Some(math::from_lat_lon(
                    alat * py.signum(),
                    lon.clamp(-math::PI, math::PI).to_degrees(),
                ))
            }
            Projection::Mollweide => {
                let px = (x * 2.0 - 1.0) * 2.0 * SQRT2;
                let py = (1.0 - y * 2.0) * SQRT2;
                let s = py / SQRT2;
                if s.abs() > 1.0 {
                    return None;
                }
                let theta = math::asin(s);
                let ct = math::cos(theta);
                let lon = if ct < 1e-15 {
                    0.0
                } else {
                    math::PI * px / (2.0 * SQRT2 * ct)
                };
                if lon.abs() > math::PI + 1e-12 {
                    return None;
                }
                let phi = math::asin(
                    ((2.0 * theta + math::sin(2.0 * theta)) / math::PI).clamp(-1.0, 1.0),
                );
                Some(math::from_lat_lon(
                    phi.to_degrees(),
                    lon.clamp(-math::PI, math::PI).to_degrees(),
                ))
            }
            Projection::Orthographic { lat0, lon0 } => {
                let (up, e, n) = frame(lat0, lon0);
                let (a, b) = (x * 2.0 - 1.0, 1.0 - y * 2.0);
                let r2 = a * a + b * b;
                if r2 > 1.0 {
                    return None;
                }
                let z = math::sqrt(1.0 - r2);
                Some(math::normalize(math::add(
                    math::add(math::scale(e, a), math::scale(n, b)),
                    math::scale(up, z),
                )))
            }
            Projection::AzimuthalEquidistant {
                lat0,
                lon0,
                max_angle_deg,
            } => {
                let (up, e, n) = frame(lat0, lon0);
                let maxr = max_angle_deg.clamp(1e-6, 180.0).to_radians();
                let (a, b) = (x * 2.0 - 1.0, 1.0 - y * 2.0);
                let r = math::sqrt(a * a + b * b);
                if r > 1.0 {
                    return None;
                }
                let c = r * maxr;
                let dir = if r < 1e-15 {
                    e
                } else {
                    math::add(math::scale(e, a / r), math::scale(n, b / r))
                };
                Some(math::normalize(math::add(
                    math::scale(up, math::cos(c)),
                    math::scale(dir, math::sin(c)),
                )))
            }
            Projection::CubeFace(f) => {
                let (nrm, r, u) = f.basis();
                let (a, b) = (x * 2.0 - 1.0, 1.0 - y * 2.0);
                if a.abs() > 1.0 || b.abs() > 1.0 {
                    return None;
                }
                Some(math::normalize(math::add(
                    nrm,
                    math::add(math::scale(r, a), math::scale(u, b)),
                )))
            }
        }
    }
}

/// Solves `2θ + sin 2θ = π sin φ` by Newton iteration (Mollweide auxiliary angle).
fn mollweide_theta(phi: f64) -> f64 {
    if (phi.abs() - math::FRAC_PI_2).abs() < 1e-12 {
        return phi.signum() * math::FRAC_PI_2;
    }
    let target = math::PI * math::sin(phi);
    let mut t2 = phi * 2.0; // t2 = 2θ
    for _ in 0..60 {
        let f = t2 + math::sin(t2) - target;
        let d = 1.0 + math::cos(t2);
        if d < 1e-15 {
            break;
        }
        let step = f / d;
        t2 -= step;
        if step.abs() < 1e-15 {
            break;
        }
    }
    (t2 * 0.5).clamp(-math::FRAC_PI_2, math::FRAC_PI_2)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn all() -> Vec<Projection> {
        let mut v = vec![
            Projection::Equirectangular,
            Projection::Mercator,
            Projection::Robinson,
            Projection::Mollweide,
            Projection::Orthographic {
                lat0: 30.0,
                lon0: -60.0,
            },
            Projection::AzimuthalEquidistant {
                lat0: -20.0,
                lon0: 120.0,
                max_angle_deg: 60.0,
            },
            Projection::AzimuthalEquidistant {
                lat0: 89.0,
                lon0: 0.0,
                max_angle_deg: 179.0,
            },
        ];
        v.extend(CubeFace::ALL.iter().map(|&f| Projection::CubeFace(f)));
        v
    }

    fn ang_err(a: (f64, f64), b: (f64, f64)) -> f64 {
        math::angle(math::from_lat_lon(a.0, a.1), math::from_lat_lon(b.0, b.1)).to_degrees()
    }

    #[test]
    fn forward_inverse_round_trip() {
        for proj in all() {
            let mut n = 0;
            for i in 0..=72 {
                for j in 0..=144 {
                    let lat = -89.5 + 179.0 * f64::from(i) / 72.0;
                    let lon = -179.7 + 359.4 * f64::from(j) / 144.0;
                    let Some((x, y)) = proj.forward(lat, lon) else {
                        continue;
                    };
                    assert!((-1e-9..=1.0 + 1e-9).contains(&x), "{proj:?} x={x}");
                    assert!((-1e-9..=1.0 + 1e-9).contains(&y), "{proj:?} y={y}");
                    let back = proj.inverse(x, y).expect("inverse of forward");
                    let e = ang_err((lat, lon), back);
                    assert!(e < 1e-6, "{proj:?} ({lat},{lon}) -> {back:?} err {e}");
                    n += 1;
                }
            }
            assert!(n > 100, "{proj:?} covered only {n} points");
        }
    }

    #[test]
    fn inverse_forward_round_trip() {
        for proj in all() {
            for i in 0..=50 {
                for j in 0..=50 {
                    let (x, y) = (f64::from(j) / 50.0, f64::from(i) / 50.0);
                    let Some((lat, lon)) = proj.inverse(x, y) else {
                        continue;
                    };
                    // Poles lose longitude; the ±180° seam maps to either image edge.
                    if lat.abs() > 89.999 || lon.abs() > 179.999 {
                        continue;
                    }
                    let (fx, fy) = proj.forward(lat, lon).expect("forward of inverse");
                    let dx = (fx - x).abs();
                    assert!(
                        dx < 1e-6 && (fy - y).abs() < 1e-6,
                        "{proj:?} ({x},{y}) -> ({lat},{lon}) -> ({fx},{fy})"
                    );
                }
            }
        }
    }

    #[test]
    fn domains() {
        let o = Projection::Orthographic {
            lat0: 0.0,
            lon0: 0.0,
        };
        assert!(o.forward(0.0, 180.0).is_none());
        assert!(o.inverse(0.0, 0.0).is_none());
        assert!(Projection::Mercator.forward(86.0, 0.0).is_none());
        assert!(Projection::Mollweide.inverse(0.01, 0.01).is_none());
        assert!(Projection::Robinson.inverse(0.01, 0.01).is_none());
        let (x, y) = Projection::Robinson.forward(0.0, 0.0).unwrap();
        assert!((x - 0.5).abs() < 1e-12 && (y - 0.5).abs() < 1e-12);
        let (x, _) = Projection::Robinson.forward(0.0, -180.0).unwrap();
        assert!(x.abs() < 1e-12);
        let (_, y) = Projection::Robinson.forward(90.0, 0.0).unwrap();
        assert!(y.abs() < 1e-12);
        // Robinson follows the table at nodes.
        let (_, y) = Projection::Robinson.forward(45.0, 0.0).unwrap();
        assert!(((1.0 - 2.0 * y) - 0.5571).abs() < 1e-9);
    }

    #[test]
    fn cube_faces_cover_sphere_once() {
        // Every direction lands on at least one face, and face edges agree.
        for i in 0..40 {
            for j in 0..80 {
                let lat = -88.0 + 176.0 * f64::from(i) / 39.0;
                let lon = -179.0 + 358.0 * f64::from(j) / 79.0;
                let hits = CubeFace::ALL
                    .iter()
                    .filter(|&&f| Projection::CubeFace(f).forward(lat, lon).is_some())
                    .count();
                assert!(hits >= 1, "({lat},{lon}) on no face");
            }
        }
        // +Z bottom edge centre is the +X top edge centre (45° N, 0° E).
        let p = Projection::CubeFace(CubeFace::PosZ)
            .inverse(0.5, 1.0)
            .unwrap();
        let q = Projection::CubeFace(CubeFace::PosX)
            .inverse(0.5, 0.0)
            .unwrap();
        assert!(ang_err(p, q) < 1e-9 && (p.0 - 45.0).abs() < 1e-9);
        let p = Projection::CubeFace(CubeFace::NegZ)
            .inverse(0.5, 0.0)
            .unwrap();
        let q = Projection::CubeFace(CubeFace::PosX)
            .inverse(0.5, 1.0)
            .unwrap();
        assert!(ang_err(p, q) < 1e-9);
        // +X right edge adjoins +Y left edge.
        let p = Projection::CubeFace(CubeFace::PosX)
            .inverse(1.0, 0.3)
            .unwrap();
        let q = Projection::CubeFace(CubeFace::PosY)
            .inverse(0.0, 0.3)
            .unwrap();
        assert!(ang_err(p, q) < 1e-9);
    }
}
