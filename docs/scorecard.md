# Earth-likeness scorecard

Research item **R7** (with the **R1** continent-health metrics) from
`docs/research/README.md`; metric definitions follow `docs/research/validation-stats.md`.

The scorecard measures how Earth-like a *finished, generated* world is. It complements
`docs/earth-validation.md`, which runs the climate on real Earth topography. Here the
world's own shape, rivers, climate and history are scored against Earth.

- Code: `crates/worldcore/src/scorecard.rs` (pure diagnostics, no effect on world output;
  goldens unchanged).
- Example: `crates/worldcore/examples/scorecard.rs`.
- Test: `crates/worldcore/tests/earth_scorecard.rs` (ignored by default).

## Running it

```sh
# report for one or more seeds (default: terraforge,alpha,kepler,beta at Standard, 400 Myr)
cargo run -p terraforge-worldcore --release --example scorecard -- terraforge,alpha standard
# args: [seeds] [draft|standard|high] [duration_myr] [out.md]
cargo run -p terraforge-worldcore --release --example scorecard -- terraforge standard 2000 report.md

# ignored tests: Earth self-check (≈ 1 s) and the four-seed gate (≈ 1–2 min per seed)
cargo test -p terraforge-worldcore --release --test earth_scorecard -- --ignored --nocapture
# overrides: SCORECARD_SEEDS, SCORECARD_QUALITY, SCORECARD_MYR, SCORECARD_OUT=<file.md>
```

## How it scores

Each metric has a **good band** (score 1) and a **fail edge** (score 0), with a linear ramp
between. The status is **pass** (score 1), **warn** (0 < score < 1) or **fail** (score 0),
and **n/a** when the stage is missing. The report also gives a weighted geometric mean
of the scores, with each score floored at 0.05 so a single catastrophic metric pulls the
aggregate down.

Metrics marked **hard** are gates for catastrophic breakage only, such as continents
turning to spaghetti, collapsed hypsometry or lost continental crust. The four-seed test
fails only on a hard metric scoring 0. Warnings and soft failures are printed so they can
guide tuning; they do not fail the test.

### Earth reference on the same mesh

For hypsometry, landmasses, distance to coast, coastline and relief, the reference is
**computed in-process**: the ETOPO1 fixture (`tests/fixtures/earth_etopo1_0p5deg.i16`) is
sampled onto the world's own mesh (`scorecard::earth_on_mesh`), and the same code
(`scorecard::Shape::of`) runs on both. Stencil and resolution biases therefore cancel. This
matters most for perimeter-type metrics (coastline dimension, shoreline development, shelf
width). The `earth_scores_itself` test checks that ETOPO on the Standard mesh passes every
metric it can be scored on, with aggregate ≥ 0.95. It also checks the mesh values against
the literature: land 29.1 %, mean ocean depth 3689 m, median distance to the coast
463 km (445 km on the 0.5° grid), and a largest-landmass share of 0.54.

Rivers, lakes, climate, people and crust have no ETOPO-derived value, so they use cited
literature values (below).

## Metrics

| Group | Metric (`id`) | Earth reference | Good band | Fail edge | Hard |
|---|---|---|---|---|---|
| Hypsometry | Land fraction (`land_pct`) | 29.1 % (ETOPO1 on mesh; 29.0 % on grid) | ±4 pts | ±12 pts | ✓ |
| | Mean land elevation (`mean_land_m`) | 790 m | ×/÷ 1.5 | ×/÷ 3.5 | |
| | Mean ocean depth (`mean_ocean_depth_m`) | 3689 m (3682 m, Charette & Smith 2010) | ×/÷ 1.12 | ×/÷ 1.6 | ✓ |
| | Land ≥ 1 / 2 / 3 km (`land_above_*km_pct`) | 25.5 / 10.4 / 4.85 % | ×/÷ 1.6 | ×/÷ 4 | |
| | W₁ distance, land hypsometric CDF (`w1_land_m`) | 0 | ≤ 150 m | ≥ 600 m | |
| | W₁ distance, ocean depth CDF (`w1_ocean_m`) | 0 | ≤ 250 m | ≥ 1000 m | |
| | Shelf share of surface, 0 to −200 m (`shelf_pct`) | 4.31 % | ×/÷ 1.6 | ×/÷ 4 | |
| | Mean shelf width = shelf area / coastline (`shelf_width_km`) | 58 km (on mesh) | ×/÷ 1.6 | ×/÷ 4 | |
| Ocean (R8, R16) | Ocean on continental crust, share of ocean (`ocean_on_cont_pct`, weight ½) | 17 % (Cogley 1984: 41 % crust − 29 % land) | 12–22 % | 4 / 35 % | |
| | Mean shelf width, passive margins (`shelf_width_passive_km`, weight ½) | 88 km (Harris et al. 2014) | ×/÷ 1.8 | ×/÷ 4 | |
| | Mean shelf width, active margins: coastline ≤ 300 km × r/R⊕ from a convergent or subduction boundary (`shelf_width_active_km`, weight ½) | 31 km (Harris et al. 2014) | ×/÷ 2.5 | ×/÷ 6 | |
| | Diagnostics, weight 0: mean ocean depth over oceanic / continental crust (`ocean_depth_oceanic_m`, `ocean_depth_cont_m`), seafloor age mean / median / 99th pct (`seafloor_age_*_myr`), mean sediment on oceanic crust (`ocean_sed_mean_m`) | – | any | – | |
| Continents | Largest landmass share (`largest_share`) | 0.54 | 0.30–0.80 | 0.12 / 1.01 | ✓ |
| | Top-3 share (`top3_share`) | 0.90 | ≥ 0.70 | ≤ 0.45 | |
| | Landmasses ≥ 10⁴ km² (`n_landmasses`) | 43 on mesh (43 on grid) | ÷3 … ×2 | ÷9 … ×5 | |
| | Korčák slope 10⁴–10⁶ km² (`korcak`) | −0.45 on mesh (−0.49 grid) | −0.75 … −0.30 | −1.1 / −0.12 | |
| | Median distance to coast (`coast_median_km`) | 463 km on mesh (445 km grid) | ≥ 0.74 × ref | ≤ 0.4 × ref | ✓ |
| | 90th pct distance to coast (`coast_p90_km`) | 1338 km on mesh (1218 km grid) | ≥ 0.74 × ref | ≤ 0.37 × ref | ✓ |
| | Land > 500 km from coast (`interior_pct`) | 47.3 % | ×/÷ 1.5 | ×/÷ 3 | |
| | Coastline box-counting dimension (`coast_dim`) | 1.30 on mesh | ±0.08 | ±0.25 | |
| | Shoreline development (`shore_dev`) | 8.75 on mesh | ×/÷ 1.5 | ×/÷ 3 | |
| Relief | Mean land elevation 0–150 / 150–500 / > 500 km from coast (`elev_coast_*`) | 333 / 735 / 1018 m | ×/÷ 1.6 | ×/÷ 4 | |
| | Land with neighbour relief > 1 km (`relief_1km_pct`) | 5.36 % | ×/÷ 1.8 | ×/÷ 5 | |
| Rivers & lakes | Hack exponent h, L ∝ Aʰ (`hack`) | 0.57 | 0.50–0.65 | 0.4 / 0.8 | |
| | Horton bifurcation ratio (`horton_rb`) | 3–5 | 3–5 | 2 / 7 | |
| | Main-stem sinuosity, basins ≥ 10⁵ km² (`sinuosity`) | coarse-mesh target | 1.15–2.2 | 1.0 / 3.5 | |
| | Lake share of land (`lake_pct`) | 1.8 % | 0.5–3 % | 0.1 / 8 % | |
| | Endorheic share of land (`endorheic_pct`) | ≈ 20 % | 10–30 % | 2 / 50 % | |
| | Largest basin share of land (`largest_basin_pct`) | ≈ 4.5 % (Amazon) | 2–10 % | 0.5 / 25 % | |
| Climate | Köppen A–E shares, L1 distance (`koppen_l1`) | 0 | ≤ 20 pts | ≥ 55 pts | |
| | Köppen A / B / C / D / E (`koppen_*_pct`, weight ¼) | 17.2 / 27.4 / 12.1 / 22.3 / 21.0 % (Peel 2007 renormalised with Antarctica as E) | ±8 pts | ±20 pts | |
| | Desert BWh + BWk (`desert_bw_pct`) | ≈ 17 % | 12–22 % | 4 / 35 % | |
| | Hyper-arid + arid, P/PET < 0.2 (`arid_pct`) | 17.2 % | 10–25 % | 3 / 40 % | |
| | Drylands, P/PET < 0.65 (`dryland_pct`) | 41.3 % | 30–52 % | 15 / 70 % | |
| | Ice-covered land (`ice_pct`) | ≈ 10 % | 3–20 % | – / 35 % | |
| People & landforms | People on the densest 10 % of land (`pop_top10_pct`) | clumping target | 60–97 % | 30 % | |
| | People within 100 km of the coast (`pop_coastal_pct`) | ≈ 40 % | 25–60 % | 10 / 85 % | |
| | Labelled landforms (`landforms_labelled`) | project target 20–32 | 15–40 | 3 / 80 | |
| Continent health (history mesh) | Continental crust share of surface at the end (`crust_pct`) | 41 % | 33–48 % | 20 / 62 % | ✓ |
| | Continental-area trend, \|OLS slope\| / mean (`crust_drift`) | ≈ 0 | ≤ 5 %/Gyr | ≥ 25 %/Gyr | ✓ |
| | Continental fragments ≥ 10⁵ km² (`crust_fragments`) | 14 blocks | 4–25 | 1 / 60 | |
| | Largest continental block share (`crust_largest_share`) | – (a supercontinent is allowed) | 0.30–0.95 | 0.12 | |
| | Crust median distance to oceanic crust, end (`crust_median_km`) | R1 gate | ≥ 300 km | ≤ 180 km | ✓ |
| | Crust 90th pct distance, end (`crust_p90_km`) | R1 gate | ≥ 800 km | ≤ 450 km | |
| | Crust median distance, minimum over frames ≥ 100 Myr (`crust_min_median_km`) | R1 gate | ≥ 300 km | ≤ 150 km | |
| | Diagnostics, weight 0: history sea level minus the configured-fraction level over checkpoints ≥ 100 Myr, range and largest magnitude (`sea_level_range_m`, `sea_level_max_abs_m`; since R24 (released in 0.16.2) sea level follows the conserved water volume, so these are the free eustatic swings) | – | any | – | |
| Plumes & LIPs (schedule, R11) | Large igneous provinces per 100 Myr (`lip_per_100myr`) | 5 (1 per 13–20 Myr; Bryan & Ernst 2008) | 3.5–7.5 × mantle heat | 1 / 12 × mantle heat | |
| | Active deep plumes, median over 10 Myr samples ≥ 100 Myr (`active_plumes_median`) | 7 primary of 49 hotspots (Courtillot et al. 2003) | 7–15 × mantle heat | 3 / 30 × mantle heat | |
| | LIP volume span, log₁₀(max / min) (`lip_volume_span_decades`) | 2 (10⁵–10⁷ km³; Coffin & Eldholm 1994) | ≥ 1.5 | ≤ 0.7 | |
| | Plume heads over generation zones (`pgz_head_share`) | ≈ 0.8 (Torsvik et al. 2010) | ≥ 0.6 | ≤ 0.3 | |

### Method notes

- **Masks.** Land means elevation ≥ 0 **or a lake cell** (`scorecard::land_mask`). A lake
  whose bed lies below sea level is inland water, not ocean, so it does not create a fake
  coast or count toward ocean depth. Ocean is everything else. All shares are weighted by
  Voronoi cell area.
- **Earth on the mesh.** The 0.5° ETOPO1 fixture is **bilinearly interpolated** at each
  cell centre (longitude wraps, polar rows clamp). Nearest-cell sampling left 0.5° staircase
  coasts on High/Ultra meshes, which are finer than the grid.
- **Planet radius.** Distance thresholds are Earth values × r / R⊕ and area thresholds
  × (r / R⊕)². This covers the 500 km interior and 0/150/500 km relief bands, the 100 km
  coastal-population band, the 10⁴ km² landmass and 10⁵ km² fragment minimums, the Korčák
  and Hack area bins, the 10⁵ km² sinuosity basin minimum, the R1 distance gates and the
  literature distance fallbacks. The ETOPO reference is built at the world's radius, so
  Earth's shape scaled to 2 R⊕ scores exactly like Earth (checked in `earth_scores_itself`).
- **Without the DEM fixture.** Shape metrics fall back to cited values: the 0.5° grid
  numbers from validation-stats.md, or the Standard-mesh value where connectivity matters
  (largest / top-3 share, landmass count). Metrics whose only reference is ETOPO on the
  mesh are reported **n/a** and drop out of the aggregate: W₁ land/ocean, shelf width,
  coastline dimension, shoreline development, the relief profile and relief > 1 km. Before
  this fix they scored NaN and were reported as FAIL, roughly halving the aggregate. The
  source column then names the literature source instead of "ETOPO1 on mesh".
- **Largest landmass.** This is a hard gate only against fragmentation (≤ 0.12). The upper
  side ramps to 1.01, so a supercontinent holding almost all land warns but never fails
  hard.
- **Köppen reference.** Peel et al. (2007) give shares of land *excluding Antarctica*.
  Generated worlds include all their polar land, so the reference is renormalised to all
  land with Antarctica (≈ 14.0 × 10⁶ km², ice shelves included as in the ETOPO1 ice surface)
  counted as 100 % E. A–D are scaled by 134.9 / 148.9 ≈ 0.906, and
  E = (12.8 % · 134.9 + 14.0) / 148.9 ≈ 21.0 %. The resulting reference is
  A 17.2 / B 27.4 / C 12.1 / D 22.3 / E 21.0 %. The MEA dryland shares and the NSIDC ice
  share are used as published.
- **Distance to coast.** A multi-source Dijkstra from every ocean cell over the Delaunay
  adjacency, with great-circle edge lengths and ties broken by cell id.
- **Landmasses.** Connected components of land cells over the Delaunay adjacency. The
  Korčák slope is an OLS fit of log N(≥A) against log A at nine log-spaced areas between 10⁴
  and 10⁶ km².
- **Coastline.** Length is the sum of Voronoi edges (circumcentre arcs) between land and
  ocean cells. The dimension is a box count of coastline-edge midpoints on an equal-angle
  cube map with 4, 8, 16, 32 and 64 boxes per face edge (≈ 2500–156 km). Shoreline
  development is coastline length divided by the circumference of a circle with the land
  area (Hutchinson 1957).
- **Rivers.** Drainage area and longest upstream flow path are accumulated along
  `hydro.flow_to` in Kahn topological order.
  - **Hack:** OLS of mean log L against mean log A in 0.25-decade bins over 10⁴–10⁷ km²,
    using bins with at least 5 cells.
  - **Horton:** stream segments per Strahler order (`hydro.order`), with
    R_B = exp(−slope of ln N_k against k).
  - **Mesh path inflation.** Flow paths step between neighbouring cells, so a perfectly
    straight river on the mesh is still longer than its chord.
    `scorecard::mesh_path_inflation` measures this factor as the median ratio of shortest
    mesh path to great-circle distance, over node pairs 8–40 spacings apart from four
    fixed sources. It is ≈ 1.05–1.1 on our meshes.
    - Hack's exponent is a log–log slope, so a constant factor does not change it.
    - Absolute path lengths (Hack's prefactor) are inflated by this factor.
  - **Sinuosity:** true median (even counts average the two middle values), over mouths
    with A ≥ 10⁵ km², of the longest-path length divided by the great-circle distance from
    its source, then **divided by the mesh path inflation**. Only meandering beyond the cell
    stencil counts. `RiverStats` also exposes the raw value and the factor.
  - **Lake share:** lake cells, each counted by the water share of its lake
    (`area_km2` over the area of the lake's cells); a closed lake may cover less than a cell.
  - **Endorheic share:** land and lake area whose `hydro.basin` terminal cell (on land or
    in a lake, including lake sinks below sea level) has no receiver.
- **Continent health.** Up to 80 evenly spaced history frames on the Draft history mesh.
  Continental crust is every crust type except oceanic, plus volcanic arcs at least 25 km
  thick. Fragments are connected components. Distances run from oceanic crust, so they do
  not depend on sea level. Drift is the OLS slope of crust area against time, relative to
  its mean. Drift and the history minimum both skip the first 100 Myr
  (`scorecard::SETTLE_MYR`), while the initial continents are still assembling.
- **Plate kinematics** (`scorecard::kinematics`). The same history frames. Seafloor is
  oceanic crust; ages are the frame's whole-Myr ages, binned in 10 Myr bins (area-weighted).
  The triangle fit is an OLS line of bin area per Myr against bin-center age over the bins up
  to the 99th percentile: C₀ is its intercept, t_m = −C₀/slope, R² its fit (0 when the slope
  is not negative). Production is the youngest bin's area per Myr (the triangle's C₀ measured
  directly, robust to mesh quantization), scaled to Earth's radius. A plate's RMS speed is
  √(Σ a |ω × p|² / Σ a) over its cells, from the Euler vectors the frame stores; plates under
  10⁶ km² × (r/R⊕)² are skipped. Continental fraction counts every non-oceanic crust type.
  All but the continental maximum are means over frames ≥ 100 Myr.
- **People.** "Densest 10 % of land" takes only the fraction of the threshold-crossing cell
  that fits within 10 % of the land area.

## Results (engine 0.13.1, Standard, default config, 400 Myr)

Seeds `terraforge`, `alpha`, `kepler` and `beta`, run with `cargo run --release --example scorecard`.
Building and scoring takes about 20–40 s per seed. All four pass every hard gate (35 / 32 / 34 / 38
of 49 metrics pass; 1 / 1 / 4 / 1 soft failures). In the
table, ⚠ marks a warning and ✗ marks a soft failure.

| Metric | Earth | Good band | `terraforge` | `alpha` | `kepler` | `beta` |
|---|---|---|---|---|---|---|
| Land fraction (hard) | 29.1% (ETOPO1 on mesh) | 25.1–33.1% | 30.3% | 30.0% | 29.5% | 30.0% |
| Mean land elevation | 790 m (ETOPO1 on mesh) | 527–1185 m | 726 m | 681 m | 733 m | 657 m |
| Mean ocean depth (hard) | 3689 m (ETOPO1 on mesh) | 3294–4131 m | 4893 m ⚠ | 5080 m ⚠ | 4784 m ⚠ | 4990 m ⚠ |
| Land ≥ 1 km | 25.5% (ETOPO1 on mesh) | 15.9–40.8% | 20.8% | 17.2% | 20.3% | 17.2% |
| Land ≥ 2 km | 10.4% (ETOPO1 on mesh) | 6.50–16.6% | 6.68% | 6.13% ⚠ | 9.55% | 7.06% |
| Land ≥ 3 km | 4.85% (ETOPO1 on mesh) | 3.03–7.76% | 2.27% ⚠ | 2.60% ⚠ | 4.19% | 3.03% |
| W₁ land hypsometry vs Earth | 0.00 m (ETOPO1 on mesh) | ≤ 150 m | 149 m | 160 m ⚠ | 64.4 m | 140 m |
| W₁ ocean hypsometry vs Earth | 0.00 m (ETOPO1 on mesh) | ≤ 250 m | 1205 m ✗ | 1390 m ✗ | 1095 m ✗ | 1301 m ✗ |
| Shelf (0 to −200 m) share of surface | 4.31% (ETOPO1 on mesh) | 2.70–6.90% | 2.33% ⚠ | 2.54% ⚠ | 2.00% ⚠ | 2.73% |
| Mean shelf width (shelf area / coastline) | 58.2 km (ETOPO1 on mesh) | 36.4–93.2 km | 37.1 km | 38.9 km | 29.8 km ⚠ | 46.9 km |
| Largest landmass share of land (hard) | 0.54 (ETOPO1 on mesh) | 0.30–0.80 | 0.81 ⚠ | 0.48 | 0.25 ⚠ | 0.49 |
| Top-3 landmass share of land | 0.90 (ETOPO1 on mesh) | 0.70–1.01 | 0.99 | 0.96 | 0.66 ⚠ | 0.99 |
| Landmasses ≥ 10⁴ km² | 43.0 (ETOPO1 on mesh) | 14.3–86.0 | 22.0 | 22.0 | 30.0 | 31.0 |
| Korčák slope (10⁴–10⁶ km²) | -0.45 (ETOPO1 on mesh) | -0.75–-0.30 | -0.34 | -0.27 ⚠ | -0.34 | -0.48 |
| Median distance to coast (hard) | 463 km (ETOPO1 on mesh) | 343–926 km | 610 km | 628 km | 535 km | 684 km |
| 90th pct distance to coast (hard) | 1338 km (ETOPO1 on mesh) | 990–2676 km | 1798 km | 2037 km | 1479 km | 1960 km |
| Land > 500 km from coast | 47.3% (ETOPO1 on mesh) | 31.5–70.9% | 56.7% | 57.6% | 52.5% | 59.9% |
| Coastline box-counting dimension | 1.30 (ETOPO1 on mesh) | 1.22–1.38 | 1.23 | 1.23 | 1.19 ⚠ | 1.22 ⚠ |
| Shoreline development (coast / circle of land area) | 8.75 (ETOPO1 on mesh) | 5.83–13.1 | 7.27 | 7.60 | 7.89 | 6.77 |
| Mean land elevation 0–150 km from coast | 333 m (ETOPO1 on mesh) | 208–532 m | 387 m | 441 m | 434 m | 411 m |
| Mean land elevation 150–500 km from coast | 735 m (ETOPO1 on mesh) | 460–1177 m | 969 m | 964 m | 982 m | 898 m |
| Mean land elevation > 500 km from coast | 1018 m (ETOPO1 on mesh) | 636–1629 m | 696 m | 613 m ⚠ | 682 m | 611 m ⚠ |
| Land with neighbour relief > 1 km | 5.36% (ETOPO1 on mesh) | 2.98–9.64% | 11.4% ⚠ | 10.7% ⚠ | 14.2% ⚠ | 10.4% ⚠ |
| Hack's law exponent h (L ∝ Aʰ) | 0.57 (Hack 1957; Dodds & Rothman 2000) | 0.50–0.65 | 0.57 | 0.60 | 0.60 | 0.60 |
| Horton bifurcation ratio R_B | 4.00 (Horton 1945; Tarboton 1996) | 3.00–5.00 | 4.93 | 5.44 ⚠ | 5.05 ⚠ | 5.08 ⚠ |
| Main-stem sinuosity ÷ mesh path inflation (basins ≥ 10⁵ km², median) | – (Schumm 1963; coarse-mesh target) | 1.15–2.20 | 1.23 | 1.26 | 1.22 | 1.28 |
| Lake share of land | 1.80% (HydroLAKES, Messager 2016) | 0.50–3.00% | 2.02% | 2.00% | 1.16% | 1.46% |
| Endorheic share of land | 20.0% (Wang et al. 2018) | 10.0–30.0% | 6.27% ⚠ | 15.0% | 13.3% | 16.2% |
| Largest drainage basin share of land | 4.50% (Amazon ≈ 6.1 M km²) | 2.00–10.0% | 9.69% | 5.25% | 7.59% | 7.13% |
| Köppen A–E shares, L1 distance | 0.00 pts (Peel 2007 + Antarctica as E) | ≤ 20.0 pts | 22.3 pts ⚠ | 38.3 pts ⚠ | 53.4 pts ⚠ | 10.1 pts |
| Köppen A (tropical) | 17.2% (Peel 2007 + Antarctica as E) | 9.20–25.2% | 19.9% | 15.7% | 23.4% | 19.4% |
| Köppen B (arid) | 27.4% (Peel 2007 + Antarctica as E) | 19.4–35.4% | 19.0% ⚠ | 18.8% ⚠ | 24.3% | 28.0% |
| Köppen C (temperate) | 12.1% (Peel 2007 + Antarctica as E) | 4.10–20.1% | 12.4% | 17.0% | 8.67% | 11.4% |
| Köppen D (continental) | 22.3% (Peel 2007 + Antarctica as E) | 14.3–30.3% | 19.5% | 36.6% ⚠ | 2.17% ✗ | 24.6% |
| Köppen E (polar) | 21.0% (Peel 2007 + Antarctica as E) | 13.0–29.0% | 29.2% ⚠ | 12.0% ⚠ | 41.5% ✗ | 16.6% |
| Desert (BWh + BWk) share of land | 17.0% (Peel 2007; SPEC §6.9) | 12.0–22.0% | 9.87% ⚠ | 7.46% ⚠ | 15.4% | 11.8% ⚠ |
| Hyper-arid + arid land (P/PET < 0.2) | 17.2% (MEA 2005) | 10.0–25.0% | 7.64% ⚠ | 9.58% ⚠ | 12.9% | 9.65% ⚠ |
| Drylands (P/PET < 0.65) | 41.3% (MEA 2005) | 30.0–52.0% | 24.0% ⚠ | 34.8% | 26.2% ⚠ | 35.3% |
| Ice-covered land | 10.0% (NSIDC) | 3.00–20.0% | 28.2% ⚠ | 10.7% | 40.7% ✗ | 15.5% |
| People on the densest 10 % of land | – (clumping target, cf. Small & Cohen 2004) | 60.0–97.0% | 88.5% | 92.8% | 86.6% | 86.8% |
| People within 100 km of the coast | 40.0% (UN Atlas of the Oceans) | 25.0–60.0% | 27.8% | 11.5% ⚠ | 35.6% | 13.6% ⚠ |
| Labelled landforms | – (project target 20–32) | 15.0–40.0 | 30.0 | 30.0 | 30.0 | 30.0 |
| Continental crust share of surface (end) (hard) | 41.0% (Cogley 1984) | 33.0–48.0% | 35.0% | 35.1% | 35.2% | 35.0% |
| Continental area trend (abs. OLS slope) (hard) | 0.00 %/Gyr (validation-stats §2) | ≤ 5.00 %/Gyr | 0.27 %/Gyr | 0.20 %/Gyr | 2.17 %/Gyr | 0.57 %/Gyr |
| Continental fragments ≥ 10⁵ km² × (r/R⊕)² (end) | 14.0 (Cogley 1984) | 4.00–25.0 | 5.00 | 8.00 | 7.00 | 3.00 ⚠ |
| Largest continental block share (end) | – (cf. land 0.54) | 0.30–0.95 | 0.79 | 0.94 | 0.25 ⚠ | 0.99 ⚠ |
| Crust median distance to ocean crust (end) (hard) | – (R1 gate ≥ 300 km × r/R⊕) | ≥ 300 km | 767 km | 841 km | 704 km | 883 km |
| Crust 90th pct distance to ocean crust (end) | – (R1 gate ≥ 800 km × r/R⊕) | ≥ 800 km | 2013 km | 2367 km | 1675 km | 2163 km |
| Crust median distance, minimum over history (≥ 100 Myr) | – (R1 gate ≥ 300 km × r/R⊕) | ≥ 300 km | 740 km | 788 km | 694 km | 879 km |
| **Aggregate** | | | **0.884** | **0.856** | **0.789** | **0.894** |

**What the scorecard says today (400 Myr):**
- **Oceans are too deep.** Mean depth is 4.8–5.1 km against Earth's 3.69 km, and the W₁
  distance of the ocean hypsometry fails on every seed (1.1–1.4 km). Shelves cover about
  half of Earth's share (2.0–2.7 % against 4.3 %). R8 (GDH1 depth–age and eustasy) and R16
  (one shelf-break depth) target this.
- **High land is a little scarce, and too rugged.** Land above 3 km is 2.3–4.2 % against
  4.85 %, and the continental interiors (> 500 km from the coast) are lower than Earth's
  (610–700 m against 1018 m, partly because ETOPO includes the Antarctic ice surface). Land
  with more than 1 km of neighbour relief is 10–14 % against 5.4 % (bilinear ETOPO on the
  mesh), so `relief_1km_pct` warns on all four seeds.
- **Continents are compact.** Median distance to the coast is 535–684 km against Earth's
  463 km on the same mesh. Coastlines are slightly too smooth: box dimension 1.19–1.23
  against 1.30.
- **River networks look right.** Hack's exponent is 0.57–0.60 and main-stem sinuosity
  (divided by the mesh path inflation) is 1.22–1.28. The Horton R_B sits just above 5
  (4.9–5.4). Endorheic share is low on `terraforge` (6 %).
- **Climate is seed-dependent.** Against the reference renormalised with Antarctica, the
  Köppen L1 distance is 22 / 38 / 53 / 10 pts. Polar-heavy seeds (`kepler`, `terraforge`)
  have too much E and ice (29–42 % E, 28–41 % ice) and too little D (`kepler` 2 %, a soft
  failure). Deserts and arid land run low (BW 7.5–15 % against ≈ 17 %).
- **Continent health is fine at 400 Myr.** Crust is 35 % of the surface (Cogley: 41 %),
  the area trend after the first 100 Myr is ≤ 2.2 %/Gyr, and the crust median distance to
  the margin is 700–880 km.

**Long history (2000 Myr, `terraforge` and `alpha`).** Aggregate 0.774 / 0.757, and the
hard gates still pass. Continental-crust area stays at 35.1 % (drift ≤ 0.04 %/Gyr), and the
crust median distance falls only to 621 / 497 km (history minimum 558 / 475 km). The *land*
mask thins more: median distance to the coast falls to 503 / 363 km and the 90th
percentile to 1294 / 1090 km. The clearest long-run regression is in **hypsometry**:

| Metric | terraforge 2000 Myr | alpha 2000 Myr | Earth |
|---|---|---|---|
| Mean land elevation | 1202 m | 1259 m | 790 m |
| Land ≥ 1 km | 47 % | 48 % | 26 % |
| Mean elevation 150–500 km from the coast | 1570 m | 1673 m | 735 m |
| Land with neighbour relief > 1 km | 23 % | 28 % | 5.4 % |
| Mean ocean depth | 5391 m | 5331 m | 3689 m |

## Results: R8 + R16 (engine 0.15.8, Standard, default config)

Each cell: **baseline (0.14.1) → commit 2 (physics, old eustasy) → head (+ eustasy mode A)**.
Diagnostics come from commit 1, so the baseline is scored with the same code.

### 400 Myr, four seeds

| Metric | terraforge | alpha | kepler | beta |
|---|---|---|---|---|
| `mean_ocean_depth_m` (Earth 3689) | 4907 → **4768** → 4991 | 4856 → **4649** → 4937 | 4753 → **4625** → 4911 | 4796 → **4635** → 4736 |
| `w1_ocean_m` (≤ 250 good, ≥ 1000 fail) | 1218 F → 1081 F → 1303 F | 1165 F → **958 w** → 1247 F | 1064 F → **936 w** → 1222 F | 1106 F → **945 w** → 1047 F |
| `shelf_pct` (Earth 4.31 %) | 2.43 → **2.57** → 2.25 | 2.40 → **2.97 pass** → 2.53 | 1.84 → **2.17** → 1.77 | 2.29 → **2.48** → 2.19 |
| `shelf_width_km` (Earth 58) | 39.8 → 43.8 → 42.5 | 40.4 → 50.6 → 42.6 | 36.6 → 42.4 → 40.1 | 33.0 → 37.8 → 32.5 |
| `shelf_width_passive_km` (88) | 60.2 → 56.5 → 57.8 | 55.4 → 64.5 → 52.4 | 47.7 → 59.1 → 56.4 | 45.4 → 49.4 → 42.6 |
| `shelf_width_active_km` (31) | 23.8 → 23.4 → 25.1 | 21.6 → 23.8 → 23.3 | 12.4 → 14.7 → 14.2 | 16.8 → 17.6 → 16.7 |
| `ocean_on_cont_pct` (17 %) | 7.5 → 7.0 → 7.0 | 7.5 → 7.9 → 7.7 | 8.2 → 8.1 → 8.2 | 7.9 → 8.1 → 8.2 |
| `ocean_depth_oceanic_m` | 5252 → 5088 → 5321 | 5198 → 5002 → 5297 | 5117 → 4977 → 5285 | 5148 → 4988 → 5098 |
| `ocean_depth_cont_m` | 638 → 542 → 588 | 630 → 538 → 614 | 678 → 655 → 732 | 669 → 614 → 700 |
| `seafloor_age_mean_myr` / p99 | 33/244 → 42/260 → 52/265 | 42/318 → 44/318 → 54/342 | 31/252 → 32/220 → 31/149 | 42/246 → 43/238 → 38/247 |
| `ocean_sed_mean_m` | 130 → 283 → 237 | 116 → 253 → 236 | 98 → 206 → 128 | 174 → 312 → 211 |
| `land_pct` (hard) | 30.0 → 30.2 → 30.2 | 29.9 → 29.7 → 29.8 | 29.4 → 29.5 → 29.4 | 29.4 → 29.6 → 29.2 |
| `mean_land_m` | 686 → 677 → 669 | 723 → 721 → 665 | 577 → 578 → 614 | 728 → 659 → 700 |
| `w1_land_m` | 130 → 189 → 175 | 96 → 95 → 146 | 220 → 215 → 189 | 68 → 132 → 108 |
| `sea_level_range_m` / max | 127/68 → 133/76 → 273/238 | 128/75 → 105/74 → 321/296 | 78/78 → 46/47 → 238/258 | 121/74 → 127/71 → 151/166 |
| aggregate | 0.848 → 0.776 → 0.843 | 0.914 → 0.913 → 0.915 | 0.823 → 0.824 → 0.861 | 0.890 → 0.912 → 0.887 |

terraforge's aggregate drop at commit 2 is the climate group (desert BW 5.6 → 3.9 %, a continent
position change), not the ocean metrics. No hard failures in any run.

### 2000 Myr, terraforge

| Metric | baseline → commit 2 → head |
|---|---|
| `mean_ocean_depth_m` | 5263 → 5237 → **5081** |
| `w1_ocean_m` | 1575 → 1549 → **1393** (all fail) |
| `shelf_pct` | 2.55 → 2.63 → **2.81 pass** |
| `shelf_width_km` / passive | 29.0/38.4 → 35.1/60.6 → 38.2/50.3 |
| `mean_land_m` (Earth 790) | 968 → 897 → **809** |
| `w1_land_m` | 200 → 139 → 134 |
| `ocean_depth_oceanic_m` | 5649 → 5594 → 5451 |
| `sea_level_range_m` / max | 156/78 → 129/73 → 360/238 (bound 300 not reached) |
| aggregate | 0.772 → 0.828 → 0.817 |

### Measured depth budget (history head, terraforge, 400 Myr, head state)
The history's sea level stands **≈ 1030 m above the ridge datum** (raw), so ridge crests sit
≈ 3.6 km below sea level instead of Earth's 2.6 km. Over oceanic crust: GDH1 basement 4327 m,
sediment lift −112 m, plateaus −78 m, swells +51 m, sea-level offset +1026 m → 5112 m. The offset
grows from +214 m at 2 Myr to ≈ +1000 m by 250 Myr while mean continental thickness grows from
35.4 to 37.8 km: the area-pinned sea level follows the rising continental columns. That term,
not the depth–age curve, keeps the ocean ≈ 1 km too deep, and it also drowns the margins
(mean depth over continental crust ≈ 600 m, only a third of it in the 0–200 m shelf band).
R18 (crust regrowth and sediment lift on continents) and R9 (+260 m mean swell on continents)
own that term.

## Limits and next steps

- Default worlds run 400 Myr of history. The spaghetti regression appears beyond 1000 Myr;
  pass `duration_myr` (example) or `SCORECARD_MYR` (test) to score long histories.
- Seafloor age (M12–M13), plate-size exponent (M14) and the structure-function roughness
  exponent (M15) from validation-stats.md are not implemented yet. Natural follow-ups are
  the R1 per-operator area ledger and the R10 seafloor-age diagnostics.
- People and landform bands are project targets, not Earth measurements.
- Ice, Köppen, drylands and the hypsometry percentiles depend on configuration (orbit, CO₂,
  ocean fraction). The bands assume Earth-like defaults.

## References

- Amante, C., Eakins, B. W. (2009). ETOPO1 1 Arc-Minute Global Relief Model. NOAA Tech. Memo. NESDIS NGDC-24.
- Bryan, S. E., Ernst, R. E. (2008). Revised definition of Large Igneous Provinces (LIPs). *Earth-Sci. Rev.* 86, 175–202. https://doi.org/10.1016/j.earscirev.2007.08.008
- Charette, M. A., Smith, W. H. F. (2010). The volume of Earth's ocean. *Oceanography* 23(2), 112–114.
- Coffin, M. F., Eldholm, O. (1994). Large igneous provinces: crustal structure, dimensions, and external consequences. *Rev. Geophys.* 32, 1–36.
- Cogley, J. G. (1984). Continental margins and the extent and number of the continents. *Rev. Geophys.* 22(2), 101–122. https://doi.org/10.1029/RG022i002p00101
- Courtillot, V., Davaille, A., Besse, J., Stock, J. (2003). Three distinct types of hotspots in the Earth's mantle. *EPSL* 205, 295–308.
- Dodds, P. S., Rothman, D. H. (2000). Scaling, universality, and geomorphology. *Annu. Rev. Earth Planet. Sci.* 28, 571–610; see also arXiv:cond-mat/9808244.
- Hack, J. T. (1957). Studies of longitudinal stream profiles in Virginia and Maryland. USGS Prof. Paper 294-B.
- Horton, R. E. (1945). Erosional development of streams and their drainage basins. *GSA Bull.* 56, 275–370.
- Hutchinson, G. E. (1957). *A Treatise on Limnology*, vol. 1 (shoreline development index).
- Korčák, J. (1938); see Imre, A. R. (2015), *Arab. J. Geosci.*, for the modern form of the Korčák law.
- Mandelbrot, B. (1967). How long is the coast of Britain? *Science* 156, 636–638.
- Messager, M. L. et al. (2016). Estimating the volume and age of water stored in global lakes. *Nat. Commun.* 7, 13603. https://doi.org/10.1038/ncomms13603
- Millennium Ecosystem Assessment (2005). Ch. 22, Dryland Systems.
- NSIDC, Ice sheet quick facts (glaciated land ≈ 10 %).
- Peel, M. C., Finlayson, B. L., McMahon, T. A. (2007). Updated world map of the Köppen–Geiger climate classification. *HESS* 11, 1633–1644. https://doi.org/10.5194/hess-11-1633-2007
- Schumm, S. A. (1963). Sinuosity of alluvial rivers on the Great Plains. *GSA Bull.* 74, 1089–1100.
- Small, C., Cohen, J. E. (2004). Continental physiography, climate, and the global distribution of human population. *Current Anthropology* 45(2), 269–277.
- Strahler, A. N. (1957). Quantitative analysis of watershed geomorphology. *Trans. AGU* 38, 913–920.
- Tarboton, D. G. (1996). Fractal river networks, Horton's laws and Tokunaga cyclicity. *J. Hydrol.* 187, 105–117.
- Torsvik, T. H., Burke, K., Steinberger, B., Webb, S. J., Ashwal, L. D. (2010). Diamonds sampled by plumes from the core–mantle boundary. *Nature* 466, 352–355.
- UN Atlas of the Oceans: ≈ 40 % of people live within 100 km of the coast.
- Wang, J. et al. (2018). Recent global decline in endorheic basin water storages. *Nat. Geosci.* 11, 926–932 (endorheic basins ≈ 20 % of land).

## Results: R24 + R8 (0.16.1-r24, ridge-production iteration, Standard, default config)

Before = master (engine 0.16.0, R18 merged); after = R24 ridge production + R8 GDH1 depth,
sediment and shelf + supercontinent cadence + stretched margins. Seeds terraforge / alpha /
kepler / beta. The R8 + R16 section above measured R8 alone on engine 0.14.1.

| Metric | 400 Myr before | 400 Myr after | 2000 Myr before | 2000 Myr after | Earth |
|---|---|---|---|---|---|
| Aggregate | 0.835 / 0.905 / 0.850 / 0.894 | 0.797 / 0.855 / 0.920 / 0.882 | 0.869 / 0.829 / 0.847 / 0.766 | 0.874 / 0.870 / 0.892 / 0.891 | – |
| Mean ocean depth (m, hard) | 4831 / 4815 / 4900 / 4797 | 4210 / 4512 / 4159 / 4460 | 4837 / 5064 / 4827 / 4794 | 4271 / 4197 / 4088 / 4166 | 3689 |
| W₁ ocean hypsometry (m) | 1143 / 1125 / 1211 / 1107 (fail) | 523 / 821 / 470 / 771 | 1149 / 1373 / 1137 / 1104 (fail) | 583 / 507 / 399 / 476 | 0 |
| Ocean on continental crust | – | 8.2 / 7.7 / 8.6 / 8.0 % | – | 7.4 / 8.3 / 8.0 / 7.6 % | 17 % |
| Mean depth over oceanic crust (m) | – | 4517 / 4819 / 4472 / 4774 | – | 4564 / 4517 / 4387 / 4457 | – |
| Mean land elevation (m) | 666 / 765 / 570 / 673 | 849 / 853 / 821 / 837 | 639 / 999 / 931 / 1055 | 1031 / 1033 / 1072 / 1017 | 790 |
| Land ≥ 1 km | 16.5 / 17.2 / 12.0 / 19.2 % | 34.6 / 24.8 / 24.2 / 26.4 % | 14.0 / 30.7 / 29.2 / 33.6 % | 38.1 / 35.7 / 41.2 / 36.5 % | 25.5 % |
| Shelf share | 2.1 / 2.7 / 2.3 / 2.4 % | 1.9 / 1.8 / 1.8 / 1.9 % | 2.9 / 2.6 / 2.7 / 2.6 % | 2.7 / 2.7 / 2.7 / 2.6 % | 4.3 % |

- Ocean depth improves by ≈ 0.4–0.9 km and W₁ ocean moves from fail to warn on every seed.
- Land stands higher: the sea now cuts the continents lower, so the interior rises relative
  to it (mean land ≈ 1.0 km at 2000 Myr, Earth 790 m). R23 (crust recycling) lowers long-run
  land by ≈ 200 m; re-measure once both land.

Relief gate (`PREVIEW_TERRAIN_ONLY=1`, before → after): coast 0–100 km 273 → 265, 264 → 294,
254 → 292, 339 → 281 m; land ≥ 2000 m 7.8 → 6.3, 8.9 → 9.2, 5.0 → 8.0, 10.2 → 8.6 %; peaks
8.87 → 7.68, 8.86 → 7.78, 7.90 → 8.15, 7.87 → 8.85 km; interior above the coast on all seeds.
All pass.

## Results: water-volume sea level and supercontinent breakup (0.16.1-r24, water-volume iteration)

Before = the ridge-production iteration (R24 + R8, area-pinned sea level); after = the water-volume iteration. Seeds
terraforge / alpha / kepler / beta, Standard, default config. Means over 8 seeds and the
route comparison: `docs/research/r24-ridge-production.md` §8.

| Metric | 400 Myr before | 400 Myr after | 2000 Myr before | 2000 Myr after | Earth |
|---|---|---|---|---|---|
| Aggregate | 0.797 / 0.855 / 0.920 / 0.882 | 0.831 / 0.823 / 0.841 / 0.869 | 0.874 / 0.870 / 0.892 / 0.891 | 0.857 / 0.846 / 0.811 / 0.827 | – |
| Mean ocean depth (m, hard) | 4210 / 4512 / 4159 / 4460 | 4515 / 4603 / 4611 / 4484 | 4271 / 4197 / 4088 / 4166 | 4483 / 4434 / 4442 / 4499 | 3689 |
| W₁ ocean hypsometry (m) | 523 / 821 / 470 / 771 | 826 / 913 / 922 / 795 | 583 / 507 / 399 / 476 | 795 / 744 / 846 / 809 | 0 |
| Ocean on continental crust (%) | 8.23 / 7.66 / 8.58 / 8.00 | 8.87 / 7.09 / 15.7 / 9.60 | 7.44 / 8.29 / 7.97 / 7.58 | 10.00 / 10.8 / 17.8 / 9.31 | 17 |
| Land (%, hard) | 29.5 / 29.8 / 29.4 / 29.5 | 28.7 / 30.2 / 23.1 / 28.2 | 30.1 / 29.9 / 30.0 / 29.9 | 28.1 / 27.5 / 21.2 / 28.5 | 29.1 |
| Mean land elevation (m) | 849 / 853 / 821 / 837 | 720 / 865 / 506 / 869 | 1031 / 1033 / 1072 / 1017 | 816 / 1022 / 794 / 1045 | 790 |
| Land ≥ 1 km (%) | 34.6 / 24.8 / 24.2 / 26.4 | 22.1 / 25.0 / 14.5 / 25.2 | 38.1 / 35.7 / 41.2 / 36.5 | 25.8 / 32.9 / 28.5 / 35.4 | 25.5 |
| Largest eustatic anomaly (m) | 74.5 / 74.9 / 75.5 / 64.3 | 83.7 / 93.6 / 496 / 63.9 | 73.3 / 77.9 / 75.5 / 64.3 | 115 / 84.7 / 496 / 127 | ≈ 250 (Cretaceous) |

- Means over 8 seeds: aggregate 0.875 → 0.852 (400 Myr) and 0.861 → 0.848 (2000 Myr), no hard
  failures. Mean land, land ≥ 1 km and ocean on continental crust move toward Earth; ocean
  depth and W₁ ocean move away (the shore now sits where the water puts it, and long runs
  drift slowly upward as sediment fills the basins).
- Kepler stands ≈ 500 m high after its initial supercontinent breaks up (young ridges), with
  21–23 % land: the largest swing on the 8 seeds; the others swing 40–140 m.

Relief gate (`PREVIEW_TERRAIN_ONLY=1`, first `[profile]` line, water-volume iteration): coast 0–100 km 253 /
345 / 243 / 421 m, land ≥ 2000 m 5.8 / 7.8 / 7.6 / 12.5 %, peaks 6.79 / 7.51 / 7.29 / 8.49 km,
interior above the coast on all seeds. Kepler (243 m, high sea stand) and beta (421 m) miss
the 250–350 m coast band; the rest passes. The full-pipeline `[final]` line was not run.

## Results: subduction-girdle breakup (0.16.1-r24, girdle breakup iteration)

Before = the water-volume iteration; after = the girdle breakup iteration (the subduction girdle pulls supercontinents
apart, `docs/research/r24-ridge-production.md` §10). Seeds terraforge / alpha / kepler / beta,
Standard, default config.

| Metric | 400 Myr before | 400 Myr after | 2000 Myr before | 2000 Myr after | Earth |
|---|---|---|---|---|---|
| Aggregate | 0.831 / 0.823 / 0.841 / 0.869 | 0.879 / 0.827 / 0.705 / 0.892 | 0.857 / 0.846 / 0.811 / 0.827 | 0.940 / 0.861 / 0.863 / 0.908 | – |
| Mean ocean depth (m, hard) | 4515 / 4603 / 4611 / 4484 | 4386 / 4353 / 4175 / 4423 | 4483 / 4434 / 4442 / 4499 | 4474 / 4442 / 4498 / 4385 | 3689 |
| W₁ ocean hypsometry (m) | 826 / 913 / 922 / 795 | 699 / 663 / 747 / 734 | 795 / 744 / 846 / 809 | 786 / 752 / 883 / 696 | 0 |
| Ocean on continental crust (%) | 8.87 / 7.09 / 15.7 / 9.60 | 11.7 / 12.4 / 23.2 / 10.9 | 10.00 / 10.8 / 17.8 / 9.31 | 9.01 / 10.2 / 17.2 / 12.0 | 17 |
| Land (%, hard) | 28.7 / 30.2 / 23.1 / 28.2 | 26.5 / 26.0 / **15.8** / 27.2 | 28.1 / 27.5 / 21.2 / 28.5 | 28.6 / 27.9 / 22.1 / 26.2 | 29.1 |
| Mean land elevation (m) | 720 / 865 / 506 / 869 | 743 / 591 / 807 / 755 | 816 / 1022 / 794 / 1045 | 911 / 843 / 787 / 715 | 790 |
| Land ≥ 1 km (%) | 22.1 / 25.0 / 14.5 / 25.2 | 21.5 / 14.4 / 31.1 / 21.3 | 25.8 / 32.9 / 28.5 / 35.4 | 29.8 / 25.3 / 26.0 / 23.8 | 25.5 |
| Largest eustatic anomaly (m) | 83.7 / 93.6 / 496 / 63.9 | 141 / 124 / 805 / 103 | 115 / 84.7 / 496 / 127 | 127 / 140 / 805 / 140 | ≈ 250 (Cretaceous) |

- Means: aggregate 0.841 → 0.826 (400 Myr) and 0.835 → 0.893 (2000 Myr).
- One hard failure: kepler's land at 400 Myr (15.8 %, fail edge 17.1 %). Its high stand after
  the initial breakup grows from 496 to 805 m as the mean ocean-floor age falls to ≈ 31 Myr;
  the collapse also happens with the dispersal flow switched off (research note §10.4).
  Follow-up: ridge production right after a breakup.

Relief gate (`PREVIEW_TERRAIN_ONLY=1`, first `[profile]` line, girdle breakup iteration): coast 0–100 km 275 /
196 / 291 / 302 m, land ≥ 2000 m 10.3 / 5.5 / 15.3 / 8.2 %, peaks 8.10 / 7.03 / 7.68 / 8.51 km,
interior above the coast on all seeds. Alpha (196 m) misses the 250–350 m coast band low;
kepler and beta, which missed in the water-volume iteration, now pass. The full-pipeline `[final]` line was not run.

## Results: trench resistance and age-dependent ridge push (engine tag 0.16.0-r26)

Before = the R24 girdle breakup iteration (0.16.1-r24); after = R26 (`docs/research/r26-post-breakup-ridges.md`). Seeds
terraforge / alpha / kepler / beta, Standard, default config.

| Metric | 400 Myr before | 400 Myr after | 2000 Myr before | 2000 Myr after | Earth |
|---|---|---|---|---|---|
| Aggregate | 0.879 / 0.827 / 0.705 / 0.892 | 0.782 / 0.881 / 0.803 / 0.763 | 0.940 / 0.861 / 0.863 / 0.908 | 0.851 / 0.872 / 0.865 / 0.793 | – |
| Land (%, hard) | 26.5 / 26.0 / **15.8** / 27.2 | 26.7 / 25.3 / 24.7 / 26.7 | 28.6 / 27.9 / 22.1 / 26.2 | 27.1 / 25.6 / 26.2 / 23.2 | 29.1 |
| Largest eustatic anomaly (m) | 141 / 124 / 805 / 103 | 108 / 178 / 316 / 130 | 127 / 140 / 805 / 140 | 176 / 178 / 648 / 190 | ≈ 250 |
| Mean seafloor age (Myr) | 43.8 / 39.1 / 46.5 / 47.1 | 49.3 / 49.6 / 51.2 / 59.8 | 45.3 / 42.3 / 45.9 / 46.3 | 57.3 / 53.8 / 54.2 / 62.5 | 64 |
| p99 seafloor age (Myr) | 219 / 168 / 227 / 235 | 238 / 222 / 239 / 331 | 220 / 223 / 267 / 236 | 324 / 277 / 298 / 317 | 180 |
| Production (km²/yr) | 4.12 / 4.13 / 4.13 / 3.36 | 3.44 / 3.68 / 3.70 / 2.98 | 3.79 / 4.31 / 4.26 / 3.88 | 3.20 / 3.52 / 3.62 / 3.22 | 3.0 |
| Median plate speed (cm/yr) | 6.05 / 4.72 / 4.71 / 3.90 | 3.85 / 3.91 / 3.60 / 3.00 | 3.92 / 4.46 / 3.60 / 3.74 | 3.02 / 3.09 / 3.25 / 2.75 | 4.0 |
| Land ≥ 2 km (%) | 8.73 / 4.21 / 12.2 / 6.44 | 2.58 / 6.80 / 4.02 / 2.93 | 11.6 / 9.67 / 10.3 / 8.65 | 6.00 / 6.40 / 7.54 / 4.42 | 10.4 |

- Means: aggregate 0.826 → 0.807 (400 Myr) and 0.893 → 0.845 (2000 Myr). No hard failures
  after the change (kepler's land failure at 400 Myr is cleared).
- Relief gate (first `[profile]` line): coast 0–100 km 275 / 196 / 291 / 302 → 185 / 237 / 201 /
  218 m, all low of the 250–350 m band; land ≥ 2000 m 10.3 / 5.5 / 15.3 / 8.2 → 3.4 / 8.1 / 5.0 /
  3.9 %; peaks 7.58 / 8.58 / 7.74 / 7.31 km. Mean coast over 8 seeds 271 → 229 m. The `[final]`
  line was not run.

## Mountain relief against Earth (engine 0.16.29)

Relief here is the standard deviation (m) of cell heights around a smoothed surface (0.5 self + 0.5
neighbors, 8 passes at Standard, 2 at Draft), by the height of that surface. Ice sheets are left out on
Earth and on our worlds. Unless stated otherwise, the figures were measured on 0.16.26-tex2, before the merge with
0.16.27 (true km) and 0.16.28 (no lakes on ice); what those change is at the end.

**Earth's side.** The scorecard's 0.5° ETOPO1 grid smooths twice on the way to a cell: when it was reduced
and when it is read between grid points. A finer grid (AWS open terrain tiles, zoom 5, 4.9 km at the
equator) was therefore averaged over each mesh cell, which is what a cell height stands for: the relief
inside a cell is added separately by `World::detail_at`. A single point per cell is the upper bound.

| Standard mesh | 1–2 km | 2–3 km | 3–4 km | > 4 km |
|---|---|---|---|---|
| 0.5° grid, ice sheets included (as first compared) | 269 | 276 | 260 | 227 |
| 0.5° grid | 280 | 442 | 396 | 227 |
| Fine grid, mean of each cell (**target**) | 319 | 511 | 460 | 243 |
| Fine grid, one point per cell | 420 | 673 | 628 | 364 |

The coarse grid hid 7–14 % at Standard; at Draft it adds 9–14 %. The ice sheets, which are smooth, hid much more.

**Result**, sorrel1–6, 400 Myr, finished worlds:

| | 1–2 km | 2–3 km | 3–4 km | > 4 km |
|---|---|---|---|---|
| Standard: Earth | 319 | 511 | 460 | 243 |
| Standard: before → after | 257 → 231 | 542 → 421 | 611 → 404 | 499 → 289 |
| Draft: Earth | 231 | 364 | 328 | 202 |
| Draft: before → after | 191 → 179 | 393 → 313 | 444 → 284 | 348 → 192 |

- Between 1 and 2 km the simulated surface decides: it differs more between seed groups (232 to 436 m) than the
  texture adds. Ground below 1 km is smoother than Earth's (156 m against 209 at 0.5–1 km); this change
  does not touch it.
- Highest cell of all, mean: 6,709 → 5,554 m (Standard), 6,304 → 5,325 m (Draft). Highest ice-free cell: 5,381 → 5,107 m and
  4,902 → 4,816 m; Earth 5,736 and 5,442 m as cell means. It was not a target.
- On other seeds (an independent review, cold1–4) relief above 4 km at Standard is 335 m. Ground above 2 km under ice sheets,
  left out above, gets rougher inside its cells: 188 → 280 m in that review, with twice the sub-cell strength used now.
- Land above 1 / 2 / 3 / 5 km (% of land, Standard): 30.2 / 7.9 / 3.5 / 0.32 → 30.4 / 8.2 / 3.6 / 0.12.
- Landmasses ≥ 10⁴ km² 34.0 → 34.5 (Standard), 44.8 → 44.2 (Draft). Lakes 0.68 → 0.64 % and 0.46 → 0.44 % of the planet.
- Aggregate 0.873 → 0.872 (Standard), 0.838 → 0.836 (Draft).
- Height steps between neighboring cells in young belts against old ones: 527 and 200 m (Standard).
- Relief gate, seeds terraforge / alpha / kepler / beta: coast 0–100 km 183 / 197 / 195 / 194 → 187 / 201 / 195 / 188 m,
  interior above the coast on all seeds.

**Close zoom**, 0.16.26 → now. poppy1–5 (Standard, 15 places) and heath1 (High, 2 places), 400 Myr. The places are the highest of the
simulated surface, at least 900 km apart. Detail erosion now covers all high ground (`World::erodible_relief`), the sub-cell noise
is interpolated across cells, and its extra strength on high ground is 350 m, as more looked like a uniform pattern on plateaus.

| | Standard | High |
|---|---|---|
| Ice-free cells without detail erosion, 2–3 / 3–4 / > 4 km (%) | 3.5 / 2.1 / 1.1 → 0 / 0 / 0 | 14.8 / 1.2 / 1.1 → 0.3 / 0 / 0 |
| Steps over 150 m between 0.25 km pixels, not eroded (per 100,000) | 62 → 5 | 270 → 3 |
| The same where the pixels lie in different cells | 7,266 → 11 | 7,087 → 4 |
| Steps over 150 / 300 / 500 m, as shown | 1,842 / 145 / 21 → 1,740 / 156 / 21 | 1,937 / 180 / 18 → 2,654 / 260 / 30 |
| Steps over 150 / 300 / 500 m between 1 km pixels, as shown | 21,547 / 4,348 / 358 → 20,379 / 4,022 / 300 | 32,053 / 6,435 / 420 → 34,579 / 7,806 / 593 |
| Relief in squares of 16 km, 0.25 km pixels (m), not eroded | 120 → 118 | 192 → 114 |
| The same, as shown | 269 → 272 | 269 → 360 |
| Highest point, 0.25 km pixels, mean (m) | 6,241 → 6,518 | 6,671 → 7,798 |
| Highest point, 1 km pixels, mean (m) | 7,421 → 7,617 | 7,800 → 8,238 |

- Relief between cells on these seeds, 1–2 / 2–3 / 3–4 / > 4 km: 365 / 473 / 407 / 264 m at Standard, 237 / 339 / 274 / 192 m at
  Draft (with heath1–3). All are within 25 % of Earth.
- **Highest points are not lower than before, and steep steps are more common at High.** Both goals are missed on these seeds. The High
  figures rest on one world with two places. An independent review measured 11 High places in four worlds and 12 Standard places (squares of
  160 km, 0.25 km pixels, new minus old, ± standard error), which do not confirm a general rise:
  highest point 6,835 → 6,674 m at High (−161 ± 372) and 6,514 → 6,694 m at Standard (+180 ± 222, higher at 9 of 12 places, so a small
  rise is possible); steps over 150 / 300 / 500 m at High +327 ± 395 / +32 ± 76 / −7 ± 20 per 100,000.
- Eroding all high ground makes more steep ground by itself (steps over 150 m at the 11 High places: 849 per 100,000 with the old gate, 2,508 with the new one, on
  the same terrain); the calmer terrain offsets it.
- Steps over 300 m are about seven times as common as on Earth, in 0.16.26 as well: 240–260 per 100,000 against about 35 at Earth's nine
  highest places.
- The highest point of all, 15.7 km in poppy2, was a wall one pixel wide: a river head with no catchment climbed at the steepest
  slope allowed. 0.16.26 has such walls too (up to 7.2 km high on these seeds). 0.16.28 fixes the river heads, and the place now
  reaches 8.8 km (below). The walls do not explain the two misses: without that place, the mean at 1 km pixels falls from 7,315
  to 7,040 m.
- The solve of one place takes as long as before; slightly more land needs one.

**With 0.16.28**, the highest place of three of these worlds, 0.16.26-tex2 → 0.16.29 (0.25 km pixels at 160 km, 1 km at 500 km):

| | Highest point (m) | Largest step between pixels (m) | Steps over 150 / 300 / 500 m (per 100,000) |
|---|---|---|---|
| poppy1, all ice, 160 km | 8,439 → 8,473 | 873 → 906 | 3,945 / 129 / 9 → 3,681 / 106 / 8 |
| poppy1, 500 km | 8,769 → 8,724 | 3,857 → 1,980 | |
| poppy2, nearly all ice, 160 km | 8,384 → 8,981 | 776 → 971 | 1,185 / 115 / 19 → 1,201 / 102 / 20 |
| poppy2, 500 km | 15,692 → 8,781 | 11,517 → 2,138 | |
| poppy3, no ice, 160 km | 6,637 → 6,906 | 1,666 → 1,544 | 2,300 / 238 / 39 → 2,190 / 321 / 95 |
| poppy3, 500 km | 6,861 → 6,782 | 2,452 → 1,952 | |

None of the three worlds has a lake on ice, and a high-detail region of 99 km at each place needs 128 to 169 MiB, within the 192 MiB
of the web. The terrain before erosion is the same at the ice-free place; the rest differs because 0.16.28 routes river heads
differently. Steps over 500 m more than double there (39 → 95), but that is not general. An independent review compared 15 ice-free
places in four worlds before and after the merge: 38.8 → 36.5 per 100,000 (−2.4 ± 2.2, one standard error), more at 5 places
and fewer at 10. It did not reproduce the 39 → 95 exactly. Single places move either way, probably because rivers take
other routes; that is likely, not proven.

**Cliffs beside lakes (fixed by PR #48, engine 0.16.29-water1).** Detail erosion can cut the ground beside a lake far below its water, because the solver
holds the lake at its level but does not hold up the shore. Example: marlinspike (Standard, 400 Myr), 15.763° S, 7.417° W, a lake at
3,365 m with a drop of 1,867 m from one 0.25 km pixel to the next; 0.16.28 has no cliff there. Shores of the largest
ice-free lakes above 2 km in three worlds (marlinspike, ostrava3, quillwort; 12 lakes per column), from the same review:

| Shore pixels below the lake by | 0.16.28 | This change, with the old gate of detail erosion | This change | With PR #48 |
|---|---|---|---|---|
| over 100 m (%) | 2.9 | 4.5 | 7.7 | 0.5 |
| over 300 m (%) | 0.9 | 1.2 | 2.0 | 0 |

So such cliffs are more common per length of shore with this change, while there are about half as many lakes above 2 km (436 → 220 over
eight worlds). PR #48 removes them. The last column is the same
12 lakes at the same 1 km cells; the deepest shore pixel lies 184 m below its lake (1,007 m before). At marlinspike the largest step
within 5 km of the place above goes from 1,796 to 347 m.

**Other gravities and sizes**, 0.16.27's true km alone → with this change. juniper1–2, Standard, 400 Myr, six places per row,
squares of 160 km, 0.25 km pixels, mean change ± standard error. Measured before the merge with 0.16.28:

| | Highest cell (m) | Highest point, mean (m) | Steps over 150 m (per 100,000) | Steps over 300 m | Relief between cells above 4 km (m) |
|---|---|---|---|---|---|
| 0.3 g | 13,440 → 11,700 | 14,790 → 14,890 (+102 ± 670) | 12,470 → 12,710 (+234 ± 870) | 2,300 → 2,605 (+305 ± 340) | 1,260 → 920 |
| 0.5 g | 10,080 → 8,397 | 9,990 → 9,709 (−282 ± 390) | 5,168 → 4,192 (−977 ± 550) | 609 → 429 (−180 ± 110) | 1,042 → 650 |
| 2 g | 5,081 → 4,096 | 4,614 → 4,612 (−2 ± 230) | 1,021 → 549 (−471 ± 410) | 98 → 42 (−56 ± 37) | no such land |
| Radius 0.5 | 7,682 → 6,248 | 7,323 → 6,458 (−864 ± 300) | 3,444 → 1,741 (−1,700 ± 770) | 590 → 183 (−408 ± 220) | 776 → 349 |
| Radius 2 | 5,556 → 5,143 | 4,509 → 4,741 (+232 ± 230) | 929 → 678 (−251 ± 340) | 68 → 43 (−25 ± 37) | no such land |

- **Only two seeds**, so the errors describe the scatter between places and not between worlds.
- **At radius 0.5 the highest points get lower**, by 864 ± 300 m on these two seeds, which was not a goal. The drop is not general: three places of
  a third seed (tamarack9, from the review) go from 8,001 to 7,733 m, from 5,560 to 7,338 m and from 4,676 to 5,363 m.
- **At 0.3 g the ground stays very steep**, with or without this change: steps over 300 m are about ten times as common as on default worlds
  (240–260).
- Land above 1, 2, 3 and 5 km moves by at most 0.43 points.
- *Known limit:* the mountain texture starts at the same heights on every planet (700 m, in full above 3,200 m). The heights from
  which ground counts as high for the relief inside cells and for detail erosion go with the height of the highest plateau.
  The two agree only at 1 g.
