# R12c: seasonal ocean mixed layer with winter entrainment

Follow-up to R12b (`r12b-polar-climate.md`, PR #5). R12b left two Köppen targets unmet on the
Earth harness: E 17.0 % (target ≤ 15 %, Peel et al. 2007: 12.8 %) and C 8.8 % (target
≥ 11 %, Peel 13.4 %). The R12b diagnosis named the fixed 40 m ocean mixed layer as the
largest remaining lever:
- marginal seas (North Sea, Baltic, Bering, Okhotsk) freeze in winter;
- the summers next to them at 60–70°N are 5–9 °C too cold (excess ET tundra);
- W European and Mediterranean winters are too cold, so Cf becomes Df.

This note covers the physics, what was implemented on `feature/r12c-seasonal-mixed-layer`
(engine 0.16.12), the results, what was tried and rejected, and what is still open.

## 1. Physics

### 1.1 The observed mixed layer

The ocean mixed layer is the near-surface layer that turbulence keeps at one temperature.
Its depth sets how much of the ocean exchanges heat with the air on seasonal time scales.
Climatologies from profiles (de Boyer Montégut et al. 2004, 0.2 K criterion; Argo-based
updates: Holte et al. 2017) show:

| Region | Summer MLD | Winter MLD |
|---|---|---|
| Tropics (< 15°) | 20–50 m | 30–60 m (little seasonality) |
| Subtropical gyres (20–35°) | 15–25 m | 60–150 m |
| Midlatitudes (35–60°), N Pacific | 15–25 m | 100–200 m |
| Subpolar N Atlantic, Nordic Seas | 20–40 m | 300–800 m, > 1000 m in convection sites |
| Southern Ocean (45–60°S) | 40–80 m | 200–500 m (Subantarctic Mode Water) |
| Arctic under ice | 10–20 m | 30–50 m (halocline-capped) |

Two physical regimes set this cycle (Kraus & Turner 1967; Niiler & Kraus 1977):
- **Heating season.** Solar heating stabilises the surface. The wind can stir only down
  to about the Monin–Obukhov depth, `L ≈ 2m·u*³/B₀` (u* the friction velocity, B₀ the
  surface buoyancy flux). A shallow, warm layer of 15–30 m forms. It is deeper (50–80 m)
  under the Southern Ocean westerlies, the strongest surface winds on Earth (Dong et al.
  2008).
- **Cooling season.** Surface heat loss drives convection, and the layer deepens through
  the stratification left behind in summer. It entrains water from below at the
  subsurface temperature. Winter depth grows with the cumulative buoyancy loss, so it is
  largest where warm currents release their heat (Gulf Stream and North Atlantic Drift,
  Kuroshio extension, the Nordic Seas, Subantarctic Mode Water formation).

### 1.2 Reemergence

When the layer shoals in spring, it leaves the late-winter water behind below the
seasonal thermocline. That water keeps its temperature through summer and is re-entrained
in autumn. Alexander & Deser (1995) and Alexander, Deser & Timlin (1999) showed this
"reemergence" in the North Pacific and North Atlantic: winter anomalies come back the
following winter. Deser, Alexander & Timlin (2003) explained midlatitude SST persistence
with the large effective heat capacity of the winter layer. For a climate model the key
points are:
1. The heat capacity the air sees changes through the year: small in summer (strong
   warming), large in winter (slow cooling).
2. Heat is conserved in the column: switching the capacity without moving the
   corresponding heat creates energy. R12b tried exactly that (a winter-only deep layer)
   and it ran away by +17 K.

### 1.3 Slab-ocean practice

Climate models with a slab ocean (Hansen et al. 1984; the CCSM4 slab ocean: Bitz et al.
2012) prescribe the mixed-layer depth from climatology and add the ocean heat transport as
a q-flux. Many keep the depth fixed in time. Seasonally varying depths need a
heat-conserving treatment of the layer changes. The simplest one is a two-layer column of
fixed total depth: a mixed layer of depth `h(t)` over a reservoir down to the winter
maximum `H`. Deepening mixes reservoir water into the layer; shoaling detrains layer water
into the reservoir.

### 1.4 Sea ice latent heat

Freezing 1–2 m of seasonal sea ice releases `ρᵢ·L·h ≈ 3·10⁸ J m⁻³ × 1.5 m ≈ 4.6·10⁸ J m⁻²`
(Maykut & Untersteiner 1971). That is the heat of about 110 m of water cooled by 1 K. It
delays freeze-up in autumn and melt in spring, which keeps marginal-ice-zone summers near
0 °C. The EBM's sea-ice cover was a function of temperature (−1 to −9 °C) and carried no
latent heat, so ice formed and vanished at no energy cost.

## 2. What was implemented (engine 0.16.12)

All terms are computed from the simulated fields, so procedural worlds and the Earth harness
run the same code with no Earth-specific settings. The code is in `climate/ebm.rs`.

1. **Monthly mixed-layer depth** (`mld_months`):
   - 40 m in the tropics. Outside them the summer depth is 20 m (from 10° to 30°).
   - In a hemisphere with a circumpolar channel (the Southern Ocean on Earth), the summer
     depth rises to 50 m poleward of 40–55° (`MLD_SUMMER_CHANNEL`): unbounded westerlies
     over open ocean. The channel test is the R12b helper `ocean::overturning`, now stored
     in `Surface::channel`.
   - Winter depth: 200 m at 40–60° (from 20–40°, back to 40 m at 60–72°, halocline-capped
     polar seas).
   - Convection adds up to 250 m where the ocean heat-transport heating reaches 60 W/m²
     (`smoothstep(0, 60, ocean_flux)`), poleward of 35–50° and equatorward of 75–82°.
   - Seasonal shape `MLD_SEASON`: deepest in February–March, rapid restratification in
     April–May, shallowest in June–August, slow deepening through autumn. Shifted by six
     months in the south.
2. **Two-layer column with entrainment** (`mix_layers`). Each ocean tile carries a
   subsurface temperature `deep`, down to the winter depth `H`, in the restart state
   (`Tiles::deep`). Before each monthly step the layer moves from last month's depth to
   this month's:
   - deepening: `T ← T + (h₁ − h₀)/h₁ · (T_deep − T_water)`;
   - shoaling: `T_deep ← ((H − h₀)·T_deep + (h₀ − h₁)·T_water)/(H − h₁)`.

   `T_water = max(T, −1.8 °C)`: under sea ice the water is at the freezing point, and
   entrained heat warms the ice-covered tile (melts ice). Heat in the water column is
   conserved. The month's step then uses the heat capacity of `h₁` m of water.
3. **Sea-ice latent heat** (`sea_ice_latent`). The latent heat of 1.5 m of seasonal ice is
   spread over the ice cover's −1 to −9 °C range as an apparent heat capacity
   (`ρᵢL·h·dI/dT`, peak 8.6·10⁷ J m⁻² K⁻¹ at −5 °C, ≈ 20 m of water). It is symmetric:
   heat released while freezing is taken back while melting.
4. **Recalibration.**
   - The seasonal layer warms the whole planet by ≈ 1.5 K: with less winter sea ice,
     ice-free summers and warmer summer seas, the ice–albedo feedback carries the warming
     to the tropics through the diffusion. `OLR_A` is documented as calibrated to the
     Earth harness, so it goes 225.5 → 228.5 W/m² (global mean 14.23 °C, obs 14.2).
   - The quick annual 1D model sees no seasons. Its `ANNUAL_ALBEDO_OFFSET` (albedo judged
     warmer than the annual mean) goes 2 → 6.5 K, so it stays close to the seasonal model:
     13.03 vs 14.24 °C on the test world (R12b: 12.13 vs 14.83). 4×CO₂ warms quick
     5.4 K and full 4.4 K (R12b quick 7.4 K).

Cost: one mixing pass per cell per month, and twelve depths per cell computed once per
run. Negligible next to the CG solves (see the PR for `stage_bench`).

## 3. Results

### Earth harness (Standard, `earth_climate --ignored`)

| Metric | R12b (0.16.10) | R12c (0.16.12) | Observed |
|---|---|---|---|
| Global mean T / land T | 15.05 / 9.18 °C | **14.23** / 8.21 °C | 14.2 / 9.4 |
| Zonal RMSE T all / land | 1.66 / 1.67 K | **1.26** / 1.97 K | – |
| Zonal RMSE P all / land | 334 / 178 mm | **291 / 162 mm** | – |
| Köppen A/B/C/D/E | 18.4/31.1/8.8/24.6/17.0 | 18.0/28.7/**11.8**/26.5/15.1 | 19.0/30.2/13.4/24.6/12.8 |
| ET / EF | 6.5 / 10.5 | 4.7 / 10.4 | – |
| E excluding Antarctica | 8.5 | 6.3 | – |
| Greenland / Antarctica ice | 75 / 100 % | 73 / 100 % | ≈ 80 / 99.7 % |
| Ice elsewhere | 0.23 % | 0.19 % | ≈ 0.3 % |
| Norwegian Sea Jan / Jul T | −8.9 / 8.0 °C | −10.4 / 8.3 °C | 7 / 11 |
| NE Atlantic Jan / Jul T | 8.2 / 12.3 °C | 6.3 / 14.7 °C | 12 / 16 |
| W Europe Jan T | −5 °C | −5 °C | 1 |
| Canada / Siberia Jul T | 14 / 20 °C | 14 / 21 °C | 15 / 16 |
| Namib / Atacama coast P | 99 / 169 mm | 139 / 259 mm | ≈ 100 / 30 |
| SE China / SE USA coast P | 398 / 447 mm | 449 / 427 mm | ≈ 1500 / 1300 |
| Monsoon rain-peak lag (mean) | −0.15 mo | −0.33 mo | 0 |

Outcomes:
- **C ≥ 11 % is met** (11.8 %). The shallow summer layer makes subtropical and
  midlatitude seas warmer in summer, and the deep winter layer keeps them milder in
  winter. Cs (2.1 → 2.9 %) and the C share of the subtropical margins rise; B falls
  2.4 points toward Peel.
- **E is 15.1 %, at the target** (≤ 15 % to one decimal: just above). ET drops 6.5 →
  4.7 %. Excluding Antarctica, E is now below Peel's share (6.3 % vs 12.8 %), so the
  remaining "excess" is a denominator question.
- **Zonal T RMSE improves 1.66 → 1.26 K**, but land RMSE worsens 1.67 → 1.97 K. After the
  global recalibration, land is ≈ 1 K too cold at all latitudes and the ocean no longer
  too warm. The land–sea split of the recalibration is the trade-off.
- **The Norwegian Sea is not fixed** (Jan −10.4 °C). Its ocean tile still freezes:
  - Its ocean heat-transport heating is only 24–31 W/m², against ≈ 70–100 W/m² observed.
  - Cold-air outbreaks from Greenland and Scandinavia (−20 to −40 °C upwind air) cool even
    a 200 m winter layer to freezing.
  - Once frozen, the reservoir stores −1.8 °C water each spring, so the autumn
    entrainment brings cold water back.

  This is an annual-mean heat deficit (R12b items 4–5), not missing storage.
- **The fog deserts got wetter** (Atacama 169 → 259 mm). The shallow summer layer warms
  the upwelling coasts in summer (Peru Jan 24.6 °C vs 21 observed), which weakens the
  inversion gate. In reality, upwelling keeps the summer layer cold. The model applies the
  upwelling only as a constant annual q-flux.

### Procedural seeds (Standard, `climate_preview` [qa], land %)

| Seed | A | B | C | D | E (EF) | polar land ice N/S |
|---|---|---|---|---|---|---|
| terraforge | 21.7 → 20.4 | 21.0 → 18.9 | 12.2 → **15.6** | 30.1 → 29.3 | 15.1 → 15.8 (7.4 → 9.7) | 56/21 → 89/17 |
| alpha | 20.0 → 18.3 | 17.9 → 16.9 | 16.8 → **19.8** | 41.3 → 41.9 | 4.0 → 3.2 (1.2 → 1.1) | 1/48 → 1/48 |
| kepler | 23.4 → 24.3 | 26.1 → 23.5 | 7.6 → **9.6** | 2.9 → 4.1 | 40.0 → 38.5 (35.0 → 33.3) | 94/98 → 90/98 |
| beta | 21.6 → 20.9 | 28.6 → 26.1 | 10.2 → **13.0** | 30.0 → 30.9 | 9.6 → 9.1 (5.1 → 5.1) | 7/68 → 9/67 |

"R12b → R12c". C rises by 2–3 points on every seed, and B falls back to about the R12
base (master 0.13.1: 19.0 / 18.6 / 24.2 / 27.9). E falls except on terraforge. There the
cooler land (recalibrated OLR) lets the northern ice sheet survive the interglacial test
over more of its land poleward of 60° (55–65° band E 34 → 41 %, polar ice N 56 → 89 %).
kepler stays the special case (high polar plateau).

## 4. Tried and rejected

- **A 20 m summer layer everywhere** (no channel term). It warms the Southern Ocean
  summer: Antarctica 100 → 84 % iced, Greenland 53 %. E falls to 12.5 %, but partly by
  melting ice that should exist.
- **A 40–50 m summer layer poleward of 40° in both hemispheres.** Greenland recovers
  (77–80 %), but the NH summers cool back: ET 7.0–7.3 %, E 17.5–18.0 %.
- **No recalibration.** Global mean 16.6 °C, T RMSE 3.0 K, Antarctica 76 %, Greenland
  40 %.
- **OLR `A` +2 or +2.5 W/m² instead of +3.** E 13.8 / 14.3 %, but Greenland 62 / 63 %. It
  sits on a cliff between +2.5 and +3.
- **3 m of sea-ice latent heat** instead of 1.5 m. Greenland 79 %, but E 17.8 %.
- **Ocean heat-transport heating split between layer and reservoir** in proportion to
  their thickness, so that the transported heat reaches the surface by winter
  entrainment (as in the Nordic Seas, where Atlantic water lies below the surface).
  There was no measurable change: the Norwegian Sea lacks heat, not storage.
- **Entrainment only through the open-water share** of the surface. Identical results;
  dropped for simplicity (heat entrained under ice now goes into the ice-covered tile).

## 5. Open items

1. **Nordic Seas heat supply.** The energy-neutral per-band SST anomalies give the Nordic
   Seas ≈ 25–30 W/m². A net overturning heat convergence in polar-connected seas,
   ≈ 70–100 W/m² (Hansen & Østerhus 2000), is needed for the Norwegian Sea and the W
   European winter.
2. **Upwelling in the summer layer.** Apply the upwelling cooling to the layer depth that
   upwells (the q-flux per unit layer heat capacity would then be seasonal), to keep the
   fog deserts dry.
3. **Land–sea split of the calibration.** With the ocean right, land is ≈ 1 K cold. A
   land-only term (e.g. the boundary-layer exchange or the land heat capacity) could take
   part of the OLR recalibration.
4. **Greenland sensitivity.** The sheet sits on a cliff of ±10 points per 0.5 W/m². A
   prognostic sea-ice thickness (freezing-degree days, Lebedev's law) would give
   multi-year ice around Greenland and seasonal ice in the marginal seas.
5. **Zonally asymmetric subtropical highs** (from R12): still needed for the east-coast
   C and the SE China / SE USA rain.

## References

- Alexander, M. A. & Deser, C. (1995). A mechanism for the recurrence of wintertime
  midlatitude SST anomalies. *J. Phys. Oceanogr.* 25, 122–137.
- Alexander, M. A., Deser, C. & Timlin, M. S. (1999). The reemergence of SST anomalies in
  the North Pacific Ocean. *J. Climate* 12, 2419–2433.
- Bitz, C. M. et al. (2012). Climate sensitivity of the Community Climate System Model,
  version 4. *J. Climate* 25, 3053–3070.
- de Boyer Montégut, C., Madec, G., Fischer, A. S., Lazar, A. & Iudicone, D. (2004).
  Mixed layer depth over the global ocean: an examination of profile data and a
  profile-based climatology. *J. Geophys. Res.* 109, C12003.
- Deser, C., Alexander, M. A. & Timlin, M. S. (2003). Understanding the persistence of sea
  surface temperature anomalies in midlatitudes. *J. Climate* 16, 57–72.
- Dong, S., Sprintall, J., Gille, S. T. & Talley, L. (2008). Southern Ocean mixed-layer
  depth from Argo float profiles. *J. Geophys. Res.* 113, C06013.
- Hansen, B. & Østerhus, S. (2000). North Atlantic–Nordic Seas exchanges. *Prog.
  Oceanogr.* 45, 109–208.
- Hansen, J. et al. (1984). Climate sensitivity: analysis of feedback mechanisms. In
  *Climate Processes and Climate Sensitivity*, AGU Geophys. Monogr. 29, 130–163.
- Holte, J., Talley, L. D., Gilson, J. & Roemmich, D. (2017). An Argo mixed layer
  climatology and database. *Geophys. Res. Lett.* 44, 5618–5626.
- Kraus, E. B. & Turner, J. S. (1967). A one-dimensional model of the seasonal
  thermocline II. *Tellus* 19, 98–106.
- Maykut, G. A. & Untersteiner, N. (1971). Some results from a time-dependent
  thermodynamic model of sea ice. *J. Geophys. Res.* 76, 1550–1575.
- Niiler, P. P. & Kraus, E. B. (1977). One-dimensional models of the upper ocean. In
  *Modelling and Prediction of the Upper Layers of the Ocean*, Pergamon, 143–172.
- Peel, M. C., Finlayson, B. L. & McMahon, T. A. (2007). Updated world map of the
  Köppen–Geiger climate classification. *Hydrol. Earth Syst. Sci.* 11, 1633–1644.
