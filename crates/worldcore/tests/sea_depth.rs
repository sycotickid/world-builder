//! Smooth sea colouring depth: sea stays sea, land is untouched, contours are continuous
//! (no jumps between neighbouring pixels beyond the sub-cell detail), deterministic.

use worldcore::config::{Quality, WorldConfig};
use worldcore::math;
use worldcore::render::Sampler;

#[test]
fn sea_depth_is_smooth_and_consistent() {
    let cfg = WorldConfig {
        seed: "shelf".into(),
        quality: Quality::Draft,
        ..Default::default()
    };
    let w = worldcore::terrain::noise_world(&cfg);
    w.warm_caches();
    let mut s = Sampler::new(&w);
    let mut s2 = Sampler::new(&w);
    let (mut sea, mut max_step, mut max_lin) = (0, 0.0f32, 0.0f32);
    for i in 0..60 {
        let lat = -60.0 + 2.0 * f64::from(i);
        let mut prev: Option<(f32, f32)> = None;
        for j in 0..2000 {
            let lon = -180.0 + 0.18 * f64::from(j);
            let p = math::from_lat_lon(lat, lon);
            let e = s.elevation(p);
            let c = s.color_elevation(p);
            assert_eq!(c.to_bits(), s2.color_elevation(p).to_bits());
            if e >= 0.0 {
                assert_eq!(c, e, "land unchanged");
                prev = None;
                continue;
            }
            assert!(c < 0.0, "sea stays sea");
            sea += 1;
            if let Some((q, ql)) = prev {
                max_step = max_step.max((c - q).abs());
                max_lin = max_lin.max((e - ql).abs());
            }
            prev = Some((c, e));
        }
    }
    assert!(sea > 1000);
    // ~20 km steps: the smooth depth has no cliffs beyond those of the linear surface.
    assert!(
        max_step < 1.25 * max_lin,
        "largest step between sea pixels {max_step} m (linear {max_lin} m)"
    );
}
