//! Climate (SPEC §6.5–6.6). Implemented in M4.

/// Monthly climate fields per cell.
#[derive(Clone, Debug, Default)]
pub struct Climate {
    /// °C, 12 months.
    pub temp: Vec<[f32; 12]>,
    /// mm per month.
    pub precip: Vec<[f32; 12]>,
    /// Surface wind (east, north) m/s per month.
    pub wind: Vec<[[f32; 2]; 12]>,
    /// Ocean surface current (east, north) m/s, annual.
    pub current: Vec<[f32; 2]>,
    /// Daily-mean TOA insolation W/m² per month.
    pub insolation: Vec<[f32; 12]>,
    /// Jet stream polylines per month: (lat, lon) degrees with speed m/s.
    pub jets: Vec<Vec<Vec<[f32; 3]>>>,
    /// Effective global mean surface temperature (°C).
    pub global_mean_c: f32,
}

impl Climate {
    pub fn annual_temp(&self, c: usize) -> f32 {
        self.temp[c].iter().sum::<f32>() / 12.0
    }
    pub fn annual_precip(&self, c: usize) -> f32 {
        self.precip[c].iter().sum()
    }
}
