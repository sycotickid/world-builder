//! Colour ramps for map layers. Stops are `(value, [r, g, b])` in ascending value order.

pub type Rgb = [u8; 3];

pub struct Ramp(pub &'static [(f32, Rgb)]);

impl Ramp {
    pub fn at(&self, v: f32) -> Rgb {
        let s = self.0;
        if v <= s[0].0 {
            return s[0].1;
        }
        for w in s.windows(2) {
            let (a, b) = (w[0], w[1]);
            if v <= b.0 {
                let t = (v - a.0) / (b.0 - a.0);
                return [
                    lerp(a.1[0], b.1[0], t),
                    lerp(a.1[1], b.1[1], t),
                    lerp(a.1[2], b.1[2], t),
                ];
            }
        }
        s[s.len() - 1].1
    }
}

#[inline]
fn lerp(a: u8, b: u8, t: f32) -> u8 {
    (f32::from(a) + (f32::from(b) - f32::from(a)) * t).round() as u8
}

/// Bathymetry (m below sea level, negative).
pub const OCEAN: Ramp = Ramp(&[
    (-9000.0, [6, 14, 48]),
    (-5000.0, [14, 38, 96]),
    (-3000.0, [24, 68, 140]),
    (-1000.0, [42, 108, 178]),
    (-(crate::consts::SHELF_BREAK_M as f32), [74, 150, 206]),
    (0.0, [120, 190, 224]),
]);

/// Hypsometric tint for land (m above sea level).
pub const LAND: Ramp = Ramp(&[
    (0.0, [72, 128, 72]),
    (200.0, [104, 152, 84]),
    (600.0, [168, 180, 108]),
    (1200.0, [196, 176, 120]),
    (2000.0, [168, 128, 88]),
    (3200.0, [138, 108, 92]),
    (4500.0, [180, 176, 172]),
    (6000.0, [248, 248, 250]),
]);

pub fn elevation(m: f32) -> Rgb {
    if m < 0.0 { OCEAN.at(m) } else { LAND.at(m) }
}

/// Temperature (°C).
pub const TEMPERATURE: Ramp = Ramp(&[
    (-45.0, [60, 0, 120]),
    (-25.0, [40, 60, 200]),
    (-10.0, [80, 160, 230]),
    (0.0, [200, 230, 250]),
    (10.0, [140, 210, 120]),
    (20.0, [250, 220, 80]),
    (30.0, [240, 120, 40]),
    (40.0, [170, 20, 30]),
]);

/// Precipitation (mm / year).
pub const PRECIP: Ramp = Ramp(&[
    (0.0, [150, 90, 40]),
    (250.0, [220, 190, 120]),
    (500.0, [230, 230, 160]),
    (1000.0, [130, 200, 110]),
    (2000.0, [40, 150, 120]),
    (3500.0, [30, 90, 170]),
    (6000.0, [60, 30, 140]),
]);

/// Population density (people/km², log-ish scale handled by caller).
pub const DENSITY: Ramp = Ramp(&[
    (0.0, [20, 20, 28]),
    (0.2, [60, 40, 90]),
    (0.4, [140, 50, 110]),
    (0.6, [220, 80, 80]),
    (0.8, [250, 170, 60]),
    (1.0, [255, 250, 200]),
]);

/// Generic 0–1 sequential ramp (viridis-like).
pub const SEQUENTIAL: Ramp = Ramp(&[
    (0.0, [68, 1, 84]),
    (0.25, [59, 82, 139]),
    (0.5, [33, 145, 140]),
    (0.75, [94, 201, 98]),
    (1.0, [253, 231, 37]),
]);

/// Categorical colours for ids (plates, regions).
pub fn categorical(id: u32) -> Rgb {
    const P: [Rgb; 12] = [
        [228, 26, 28],
        [55, 126, 184],
        [77, 175, 74],
        [152, 78, 163],
        [255, 127, 0],
        [255, 255, 51],
        [166, 86, 40],
        [247, 129, 191],
        [102, 194, 165],
        [252, 141, 98],
        [141, 160, 203],
        [231, 138, 195],
    ];
    let base = P[(id % 12) as usize];
    let shade = 1.0 - 0.18 * ((id / 12) % 4) as f32;
    [
        (f32::from(base[0]) * shade) as u8,
        (f32::from(base[1]) * shade) as u8,
        (f32::from(base[2]) * shade) as u8,
    ]
}

/// Heat-map ramp for past population density (chronicle era snapshots).
pub const HEAT: Ramp = Ramp(&[
    (0.0, [255, 214, 90]),
    (0.25, [254, 178, 60]),
    (0.5, [253, 141, 60]),
    (0.75, [227, 26, 28]),
    (1.0, [128, 0, 38]),
]);
