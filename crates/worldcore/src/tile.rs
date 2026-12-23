//! Tile addressing helpers and the M0 test-pattern tile.

use crate::math;

/// Longitude (degrees) of the western edge of tile column `x` at zoom `z` (Web Mercator / XYZ).
pub fn tile_x_to_lon(x: f64, z: u8) -> f64 {
    x / f64::from(1u32 << z) * 360.0 - 180.0
}

/// Latitude (degrees) of the northern edge of tile row `y` at zoom `z` (Web Mercator / XYZ).
pub fn tile_y_to_lat(y: f64, z: u8) -> f64 {
    let n = math::PI * (1.0 - 2.0 * y / f64::from(1u32 << z));
    math::atan(math::sinh(n)).to_degrees()
}

/// How the rows of a tile pyramid map to latitude. Columns are the same in all.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TileGrid {
    /// Web Mercator (XYZ) for the globe: the square world ends at ±85.05°, and rows near its
    /// ends blend into the color of the pole caps (`render::pole_pixel`).
    #[default]
    Globe,
    /// Web Mercator (XYZ) for the 2D map: real pixels up to ±85.05°.
    Mercator,
    /// Rows linear in latitude, at the equator's scale. The world, pole to pole, is the middle
    /// half of the square pyramid; rows beyond a pole repeat the pole. The map draws these tiles
    /// as if they were Mercator ones and converts coordinates to match
    /// (`docs/design/2d-maps.md`).
    Equirectangular,
}

impl TileGrid {
    /// Latitude (degrees) of the northern edge of tile row `y` at zoom `z`.
    pub fn row_lat(self, y: f64, z: u8) -> f64 {
        match self {
            Self::Globe | Self::Mercator => tile_y_to_lat(y, z),
            Self::Equirectangular => (180.0 - 360.0 * y / f64::from(1u32 << z)).clamp(-90.0, 90.0),
        }
    }

    /// Fractional tile row of latitude `lat` (degrees) at zoom `z`.
    pub fn lat_row(self, lat: f64, z: u8) -> f64 {
        let n = f64::from(1u32 << z);
        match self {
            Self::Globe | Self::Mercator => {
                let lat = lat.clamp(-85.0511, 85.0511).to_radians();
                (1.0 - math::ln(math::tan(lat) + 1.0 / math::cos(lat)) / math::PI) * 0.5 * n
            }
            Self::Equirectangular => (0.5 - lat / 360.0) * n,
        }
    }

    /// Whether row `y` at zoom `z` holds any of the world.
    pub fn row_in_world(self, y: u32, z: u8) -> bool {
        self.row_lat(f64::from(y), z) > self.row_lat(f64::from(y) + 1.0, z)
    }

    /// Factor on DEM heights at `lat`. MapLibre divides a DEM tile's slopes, and scales 3D
    /// terrain, by the Mercator scale of the row it takes the tile to lie at; in equirectangular
    /// tiles the ground scale is the same on every row, so the heights carry the inverse.
    pub fn dem_scale(self, lat: f64) -> f64 {
        match self {
            Self::Globe | Self::Mercator => 1.0,
            Self::Equirectangular => 1.0 / math::cosh(lat.to_radians()),
        }
    }
}

/// Renders a `size`×`size` RGBA test-pattern tile.
///
/// Hue follows longitude and brightness follows latitude, with a 10° graticule and a tile
/// border. It exists to verify the tile pipeline and globe projection end to end.
pub fn test_pattern_rgba(z: u8, x: u32, y: u32, size: u32) -> Vec<u8> {
    let mut out = vec![0u8; (size * size * 4) as usize];
    let s = f64::from(size);
    for py in 0..size {
        let lat = tile_y_to_lat(f64::from(y) + (f64::from(py) + 0.5) / s, z);
        for px in 0..size {
            let lon = tile_x_to_lon(f64::from(x) + (f64::from(px) + 0.5) / s, z);
            let hue = (lon + 180.0) / 360.0;
            let light = 0.25 + 0.5 * (1.0 - lat.abs() / 90.0);
            let (mut r, mut g, mut b) = hsl_to_rgb(hue, 0.55, light);

            // 10° graticule, roughly 1 px wide at any zoom.
            let deg_per_px = 360.0 / (s * f64::from(1u32 << z));
            let near = |v: f64| {
                let m = v.rem_euclid(10.0);
                m < deg_per_px || 10.0 - m < deg_per_px
            };
            if near(lon) || near(lat) {
                (r, g, b) = (1.0, 1.0, 1.0);
            }
            if px == 0 || py == 0 {
                (r, g, b) = (0.05, 0.05, 0.08);
            }

            let i = ((py * size + px) * 4) as usize;
            out[i] = to_u8(r);
            out[i + 1] = to_u8(g);
            out[i + 2] = to_u8(b);
            out[i + 3] = 255;
        }
    }
    out
}

fn to_u8(v: f64) -> u8 {
    (v.clamp(0.0, 1.0) * 255.0).round() as u8
}

fn hsl_to_rgb(h: f64, s: f64, l: f64) -> (f64, f64, f64) {
    let c = (1.0 - (2.0 * l - 1.0).abs()) * s;
    let hp = (h.rem_euclid(1.0)) * 6.0;
    let x = c * (1.0 - (hp.rem_euclid(2.0) - 1.0).abs());
    let (r, g, b) = match hp as u32 {
        0 => (c, x, 0.0),
        1 => (x, c, 0.0),
        2 => (0.0, c, x),
        3 => (0.0, x, c),
        4 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    let m = l - c / 2.0;
    (r + m, g + m, b + m)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tile_bounds_at_zoom_zero() {
        assert_eq!(tile_x_to_lon(0.0, 0), -180.0);
        assert_eq!(tile_x_to_lon(1.0, 0), 180.0);
        assert!((tile_y_to_lat(0.0, 0) - 85.051_128_779_806_59).abs() < 1e-9);
        assert!((tile_y_to_lat(0.5, 0)).abs() < 1e-12);
    }

    #[test]
    fn equirectangular_rows_are_linear_in_latitude() {
        let g = TileGrid::Equirectangular;
        assert_eq!(g.row_lat(1.0, 2), 90.0);
        assert_eq!(g.row_lat(1.5, 2), 45.0);
        assert_eq!(g.row_lat(3.0, 2), -90.0);
        assert_eq!(g.row_lat(0.25, 2), 90.0, "rows beyond a pole repeat it");
        let rows: Vec<bool> = (0..4).map(|y| g.row_in_world(y, 2)).collect();
        assert_eq!(rows, [false, true, true, false]);
        assert!(g.row_in_world(0, 0) && g.row_in_world(1, 1));
        assert!((0..4).all(|y| TileGrid::Mercator.row_in_world(y, 2)));
        assert_eq!(TileGrid::Mercator.row_lat(1.3, 3), tile_y_to_lat(1.3, 3));
    }

    #[test]
    fn rows_and_latitudes_round_trip() {
        for g in [TileGrid::Mercator, TileGrid::Equirectangular] {
            for lat in [-85.0, -60.0, -1.0, 0.0, 33.3, 85.0] {
                let back = g.row_lat(g.lat_row(lat, 7), 7);
                assert!((back - lat).abs() < 1e-9, "{g:?} {lat} {back}");
            }
        }
    }

    /// The factor undoes the Mercator scale at the latitude MapLibre takes the row to be at.
    #[test]
    fn dem_scale_cancels_the_drawn_mercator_scale() {
        let g = TileGrid::Equirectangular;
        for lat in [-90.0, -45.0, 0.0, 70.0] {
            let drawn = tile_y_to_lat(g.lat_row(lat, 4), 4);
            assert!((g.dem_scale(lat) - math::cos(drawn.to_radians())).abs() < 1e-9);
        }
        assert_eq!(TileGrid::Mercator.dem_scale(70.0), 1.0);
    }

    #[test]
    fn test_pattern_is_deterministic_and_opaque() {
        let a = test_pattern_rgba(3, 5, 2, 64);
        let b = test_pattern_rgba(3, 5, 2, 64);
        assert_eq!(a, b);
        assert_eq!(a.len(), 64 * 64 * 4);
        assert!(a.as_chunks::<4>().0.iter().all(|p| p[3] == 255));
    }
}
