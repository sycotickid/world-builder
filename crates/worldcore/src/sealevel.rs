//! Sea-level solve (SPEC §6.4): find the level at which the area-weighted fraction of
//! cells below it equals the target ocean fraction.

use rayon::prelude::*;

/// Returns the raw elevation that becomes the new sea level (subtract it to re-reference).
pub fn solve(raw: &[f32], area: &[f64], ocean_fraction: f64) -> f32 {
    let mut idx: Vec<u32> = (0..raw.len() as u32).collect();
    // A total order (ties broken by index), so the parallel sort is deterministic.
    idx.par_sort_unstable_by(|&a, &b| raw[a as usize].total_cmp(&raw[b as usize]).then(a.cmp(&b)));
    let total: f64 = area.iter().sum();
    let target = ocean_fraction.clamp(0.0, 1.0) * total;
    let lowest = raw[*idx.first().expect("non-empty") as usize];
    let highest = raw[*idx.last().expect("non-empty") as usize];
    // No ocean: everything stays above the level (the lowest cell is land, not at 0).
    if target <= 0.0 {
        return lowest - 1.0;
    }
    let mut acc = 0.0;
    for (k, &i) in idx.iter().enumerate() {
        acc += area[i as usize];
        if acc >= target {
            match idx.get(k + 1) {
                // Midway to the next value so the boundary cell lands just below sea level.
                Some(&j) => return 0.5 * (raw[i as usize] + raw[j as usize]),
                None => break,
            }
        }
    }
    // All ocean (or a summation shortfall at the top): even the highest cell is under water.
    highest + 1.0
}

/// Area-weighted fraction of cells with elevation below zero.
pub fn ocean_fraction(elev: &[f32], area: &[f64]) -> f64 {
    let total: f64 = area.iter().sum();
    let wet: f64 = elev
        .iter()
        .zip(area)
        .filter(|(e, _)| **e < 0.0)
        .map(|(_, a)| *a)
        .sum();
    wet / total
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hits_target_fraction() {
        let raw: Vec<f32> = (0..1000).map(|i| ((i * 37) % 1000) as f32).collect();
        let area = vec![1.0; 1000];
        let sl = solve(&raw, &area, 0.71);
        let rel: Vec<f32> = raw.iter().map(|e| e - sl).collect();
        assert!((ocean_fraction(&rel, &area) - 0.71).abs() < 0.002);
    }
}
