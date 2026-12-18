//! Köppen–Geiger classification after Kottek et al. (2006), from monthly T (°C) and P (mm).

use super::climate_input::is_summer;
use crate::palette::Rgb;

/// Sentinel for ocean cells.
pub const KOPPEN_OCEAN: u8 = 255;
/// Number of land classes (ids `0..KOPPEN_COUNT`).
pub const KOPPEN_COUNT: usize = 31;

pub const AF: u8 = 0;
pub const AM: u8 = 1;
pub const AW: u8 = 2;
pub const AS: u8 = 3;
pub const BWH: u8 = 4;
pub const BWK: u8 = 5;
pub const BSH: u8 = 6;
pub const BSK: u8 = 7;
pub const CSA: u8 = 8;
pub const CSB: u8 = 9;
pub const CSC: u8 = 10;
pub const CWA: u8 = 11;
pub const CWB: u8 = 12;
pub const CWC: u8 = 13;
pub const CFA: u8 = 14;
pub const CFB: u8 = 15;
pub const CFC: u8 = 16;
pub const DSA: u8 = 17;
pub const DWA: u8 = 21;
pub const DFA: u8 = 25;
pub const DFB: u8 = 26;
pub const DFC: u8 = 27;
pub const DFD: u8 = 28;
pub const ET: u8 = 29;
pub const EF: u8 = 30;

const CODES: [&str; KOPPEN_COUNT] = [
    "Af", "Am", "Aw", "As", "BWh", "BWk", "BSh", "BSk", "Csa", "Csb", "Csc", "Cwa", "Cwb", "Cwc",
    "Cfa", "Cfb", "Cfc", "Dsa", "Dsb", "Dsc", "Dsd", "Dwa", "Dwb", "Dwc", "Dwd", "Dfa", "Dfb",
    "Dfc", "Dfd", "ET", "EF",
];

/// Standard Köppen map colours (Peel et al. 2007 / Kottek et al. 2006 conventions).
const COLORS: [Rgb; KOPPEN_COUNT] = [
    [0, 0, 255],
    [0, 120, 255],
    [70, 170, 250],
    [120, 195, 250],
    [255, 0, 0],
    [255, 150, 150],
    [245, 165, 0],
    [255, 220, 100],
    [255, 255, 0],
    [200, 200, 0],
    [150, 150, 0],
    [150, 255, 150],
    [100, 200, 100],
    [50, 150, 50],
    [200, 255, 80],
    [100, 255, 80],
    [50, 200, 0],
    [255, 0, 255],
    [200, 0, 200],
    [150, 50, 150],
    [150, 100, 150],
    [170, 175, 255],
    [90, 120, 220],
    [75, 80, 180],
    [50, 0, 135],
    [0, 255, 255],
    [55, 200, 255],
    [0, 125, 125],
    [0, 70, 95],
    [178, 178, 178],
    [102, 102, 102],
];

/// Köppen code such as `"Cfb"`; `"Ocean"` for the sentinel.
pub fn koppen_code(k: u8) -> &'static str {
    match CODES.get(k as usize) {
        Some(s) => s,
        None if k == KOPPEN_OCEAN => "Ocean",
        None => "?",
    }
}

pub fn koppen_color(k: u8) -> Rgb {
    COLORS.get(k as usize).copied().unwrap_or([28, 44, 78])
}

/// Classifies one land location. `northern` selects the summer half-year (Apr–Sep in the
/// north, Oct–Mar in the south).
pub fn classify(t: &[f32; 12], p: &[f32; 12], northern: bool) -> u8 {
    let t_ann = t.iter().sum::<f32>() / 12.0;
    let p_ann: f32 = p.iter().sum();
    let t_min = t.iter().copied().fold(f32::INFINITY, f32::min);
    let t_max = t.iter().copied().fold(f32::NEG_INFINITY, f32::max);
    let p_min = p.iter().copied().fold(f32::INFINITY, f32::min);

    // E: polar.
    if t_max < 10.0 {
        return if t_max > 0.0 { ET } else { EF };
    }

    let (mut ps_min, mut ps_max, mut pw_min, mut pw_max) =
        (f32::INFINITY, 0f32, f32::INFINITY, 0f32);
    let (mut p_summer, mut p_winter) = (0f32, 0f32);
    for (m, &pm) in p.iter().enumerate() {
        if is_summer(m, northern) {
            ps_min = ps_min.min(pm);
            ps_max = ps_max.max(pm);
            p_summer += pm;
        } else {
            pw_min = pw_min.min(pm);
            pw_max = pw_max.max(pm);
            p_winter += pm;
        }
    }

    // B: arid. Threshold in cm-equivalent units (Kottek: Pann < 10 Pth).
    let p_th = if p_winter >= p_ann * (2.0 / 3.0) {
        2.0 * t_ann
    } else if p_summer >= p_ann * (2.0 / 3.0) {
        2.0 * t_ann + 28.0
    } else {
        2.0 * t_ann + 14.0
    };
    if p_ann < 10.0 * p_th {
        let desert = p_ann < 5.0 * p_th;
        let hot = t_ann >= 18.0;
        return match (desert, hot) {
            (true, true) => BWH,
            (true, false) => BWK,
            (false, true) => BSH,
            (false, false) => BSK,
        };
    }

    // A: equatorial.
    if t_min >= 18.0 {
        return if p_min >= 60.0 {
            AF
        } else if p_ann >= 25.0 * (100.0 - p_min) {
            AM
        } else if ps_min < 60.0 && ps_min < pw_min {
            AS
        } else {
            AW
        };
    }

    // C (warm temperate) or D (snow).
    let second = if ps_min < pw_min && pw_max > 3.0 * ps_min && ps_min < 40.0 {
        0 // s
    } else if pw_min < ps_min && ps_max > 10.0 * pw_min {
        1 // w
    } else {
        2 // f
    };
    let warm = t.iter().filter(|&&x| x >= 10.0).count();
    let third = if t_max >= 22.0 {
        0
    } else if warm >= 4 {
        1
    } else if t_min > -38.0 {
        2
    } else {
        3
    };
    if t_min > -3.0 {
        CSA + second * 3 + third.min(2)
    } else {
        DSA + second * 4 + third
    }
}
