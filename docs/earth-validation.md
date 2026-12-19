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

## Results (Standard)

| Metric | Engine 0.9.0 | 0.12.1 | 0.13.1 (current) | Observed |
|---|---|---|---|---|
| Global mean T / P | 15.5 °C / 965 mm | 15.1 °C / 1015 mm | 14.8 °C / 997 mm | 14.2 °C / 983 mm |
| Land mean T / P | 7.7 °C / 623 mm | 8.2 °C / 721 mm | 8.7 °C / 770 mm | 9.4 °C / 725 mm |
| Zonal RMSE T (all / land) | 2.70 / 3.99 K | 1.75 / 1.97 K | 1.75 / 1.92 K | – |
| Zonal RMSE P (all / land) | 432 / 221 mm | 398 / 245 mm | 335 / 215 mm | – |
| Polar P >60°N / >60°S (all surfaces), ratio to obs | 0.39 / 0.37 | 0.58 / 0.55 | 0.51 / 0.49 | 1 |
| Monsoon rain-peak lag, mean of 5 regions | +0.78 mo | −0.12 mo | −0.11 mo | 0 |
| India / Amazon annual P | – | 521 / 1121 mm | 634 / 1269 mm | 1124 / 2303 mm |
| Sahara annual P / Jul T | – | 162 mm / 25 °C | 165 mm / 29 °C | 39 mm / 33 °C |
| Tibet Jan T / W Europe Jan T | – | −19 / −4 °C | −14 / −5 °C | −14 / 1 °C |
| Köppen A / B / C / D / E (% of all land) | 14.0 / 31.1 / 9.7 / 27.9 / 17.4 | 16.5 / 29.3 / 11.3 / 24.9 / 18.0 | 18.5 / 28.5 / 9.6 / 24.9 / 18.6 | 19.0 / 30.2 / 13.4 / 24.6 / 12.8 |
| BW / BS / BWh / Cs | 18.8 / 12.3 / – / 1.0 | 15.1 / 14.2 / 13.2 / 1.5 | 15.9 / 12.6 / 15.3 / 2.4 | BWh 14.2 |
| Antarctica / Greenland ice cover | 81.5 % / 70.8 % | 100 % / 91 % | 100 % / 91 % | 99.7 % / ≈ 80 % |
| Ice outside Antarctica and Greenland | – | 1.38 % of land | 1.29 % of land | ≈ 0.3 % |
| SST anomaly: Gulf Stream / NE Atlantic / Peru / Benguela | – | ≈ 0 everywhere | +3.1 / +5.1 / −3.5 / −3.7 K | warm / warm / cold / cold |
| Climate stage time (Standard) | ≈ 2.5–3.4 s | ≈ 2.9 s | ≈ 3.5–3.8 s | budget 8 s |

Peel's E share (12.8 %) excludes most of Antarctica, which is part of "all land" here. The
"excl. Antarctica" column gives E 10.2 %.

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

7. **Ocean heat transport (0.13.1).** SST anomalies used to be ≈ 0 everywhere, because
   the old local `−u·∇T` estimate gave only a few tenths of a kelvin. The ocean surface is
   now the steady state of `u·∇T = (T_src − T)/τ` (τ = 400 days) along the current's
   heat-carrying flow: geostrophic gyres, circumpolar flow, 30 % of the Ekman drift, and a
   weak overturning limb in basins without a circumpolar channel. `T_src` is the annual EBM
   sea surface, cooled where Ekman upwelling brings deep water up.
   - Warm western boundary currents and the NE Atlantic drift now run +3 to +5 K; the Peru
     and Benguela coasts run −3.5 K.
   - A halocline cap keeps warm anomalies from melting the coldest polar seas.
   - The anomaly enters the EBM as a heat flux, balanced within each latitude band, so it
     moves heat across a basin, not poleward.
   - It also enters the sea-surface temperature directly (70 %) and the sea-level pressure
     (−1.5 hPa/K, lows over warm water).
8. **Cold-air outbreaks.** The ocean tile exchanges heat with the upwind land air:
   10 W m⁻² K⁻¹ when the air is colder, 30 % of that when it is warmer and stable. Winter
   continents cool their downwind seas, as off Asia and N America.
9. **Surface energy partition (Bowen ratio).** Dry soils turn absorbed sunlight into
   sensible heat, so they run hotter than wet ones under the same sun. Monthly soil dryness
   is recent precipitation against a Thornthwaite-like PET. It warms ice-free land by up to
   ≈ 9.5 K × (dryness − 0.2), scaled by the surface insolation. Sahara Jul T rises from 25
   to 29 °C; wet regions cool slightly. The circulation does not see this term: when it did,
   a Sahara heat low pulled the ITCZ into the desert.
10. **High-plateau winter dome.** On high ice-free land, cold-season anomalies are damped by
    up to 35 %. A plateau surface sits above the shallow winter inversion that the coarse EBM
    spreads over the whole continent. Tibet Jan T rises from −19 to −14 °C.
11. **Moisture.** These changes move rain from the tropical oceans to land and the monsoons
    (P_all RMSE 398 → 335 mm, India +22 %, Amazon +13 %):
    - **Warm advection:** poleward flow up the zonal temperature gradient adds slantwise
      ascent, 0.25 day⁻¹ per K/day.
    - **Trade inversion:** background convection is now capped under divergence of
      3 × 10⁻⁶ s⁻¹, down from 8 × 10⁻⁶.
    - **Land convection** weighs more than sea convection (0.4 + 0.8·land).
    - **Lift-driven rain** needs a humid column: the floor drops from 0.35 to 0.25.
    - **Transient-eddy mixing** in the deep tropics drops to 35 %, since eddies are a
      baroclinic process.
12. **Ice from a bare-ground pass.** The ice sheets now see the first pass's ocean heat
    transport through a short EBM run on bare ground (no canopy or desert albedo).
13. **Thermal pressure** goes from 0.8 to 1.2 hPa/K, giving stronger continental highs and
    lows.

## Known remaining biases

- India (≈ 630 vs 1124 mm) and the Amazon (≈ 1270 vs 2300 mm) are still too dry. The
  coarse grid (≈ 220 km) and the monthly wind cannot hold the moisture convergence of a
  monsoon trough, and the model has no organised convective systems.
- Subtropical east coasts (SE China, SE USA, E Australia) get ≈ 400 mm against
  1000–1500 mm. The summer onshore flow on the western flank of the subtropical highs is
  too weak.
- The Namib and Atacama are too wet (≈ 460–510 vs 30–100 mm). The cold coastal water is now
  there (−3.5 K), but no marine inversion caps the upslope rain on the Andes and the
  escarpment.
- Midlatitude land (40–50°) is ≈ 1.8× too wet.
- W Europe winters are still ≈ 6 K too cold. The Jan flow over Europe is southerly because
  the Eurasian thermal high reaches too far west, so the warmer NE Atlantic (+5 K) does not
  reach inland. The Norwegian Sea is −16 °C in Jan against 7 °C observed: the coarse EBM
  freezes it before the warm water arrives.
- Ice outside the two big sheets still covers 1.3 % of land. It sits on the Altiplano, the
  Hindu Kush, Tibet and coastal Alaska. Greenland is 91 % iced against 80 %.
- E Antarctica lacks a "coreless" winter: autumn cools too slowly.
- Procedural worlds: with the new ocean heat transport, alpha's northern polar land ice
  falls from 46 % to 12 %. The other seeds keep their polar ice within 7 points (beta N 75 → 68 %). Ice
  sheets are bistable, so a few tenths of a kelvin of summer warmth decides whether a sheet
  survives.

See also `docs/scorecard.md`: the Earth-likeness scorecard scores *generated* worlds (shape,
rivers, climate shares, continent health) against Earth, with shape references computed from
the same ETOPO1 fixture sampled to the world's mesh.
