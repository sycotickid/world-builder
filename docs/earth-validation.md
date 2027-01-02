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

| Metric | Engine 0.9.0 | 0.12.1 | 0.13.1–0.16.8 | 0.16.9 | 0.16.10 | 0.16.12 | 0.16.28-biome2 | Observed |
|---|---|---|---|---|---|---|---|---|
| Global mean T / P | 15.5 °C / 965 mm | 15.1 °C / 1015 mm | 14.8 °C / 997 mm | 14.8 °C / 973 mm | 15.1 °C / 980 mm | 14.2 °C / 946 mm | 14.3 °C / 999 mm | 14.2 °C / 983 mm |
| Land mean T / P | 7.7 °C / 623 mm | 8.2 °C / 721 mm | 8.7 °C / 770 mm | 8.7 °C / 704 mm | 9.2 °C / 707 mm | 8.2 °C / 693 mm | 8.3 °C / 712 mm | 9.4 °C / 725 mm |
| Zonal RMSE T (all / land) | 2.70 / 3.99 K | 1.75 / 1.97 K | 1.75 / 1.92 K | 1.74 / 1.95 K | 1.66 / 1.67 K | 1.26 / 1.97 K | 1.23 / 1.88 K | – |
| Zonal RMSE P (all / land) | 432 / 221 mm | 398 / 245 mm | 335 / 215 mm | 328 / 183 mm | 334 / 178 mm | 291 / 162 mm | 215 / 140 mm | – |
| Land P 40–50°N, ratio to obs | – | – | 1.81 | 1.49 | 1.46 | 1.38 | – | 1 |
| Polar P >60°N / >60°S (all surfaces), ratio to obs | 0.39 / 0.37 | 0.58 / 0.55 | 0.51 / 0.49 | 0.52 / 0.54 | 0.51 / 0.53 | 0.48 / 0.50 | 0.58 / 0.62 | 1 |
| Monsoon rain-peak lag, mean of 5 regions | +0.78 mo | −0.12 mo | −0.11 mo | −0.14 mo | −0.15 mo | −0.33 mo | −0.35 mo | 0 |
| India / Amazon annual P | – | 521 / 1121 mm | 634 / 1269 mm | 615 / 1393 mm | 601 / 1386 mm | 629 / 1273 mm | 784 / 1503 mm | 1124 / 2303 mm |
| Namib / Atacama annual P (coast boxes) | – | – | 508 / 458 mm | 81 / 153 mm | 99 / 169 mm | 139 / 259 mm | 64 / 174 mm | ≈ 100 / 30 mm |
| SE China / SE USA / E Australia annual P | – | – | 393 / 471 / 360 mm | 391 / 399 / 353 mm | 398 / 447 / 381 mm | 449 / 427 / 375 mm | 656 / 667 / 823 mm | ≈ 1500 / 1300 / 1000 mm |
| Siberia / Canada / Mediterranean annual P | – | – | 592 / 758 / 1070 mm | 513 / 688 / 1001 mm | 490 / 647 / 1008 mm | 466 / 607 / 999 mm | 409 / 593 / 888 mm | 384 / 458 / 678 mm |
| Sahara annual P / Jul T | – | 162 mm / 25 °C | 165 mm / 29 °C | 153 mm / 29 °C | 153 mm / 29 °C | 232 mm / 28 °C | 165 mm / – | 39 mm / 33 °C |
| Tibet Jan T / annual P | – | −19 °C / – | −14 °C / 373 mm | −14 °C / 202 mm | −13 °C / 218 mm | −15 °C / 201 mm | – / 190 mm | −14 °C / 336 mm |
| W Europe Jan T | – | −4 °C | −5 °C | −5 °C | −5 °C | −5 °C | – | 1 °C |
| Köppen A / B / C / D / E (% of all land) | 14.0 / 31.1 / 9.7 / 27.9 / 17.4 | 16.5 / 29.3 / 11.3 / 24.9 / 18.0 | 18.5 / 28.5 / 9.6 / 24.9 / 18.6 | 18.3 / 31.6 / 8.3 / 23.6 / 18.1 | 18.4 / 31.1 / 8.8 / 24.6 / 17.0 | 18.0 / 28.7 / 11.8 / 26.5 / 15.1 | 17.7 / 28.4 / 12.3 / 26.6 / 15.0 | 19.0 / 30.2 / 13.4 / 24.6 / 12.8 |
| BW / BS / BWh / Cs | 18.8 / 12.3 / – / 1.0 | 15.1 / 14.2 / 13.2 / 1.5 | 15.9 / 12.6 / 15.3 / 2.4 | 18.7 / 12.9 / 17.0 / 2.1 | 17.8 / 13.3 / 16.4 / 2.1 | 14.4 / 14.3 / 13.1 / 2.9 | 11.7 / 16.8 / 10.3 / 2.8 | BWh 14.2 |
| Antarctica / Greenland ice cover | 81.5 % / 70.8 % | 100 % / 91 % | 100 % / 91 % | 100 % / 91 % | 100 % / 75 % | 100 % / 73 % | 100 % / 73 % | 99.7 % / ≈ 80 % |
| Ice outside Antarctica and Greenland | – | 1.38 % of land | 1.29 % of land | 1.15 % of land | 0.23 % of land | 0.19 % of land | 0.19 % of land | ≈ 0.3 % |
| Land runoff (mm/yr) / runoff ratio | – | – | – | 296 / 0.42 (bucket: 256 / 0.36) | 294 / 0.42 | 285 / 0.41 | 273 / 0.38 | ≈ 270 / 0.35 |
| SST anomaly: Gulf Stream / NE Atlantic / Peru / Benguela | – | ≈ 0 everywhere | +3.1 / +5.1 / −3.5 / −3.7 K | unchanged | +3.1 / +5.0 / −3.5 / −3.5 K | +3.0 / +4.8 / −3.6 / −3.6 K | +3.0 / +4.9 / −3.6 / −3.6 K | warm / warm / cold / cold |
| Climate stage time (Standard) | ≈ 2.5–3.4 s | ≈ 2.9 s | ≈ 3.5–3.8 s | see PR (machine shared) | not measured (machine shared) | see PR (machine shared) | – | budget 8 s |

Peel's E share (12.8 %) excludes most of Antarctica, which is part of "all land" here. The
"excl. Antarctica" column gives E 6.3 % at 0.16.12 (8.5 % at 0.16.10).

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


### 0.16.9 (R12)

Re-run on the 0.16.7 base before release: the Earth harness gives the same numbers as
before the rebase on both sides (master 0.16.7 matches the 0.13.1 column, the branch the
current one). R11 (0.16.8) changes only the plate history, which the Earth harness does not
use.


14. **Marine-inversion cap** (Klein & Hartmann 1993; Wood & Bretherton 2006; Garreaud et al.
    2010). Over the subtropical sea an inversion-strength proxy combines the coldness of the
    sea against the zonal mean (the free troposphere is nearly uniform in the tropics) with
    the large-scale subsidence: `EIS* = 1.0·ΔSST_cold + 1.5·min(div/3×10⁻⁶ s⁻¹, 3)`. It is
    carried onshore along the steering wind (800 km fade). On land it caps the lift and
    convective rain rates by `exp(−(EIS*·(1 + 0.8·z_km) − 1.5)⁺/1.2)`: terrain rising
    through the inversion meets only dry subsiding air. Namib 508 → 81 mm, Atacama 458 →
    153 mm (the Namib coast strip falls from 890 to 14 mm; the escarpment and plateau
    keep 60–150 mm). The open sea is not capped: the trade-inversion term already covers it,
    and capping it moved rain into the tropics (P_all RMSE 468 mm in a test run).
15. **Mountain barriers to eddy mixing** (Boos & Kuang 2010). Each eddy-mixing path loses
    weight by `exp(−(Δz − 300 m)/1500 m)`, with Δz the highest terrain on the path above
    its lower end, sampled on a 96² cube map. The blocked share stays with the advected air.
    Tibet 373 → 202 mm, Siberia 592 → 513, Canada 758 → 688.
16. **Shared slantwise-ascent budget.** Fronts and warm advection describe the same
    slantwise ascent and now share one budget, saturating at 2 day⁻¹. Land 40–50°N falls
    from 1.81× to 1.49× observed; polar precipitation rises slightly, since vapour no longer
    rains out twice on the way.
17. **Budyko/Fu runoff (R15).** Annual runoff is now `P·(1 − ET/P)` from Fu's equation with
    ω = 2.6 (Fu 1981; Zhang et al. 2004) on Thornthwaite PET. The old monthly bucket kept
    Earth's global ratio near 0.36, but in cold, seasonal climates it evaporated snowmelt
    in summer and sat far above the Budyko curve (ET/P 0.91 where Fu gives 0.40–0.82 at
    φ = 0.93). The harness now runs the hydrology water balance (no erosion) and reports
    the land runoff ratio: 0.42 (296 mm/yr), against ≈ 0.35–0.40 observed (Dai & Trenberth
    2002). Since engine 0.16.24-ice1 the ice that calves into the sea is no longer runoff,
    which gives 0.39 (273 mm/yr). Thornthwaite also
    underestimates PET in hot, dry climates. A Priestley–Taylor PET from the EBM's net
    radiation is the natural next step.

Tried and rejected in this round (Earth harness, no gain or a regression):
- Sverdrup ascent on poleward flow (`β·v/f` as extra convergence): east coasts unchanged,
  India −40 mm, because the moisture rained out upstream over the sea.
- Dry-ground (Bowen) heat lows in the surface pressure: India −90 mm, monsoon lag −0.66 mo.
- A summer boost of the cold-SST pressure response (Seager et al. 2003): India +100 mm
  but SE China −110 mm, Mediterranean +120 mm.
- Storm tracks scaled by local baroclinicity (|∇T| over its zonal mean): no change.
- A Rodwell–Hoskins monsoon-descent kernel (Rossby limb west of continental heating):
  Sahara −13 mm, India −30 mm, Mediterranean unchanged at this kernel reach.

### 0.16.10 (R12b, polar climate; `docs/research/r12b-polar-climate.md`)

18. **Ice sheets must survive the interglacial optimum** (Abe-Ouchi et al. 2013; Kaufman
    et al. 2004). With ice-age cycles the glacial extent first settles at an optimum
    +1 K × (0.5 + 1.5·|sin φ|) warmer than today; today's bare-ground accumulation areas
    are then added and the extent re-settled without advancing.
19. **Sheet-size albedo share.** The ice-albedo summer cooling is scaled by
    `1 − exp(−R/400 km)`, with `R = H_max²/(2·h₀)` the sheet radius: small caps sit in air
    from the bare land upwind, large sheets make their own katabatic cold air. Together
    with item 18: Greenland 91 → 75 %, ice outside the two sheets 1.15 → 0.23 % of land
    (coastal Alaska, the Altiplano and the Hindu Kush lose their spurious caps).
20. **Clausius–Clapeyron snowfall** on raised ice (7 % K⁻¹; Frieler et al. 2015). It
    applies only to procedural worlds: the harness keeps imported ice-surface topography.
21. **Overturning into the Nordic Seas.** The overturning drift continues to 65–80° in
    subpolar seas whose high-latitude ocean connects to 75°. The halocline cap uses the
    sea temperature that the warm inflow itself sets. Norwegian Sea Jan/Jul −16.5/3.0 →
    −8.9/8.0 °C (obs 7/11).
22. **Overturning heat transport** (Trenberth & Caron 2001; Toggweiler & Bjornsson 2000).
    Hemispheres without a circumpolar channel get 15 % more extratropical EBM
    diffusivity. NH land zonal T at 50–60 / 60–70°N: −1.6/−9.4 → −0.3/−7.0 °C (obs
    0.3/−7.2). T RMSE: all 1.74 → 1.66 K, land 1.95 → 1.67 K. Köppen D 23.6 → 24.6 %.
23. **Fog-desert gate.** The subsidence part of the inversion proxy counts only over
    water colder than the zonal mean (`smoothstep(0, 2 K, ΔSST_cold)`), so marine-inversion
    deserts stay on upwelling coasts. Namib/Atacama 81/153 → 99/169 mm.

Tried and rejected in this round: a uniform midlatitude diffusivity boost (warms
Antarctica 3–6 K), a deeper constant mixed layer poleward of 40° (damps summers, ET +2–3
points), a winter-only deep mixed layer (energy rectification runaway), a lower
forest–snow threshold (no gain), a stricter fog gate (wetter Namib/Atacama, B −0.2), and an
albedo share from the local margin distance (polar sheets collapse).

### 0.16.12 (R12c, seasonal ocean mixed layer; `docs/research/r12c-seasonal-mixed-layer.md`)

24. **Seasonal mixed layer with entrainment** (Kraus & Turner 1967; de Boyer Montégut et
    al. 2004; Alexander & Deser 1995). The ocean tile's layer is 40 m in the tropics and,
    outside them, 20 m in summer (50 m poleward of 55° under circumpolar westerlies) and
    200 m in winter at 40–60°, deepened by up to 250 m where the ocean heat transport heats
    the sea. A subsurface reservoir down to the winter depth keeps the water the layer
    leaves in spring and returns it in autumn (heat conserved).
25. **Latent heat of seasonal sea ice** (1.5 m of ice spread over the −1 to −9 °C range of
    the ice cover as an apparent heat capacity).
26. **Recalibration.** The seasonal layer warms the planet by ≈ 1.5 K (less winter sea
    ice, warmer summer seas), so OLR `A` goes 225.5 → 228.5 W/m² (global mean 15.1 →
    14.2 °C, obs 14.2). The quick annual model's albedo offset goes 2 → 6.5 K so it stays
    within 1.2 K of the seasonal model (13.0 vs 14.2 °C on the test world).

Effect (0.16.10 → 0.16.12): Köppen C 8.8 → 11.8 %, E 17.0 → 15.1 % (ET 6.5 → 4.7), B 31.1 →
28.7 %, D 24.6 → 26.5 %; zonal T RMSE all 1.66 → 1.26 K but land 1.67 → 1.97 K (land is
now ≈ 0.6 K too cold, the ocean no longer too warm); Greenland 75 → 73 %; Norwegian Sea Jan
−8.9 → −10.4 °C; Namib/Atacama 99/169 → 139/259 mm (warmer summer upwelling seas, Peru Jan
24.6 °C vs 21 observed).

Tried and rejected in this round: a uniform 20 m summer layer in both hemispheres (warms
the Southern Ocean summer: Antarctica 100 → 84 % iced, Greenland 53 %); a 40–50 m summer
layer poleward of 40° in both hemispheres (ET back to 7 %, E 17.5 %); OLR `A` +2 instead of
+3 W/m² (Greenland 62 %); 3 m of sea-ice latent heat (E 17.8 %); putting the ocean
heat-transport heating into the subsurface reservoir in proportion to its thickness, so
it surfaces by winter entrainment (no measurable change: the Nordic Seas lack annual heat,
not winter storage).

## Known remaining biases

- India (≈ 615 vs 1124 mm) and the Amazon (≈ 1390 vs 2300 mm) are still too dry. The
  mountain barrier dries Tibet and the continental interiors, but not India's monsoon
  deficit: that comes from the monsoon trough itself. The coarse grid (≈ 220 km) and the
  monthly wind cannot hold its moisture convergence, the monsoon retreats too early (Sep),
  and the model has no organised convective systems.
- Subtropical east coasts (SE China, SE USA, E Australia; 656 / 667 / 823 mm since 0.16.28-biome2)
  got ≈ 350–400 mm before that, against
  1000–1500 mm. The harness now prints their monthly rain and wind, which show two causes:
  - **Summer:** over SE China the July surface wind is easterly. The model's Asian low sits
    at 20–25°N over Indochina, and the meridional gradient from the ITCZ trough to the
    zonal subtropical-high belt dominates the zonal gradient towards the Pacific high, so
    there is no south-westerly monsoon flow along the coast.
  - **Winter:** the monthly-mean flow is offshore, so the frontal cyclones that bring Gulf
    and Kuroshio moisture (≈ 100 mm/month on the Gulf coast) are missing (model 10–15).
  Fixing this needs a zonally asymmetric subtropical-high belt (weaker over the continents
  and the western oceans in summer) rather than more lift terms; see the rejected trials
  above.
- The Atacama box (153 mm) includes the Andean west slope and the Altiplano edge, which
  still get 90–250 mm (observed ≈ 10–50 on the slope). The Namib plateau east of 15°E is now
  somewhat too dry (60–150 vs ≈ 150–350 mm).
- Köppen C is 11.8 % (observed 13.4 %) and B 28.7 % (30.2 %). The humid east coasts that
  should carry most of C are still too dry, and W European and Mediterranean winters are
  too cold (Df instead of Cf).
- Köppen E is 15.1 % (observed 12.8 %, with Antarctica's place in Peel's denominator
  unclear; excluding Antarctica the model has 6.3 %). ET is 4.7 % of all land. The
  seasonal mixed layer warmed the 60–70°N summers; the marginal seas still freeze in
  winter (Baltic −15 °C in February in the ocean tile).
- Midlatitude land (40–50°N) is still ≈ 1.5× too wet; the Mediterranean (≈ 1000 vs
  680 mm) keeps too much summer rain (no Rossby-wave descent west of the Asian monsoon).
- W Europe winters are still ≈ 6 K too cold (lowland Jan −5 °C). The Norwegian Sea is
  −10 °C in Jan (7 °C observed). With the seasonal mixed layer this is clearly an
  annual-mean heat deficit of the Nordic Seas, not missing winter storage: their ocean
  heat-transport heating is ≈ 25–30 W/m², against ≈ 70–100 W/m² observed, and cold-air
  outbreaks from Greenland and Scandinavia freeze the 200 m winter layer. The Eurasian
  thermal high also reaches too far west.
- Greenland is 73 % iced (≈ 80 % observed), and very sensitive to the summer seas
  around it (62 % with OLR `A` 0.5 W/m² lower); ice outside the two big sheets covers
  0.19 % of land (≈ 0.3 %).
- The global mean T is 14.2 °C (14.2 observed) after the OLR recalibration, but land
  is ≈ 1.2 K too cold (8.2 vs 9.4 °C) and the ocean slightly warm.
- E Antarctica lacks a "coreless" winter: autumn cools too slowly. Its precipitation is now
  125 mm (obs 168): the barrier keeps eddy-mixed vapour off the high plateau.
- Procedural worlds (engine 0.16.9 → 0.16.10, Standard, polar land ice > 60° N / S):
  terraforge 100 / 100 → 47 / 37 %, alpha 74 / 98 → 0 / 17 %, kepler 100 / 100 → 39 / 1 %,
  beta 100 / 100 → 94 / 50 %. Sheets that lived only by glacial hysteresis now melt back,
  and Köppen E falls from 35.6 / 17.4 / 35.4 / 38.5 % to 22.6 / 8.3 / 20.0 / 34.4 % of
  land. Ice sheets are bistable, so a few tenths of a kelvin still decide whether a sheet
  survives. alpha keeps almost no polar land (1 % of its land lies poleward of 65°).

See also `docs/scorecard.md`: the Earth-likeness scorecard scores *generated* worlds (shape,
rivers, climate shares, continent health) against Earth, with shape references computed from
the same ETOPO1 fixture sampled to the world's mesh.
