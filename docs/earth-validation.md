# Earth climate validation

`crates/worldcore/tests/earth_climate.rs` runs the climate stage, the recent epoch and the
biome/Köppen classification on real Earth topography and compares the result with observed
climatologies. It is ignored by default:

```sh
cargo test --release -p terraforge-worldcore --test earth_climate -- --ignored --nocapture
# optional maps (temperature, precipitation, Köppen, biome, satellite, ice):
EARTH_PNG_DIR=some/dir cargo test --release -p terraforge-worldcore --test earth_climate -- --ignored --nocapture
```

## Setup

- **Topography:** NOAA ETOPO1 Ice Surface (public domain), 0.5° (`tests/fixtures/earth_etopo1_0p5deg.i16`,
  720×360 little-endian i16, 518 KB). Each cell takes the majority land/sea class of 9
  sub-samples and the mean height of that class. It is sampled to the Standard mesh (163,842 cells).
- **Planet:** radius 1 R⊕, tilt 23.44°, 24 h day, 1 bar. Sea level comes from the DEM. No tectonics.
- **Atmosphere:** pre-industrial CO₂ 280 ppm and CH₄ 700 ppb. The model is calibrated to the
  equilibrium climate. Today's ≈ 1 K of transient warming is within the tolerance.
- **Ice:** `climate::Options { surface_includes_ice: true }`. ETOPO's ice surface already
  contains the sheets, so the modelled ice thickness does not raise the surface a second time.
- **Observations (hard-coded, sources in the test's doc comment):**
  - zonal means: NCEP/NCAR Reanalysis 1 2-m air temperature and GPCP v2.3 precipitation, 1991–2020;
  - land-only zonal means and 14 regional monthly cycles: University of Delaware v5.01, 1981–2010;
  - Köppen land shares: Peel, Finlayson & McMahon (2007), HESS 11, 1633–1644.

## Results (Standard, before → after this change)

| Metric | Before (engine 0.9.0) | After (0.10.2) | Observed |
|---|---|---|---|
| Global mean T / P | 15.5 °C / 965 mm | 15.1 °C / 1015 mm | 14.2 °C / 983 mm |
| Land mean T / P | 7.7 °C / 623 mm | 8.2 °C / 719 mm | 9.4 °C / 725 mm |
| Zonal RMSE T (all / land) | 2.70 / 3.99 K | 1.75 / 1.97 K | – |
| Zonal RMSE P (all / land) | 432 / 221 mm | 398 / 245 mm | – |
| Polar P >60°N / >60°S (all surfaces), ratio to obs | 0.39 / 0.37 | 0.58 / 0.55 | 1 |
| Polar land P 60–90°N, ratio to obs | not recorded | 1.05–1.2 | 1 |
| Monsoon rain-peak lag (India, W Africa, N Australia, S Africa, Amazon) | +0.7, +0.8, +0.9, +1.2, +0.3 (mean +0.78 mo) | −0.5, 0.0, +0.2, +0.3, −0.6 (mean −0.12 mo) | 0 |
| Köppen A / B / C / D / E (% of all land) | 14.0 / 31.1 / 9.7 / 27.9 / 17.4 | 16.5 / 29.3 / 11.3 / 24.9 / 18.0 | 19.0 / 30.2 / 13.4 / 24.6 / 12.8 |
| BW / BS / BWh / Cs | 18.8 / 12.3 / – / 1.0 | 15.1 / 14.2 / 13.2 / 1.5 | BWh 14.2 |
| Antarctica / Greenland ice cover | 81.5 % / 70.8 % | 100 % / 91 % | 99.7 % / ≈ 80 % |
| Ice outside Antarctica and Greenland | – | 1.4 % of land | ≈ 0.3 % |
| Climate stage time (Standard) | ≈ 2.5–3.4 s | ≈ 2.7–3.3 s | budget 8 s |

Peel's E share (12.8 %) excludes most of Antarctica, which is part of "all land" here. The
"excl. Antarctica" column gives E 9.6 %.

## What changed

1. **Two-tile EBM.** Each coarse cell has separate land and ocean surface temperatures,
   heat capacities and albedos. A single mixed cell gave coastal land the ocean's inertia
   and delayed the monsoon by about a month.
2. **Centred time stepping (θ = 0.55)** and a half-month lead of the land heating in the
   circulation. Together with item 1, these put the tropical rain peaks on time.
3. **Equilibrium ice sheets** (`climate/icesheet.rs`). The sheets start from the glacial
   maximum and use a Nye profile, positive-degree-day mass balance and ice-albedo cooling.
   A sheet survives while its *integrated* balance is non-negative. The sheets feed back on
   the EBM through albedo and surface height. Cold, snowy polar land now carries ice sheets
   instead of tundra.
4. **Forest snow masking, plateau heating and the ice-sheet winter inversion.**
5. **Maritime advection** with the upwind sea surface, which gives mild western coasts in
   the westerlies.
6. **Stronger transient-eddy moisture mixing**, which roughly doubles polar ocean
   precipitation and brings polar land precipitation to Earth's level.

## Known remaining biases

- The Indian monsoon (≈ 520 vs 1124 mm) and the Amazon (≈ 1120 vs 2300 mm) are too dry, and
  the tropical oceans too wet. Moist convection is not land-coupled enough.
- Subtropical land (20–30°) is half as wet as observed. The Sahara is too wet (160 vs 39 mm)
  and its summers too cool.
- W Europe winters are still ≈ 7 K too cold. The coarse EBM mixes cold continental air too
  far west.
- The Tibetan Plateau's winters are ≈ 5 K too cold. Small ice caps grow on high cold
  plateaus and in the Canadian Arctic, so ice outside the two big sheets is about 1.4 % of
  land, against 0.3 % observed.
- E Antarctica lacks a "coreless" winter: autumn cools too slowly.
- Greenland ice cover overshoots: 91 % against 80 %.
