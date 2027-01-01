//! Drainage areas of a solved patch, in four bytes a cell whether or not ice lies upstream.

/// Runoff-weighted drainage areas (km²) of a patch's cells, inflow from beyond the rim
/// included.
#[derive(Clone, Debug, PartialEq)]
pub enum Areas {
    /// No ice upstream: the water that flows today also shaped the ground.
    Same(Vec<f32>),
    /// Near ice: the area that shapes the ground, as if no ice lay on it, and that of the
    /// water that flows today, as [`to_code`]s.
    NearIce { shape: Vec<u16>, water: Vec<u16> },
}

/// Exponent below the smallest area a code holds: 2⁻²⁸ km², far below the area of one cell.
const LEAST_EXPONENT: u32 = 127 - 28;
const DROPPED_BITS: u32 = 13;
const FIRST_CODE: u32 = LEAST_EXPONENT << (23 - DROPPED_BITS);

/// An area in two bytes: a float with 6 bits of exponent and 10 of mantissa, so off by at
/// most 0.05 %. Larger areas have larger codes, and only no area at all has code 0.
pub fn to_code(area: f32) -> u16 {
    if area <= 0.0 {
        return 0;
    }
    let rounded = (area.to_bits() + (1 << (DROPPED_BITS - 1))) >> DROPPED_BITS;
    rounded
        .saturating_sub(FIRST_CODE)
        .clamp(1, u32::from(u16::MAX)) as u16
}

pub fn from_code(code: u16) -> f32 {
    if code == 0 {
        return 0.0;
    }
    f32::from_bits((u32::from(code) + FIRST_CODE) << DROPPED_BITS)
}

impl Areas {
    pub fn new(shape: Vec<f32>, water: Option<Vec<f32>>) -> Self {
        let codes = |areas: Vec<f32>| areas.into_iter().map(to_code).collect();
        match water {
            None => Self::Same(shape),
            Some(water) => Self::NearIce {
                shape: codes(shape),
                water: codes(water),
            },
        }
    }

    /// Area (km²) that shapes the ground at cell `k`.
    pub fn shape(&self, k: usize) -> f32 {
        match self {
            Self::Same(areas) => areas[k],
            Self::NearIce { shape, .. } => from_code(shape[k]),
        }
    }

    /// Area (km²) of the water that flows today at cell `k`.
    pub fn water(&self, k: usize) -> f32 {
        match self {
            Self::Same(areas) => areas[k],
            Self::NearIce { water, .. } => from_code(water[k]),
        }
    }

    pub fn bytes(&self) -> usize {
        match self {
            Self::Same(areas) => std::mem::size_of_val(&areas[..]),
            Self::NearIce { shape, water } => {
                std::mem::size_of_val(&shape[..]) + std::mem::size_of_val(&water[..])
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn codes_keep_areas_and_their_order() {
        assert_eq!((to_code(0.0), from_code(0)), (0, 0.0));
        let areas: Vec<f32> = (0..6000).map(|k| 1e-7 * 1.0065f32.powi(k)).collect();
        assert!(areas[areas.len() - 1] > 5e9);
        let mut before = 0;
        for &area in &areas {
            let code = to_code(area);
            assert!(code > before, "{area} km²");
            let error = (from_code(code) / area - 1.0).abs();
            assert!(error <= 1.0 / 2048.0, "{area} km² is off by {error}");
            before = code;
        }
        assert_eq!((to_code(1e-12), to_code(1e30)), (1, u16::MAX));
    }
}
