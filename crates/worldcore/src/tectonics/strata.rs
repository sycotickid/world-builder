//! Stratigraphy of the sediment cover (SPEC §6.8b), carried per crust parcel through the
//! plate history.
//!
//! Every parcel's cover (`SimState::sed`) is a small stack of lithological units recorded
//! from the environment in which each increment was deposited:
//!
//! * **Shale** (fine clastics): humid-climate fluvial and lacustrine fill, colluvium and
//!   marine mud off river mouths. Weak.
//! * **Sand → sandstone**: fluvial and eolian deposits in warm, dry climates are laid down
//!   as loose sand (weak) and cemented into sandstone once buried under ≈ 500 m of
//!   younger strata (red beds, erg sandstones). Sandstone is resistant: a caprock, once
//!   uplift and erosion bring it back to the surface.
//! * **Carbonate** (limestone): produced in place on warm, shallow continental seas
//!   (shelves and flooded platforms at low latitude, away from river mud). Resistant to
//!   abrasion, but soluble: exposed carbonate dissolves at a rate set by runoff and warmth.
//! * **Evaporite**: closed basins in dry climates. Weak and soluble.
//! * **Basalt**: flood lavas where a hotspot plume lies under continental crust. Resistant.
//!
//! Erosion strips the stack from the top, so what is exposed at the end of the history,
//! and what lies directly beneath it, follow from the parcel's drift through climate
//! belts, its sea-level history and its uplift. The top units set the cover's
//! erodibility in the deep-time stream-power law (`surface::erodibility_layered`), so
//! resistant caps over weak strata erode differentially, and they drive the mesa and
//! karst processes of the finished map (`landforms::layered`).

/// Units per parcel; when a new unit arrives on a full stack the thinnest adjacent pair
/// is merged.
pub const LAYERS: usize = 6;

/// Burial depth (m) at which sand is cemented into sandstone.
pub const LITHIFY_M: f32 = 500.0;

/// Lithology of a stratigraphic unit (`Lith as u8` in `Geology::lith_top`).
#[repr(u8)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lith {
    Shale = 0,
    Sandstone = 1,
    Carbonate = 2,
    Evaporite = 3,
    Basalt = 4,
    /// Loose dry-climate sand (dunes, alluvium); cemented into sandstone once buried
    /// under `LITHIFY_M` of younger strata.
    Sand = 5,
    /// No sedimentary cover: crystalline basement (or oceanic crust) at the surface.
    Basement = 255,
}

impl Lith {
    pub fn from_u8(v: u8) -> Self {
        match v {
            0 => Self::Shale,
            1 => Self::Sandstone,
            2 => Self::Carbonate,
            3 => Self::Evaporite,
            4 => Self::Basalt,
            5 => Self::Sand,
            _ => Self::Basement,
        }
    }

    /// Mechanical erodibility of the unit on the scale of `surface::erodibility`
    /// (1 = soft sediment, 0.2 = old basement).
    pub fn k(self) -> f32 {
        match self {
            Self::Shale | Self::Evaporite | Self::Sand => 1.0,
            Self::Sandstone => 0.45,
            Self::Carbonate => 0.4,
            Self::Basalt => 0.35,
            Self::Basement => 0.3,
        }
    }

    /// Resistant units that hold up cliffs over weak strata (caprock).
    pub fn resistant(self) -> bool {
        matches!(self, Self::Sandstone | Self::Carbonate | Self::Basalt)
    }

    /// Weak units that retreat from under a caprock.
    pub fn weak(self) -> bool {
        matches!(self, Self::Shale | Self::Evaporite | Self::Sand)
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Shale => "shale",
            Self::Sandstone => "sandstone",
            Self::Carbonate => "limestone",
            Self::Evaporite => "evaporite",
            Self::Basalt => "basalt",
            Self::Sand => "sand",
            Self::Basement => "basement",
        }
    }
}

/// Depth scale (m) over which units below the surface still set the erodibility (the
/// weighting kernel falls linearly to zero at twice this depth).
const K_DEPTH: f32 = 60.0;

/// Layered cover of one parcel, bottom unit first.
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct Column {
    pub kind: [u8; LAYERS],
    pub th: [f32; LAYERS],
    pub n: u8,
    /// Time (Myr) the top carbonate has been exposed subaerially (0 when buried, drowned
    /// or not carbonate).
    pub exposed_myr: f32,
}

impl Column {
    /// A single unit of `m` metres.
    pub fn of(kind: Lith, m: f32) -> Self {
        let mut c = Self::default();
        c.deposit(kind, m);
        c
    }

    pub fn total(&self) -> f32 {
        self.th[..self.n as usize].iter().sum()
    }

    pub fn top(&self) -> Lith {
        match self.n {
            0 => Lith::Basement,
            n => Lith::from_u8(self.kind[n as usize - 1]),
        }
    }

    pub fn top_m(&self) -> f32 {
        match self.n {
            0 => 0.0,
            n => self.th[n as usize - 1],
        }
    }

    /// Weak strata (m) directly beneath the top unit, down to the next resistant unit.
    pub fn weak_below(&self) -> f32 {
        let mut m = 0.0;
        for i in (0..(self.n as usize).saturating_sub(1)).rev() {
            if !Lith::from_u8(self.kind[i]).weak() {
                break;
            }
            m += self.th[i];
        }
        m
    }

    /// Adds `m` metres of `kind` on top.
    pub fn deposit(&mut self, kind: Lith, m: f32) {
        if m <= 0.0 || kind == Lith::Basement {
            return;
        }
        let n = self.n as usize;
        if n > 0 && self.kind[n - 1] == kind as u8 {
            self.th[n - 1] += m;
            return;
        }
        if n == LAYERS {
            // Merge the thinnest adjacent pair below the top into its thicker member.
            let mut best = 0;
            for i in 1..LAYERS - 1 {
                if self.th[i] + self.th[i + 1] < self.th[best] + self.th[best + 1] {
                    best = i;
                }
            }
            if self.th[best + 1] > self.th[best] {
                self.kind[best] = self.kind[best + 1];
            }
            self.th[best] += self.th[best + 1];
            for i in best + 1..LAYERS - 1 {
                self.kind[i] = self.kind[i + 1];
                self.th[i] = self.th[i + 1];
            }
            self.n -= 1;
        }
        let n = self.n as usize;
        self.kind[n] = kind as u8;
        self.th[n] = m;
        self.n += 1;
    }

    /// Strips `m` metres from the top.
    pub fn erode(&mut self, mut m: f32) {
        while m > 0.0 && self.n > 0 {
            let i = self.n as usize - 1;
            if self.th[i] > m {
                self.th[i] -= m;
                return;
            }
            m -= self.th[i];
            self.th[i] = 0.0;
            self.n -= 1;
        }
    }

    /// Removes `m` metres from the bottom of the stack (the oldest strata, turned to crust
    /// by deep burial).
    pub fn bury(&mut self, mut m: f32) {
        let mut gone = 0;
        while m > 0.0 && gone < self.n as usize {
            if self.th[gone] > m {
                self.th[gone] -= m;
                break;
            }
            m -= self.th[gone];
            gone += 1;
        }
        if gone > 0 {
            let n = self.n as usize;
            self.kind.copy_within(gone..n, 0);
            self.th.copy_within(gone..n, 0);
            for i in n - gone..n {
                self.kind[i] = 0;
                self.th[i] = 0.0;
            }
            self.n -= gone as u8;
        }
    }

    /// Diagenesis: sand buried under `LITHIFY_M` of younger strata is cemented into
    /// sandstone.
    pub fn lithify(&mut self) {
        let mut over = 0.0;
        for i in (0..self.n as usize).rev() {
            if over >= LITHIFY_M && self.kind[i] == Lith::Sand as u8 {
                self.kind[i] = Lith::Sandstone as u8;
            }
            over += self.th[i];
        }
    }

    /// Matches the stack to the authoritative cover thickness `sed` (absorbs rounding and
    /// any change made outside the surface processes: excess is stripped from the top,
    /// a deficit is added as shale).
    pub fn fit(&mut self, sed: f32) {
        let t = self.total();
        if t > sed {
            self.erode(t - sed);
        } else if sed - t > 0.01 {
            self.deposit(Lith::Shale, sed - t);
        }
        if self.n == 0 {
            self.exposed_myr = 0.0;
        }
    }

    /// Erodibility of the cover, weighting each unit by its share of the top ≈ 120 m (a
    /// resistant cap protects the weak rock beneath it while it lasts). Shale-only cover
    /// gives 1, as before stratigraphy was tracked.
    pub fn cover_k(&self) -> f32 {
        // Triangular depth kernel 1 − z/2L (integrated exactly per unit).
        let cum = |z: f32| {
            let z = z.min(2.0 * K_DEPTH);
            z - z * z / (4.0 * K_DEPTH)
        };
        let (mut z, mut acc, mut wsum) = (0.0f32, 0.0f32, 0.0f32);
        for i in (0..self.n as usize).rev() {
            let w = cum(z + self.th[i]) - cum(z);
            acc += w * Lith::from_u8(self.kind[i]).k();
            wsum += w;
            z += self.th[i];
            if z >= 2.0 * K_DEPTH {
                break;
            }
        }
        if wsum > 1e-6 { acc / wsum } else { 1.0 }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stack_deposits_erodes_and_merges() {
        let mut c = Column::of(Lith::Shale, 300.0);
        c.deposit(Lith::Sandstone, 80.0);
        assert_eq!(c.top(), Lith::Sandstone);
        assert!((c.weak_below() - 300.0).abs() < 1e-3);
        assert!(c.cover_k() < 0.6);
        c.erode(100.0);
        assert_eq!(c.top(), Lith::Shale);
        assert!((c.total() - 280.0).abs() < 1e-3);
        assert!((c.cover_k() - 1.0).abs() < 1e-6);
        for i in 0..20 {
            let k = if i % 2 == 0 {
                Lith::Carbonate
            } else {
                Lith::Shale
            };
            c.deposit(k, 10.0 + i as f32);
        }
        assert_eq!(c.n as usize, LAYERS);
        assert!((c.total() - (280.0 + (0..20).map(|i| 10.0 + i as f32).sum::<f32>())).abs() < 1e-2);
        c.fit(50.0);
        assert!((c.total() - 50.0).abs() < 1e-3);
        c.erode(1e9);
        assert_eq!(c.top(), Lith::Basement);
    }

    #[test]
    fn burial_removes_the_oldest_units() {
        let mut c = Column::of(Lith::Shale, 300.0);
        c.deposit(Lith::Sand, 200.0);
        c.deposit(Lith::Carbonate, 50.0);
        c.bury(100.0);
        assert_eq!(c.n, 3);
        assert!((c.th[0] - 200.0).abs() < 1e-3);
        c.bury(350.0);
        assert_eq!(c.n, 2);
        assert_eq!(c.kind[0], Lith::Sand as u8);
        assert!((c.total() - 100.0).abs() < 1e-3);
        assert_eq!(c.top(), Lith::Carbonate);
        c.bury(1e9);
        assert_eq!(c.n, 0);
        assert_eq!(c.top(), Lith::Basement);
    }
}
