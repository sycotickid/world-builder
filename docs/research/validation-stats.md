# Earth statistics for validating a procedural planet

Research note (no code changes). This note collects quantitative Earth statistics that a
generated world can be tested against. For each one it gives the Earth value, how to
compute it on our Voronoi sphere mesh, and a source. It ends with a proposed automated
**Earth-likeness scorecard**.

**What we validate today.** `tests/earth_climate.rs` (see `docs/earth-validation.md`) runs
the climate, epoch and Köppen stages on real ETOPO1 topography. It checks zonal T/P,
regional cycles, Köppen shares (Peel 2007) and ice cover. Nothing checks **the shape of
generated worlds**: hypsometry, landmass sizes, continent compactness, relief spectra,
seafloor ages, river-network scaling. So regressions such as the >1000 Myr "spaghetti
continents" can only be caught by eye. This note fills that gap.

**Method used for the reference numbers.** Values marked **[fixture]** were computed for
this note from the repo's ETOPO1 fixture (`crates/worldcore/tests/fixtures/earth_etopo1_0p5deg.i16`):
- 0.5° grid, ice surface;
- a cell is land if most of its 9 subsamples are ≥ 0 m;
- cells are area-weighted; the scripts used 8- or 4-connectivity on the lat/lon grid.

The fixture has almost the same spacing as Standard (≈ 55 km), so it is the right
resolution for comparison. Literature values are cited where verified. **Recommendation:**
the test suite should compute every reference value **in-test, with the same metric code,
from ETOPO1 sampled to the same mesh** (as `earth_climate.rs` already does for climate).
Stencil and resolution biases then cancel, which matters most for perimeter and fractal
metrics.

---

## 1. Hypsometry (elevation distribution)

| Quantity | Earth value | Source |
|---|---|---|
| Land fraction (ice-surface DEM, sea level 0) | **29.0 %** | [fixture]; ≈ 29 % is the textbook value |
| Mean land elevation | **798 m** | [fixture]. Literature: 797 m (ETOPO1, Amante & Eakins); historical estimates 700 m (1895), 840 m (1921), 871 m (1931), per [an atmospheric-mass study, arXiv:1810.08658](https://arxiv.org/pdf/1810.08658) |
| Mean ocean depth | **3,686 m** [fixture]; **3,682.2 m** | [Charette & Smith 2010, *Oceanography* 23(2), 112–114](https://tos.org/oceanography/article/the-volume-of-earths-ocean) |
| Mean solid-surface elevation | −2,386 m | [fixture] |
| Bimodality | 85 % of the surface lies in two narrow bands, between +2 km and −0.5 km, plus the abyssal mode | [SERC hypsometric curve](https://serc.carleton.edu/mathyouneed/hypsometric/index.html) |

**Percent of total surface per elevation band [fixture]:**

| Band (m) | % surface | | Band (m) | % surface |
|---|---|---|---|---|
| < −6000 | 0.51 | | 0 to 200 | 7.61 |
| −6000 to −5000 | 13.93 | | 200 to 500 | 8.41 |
| −5000 to −4000 | **22.81** (abyssal mode) | | 500 to 1000 | 5.50 |
| −4000 to −3000 | 16.42 | | 1000 to 2000 | 4.40 |
| −3000 to −2000 | 6.08 | | 2000 to 3000 | 1.65 |
| −2000 to −1000 | 3.17 | | 3000 to 4000 | 0.93 |
| −1000 to −200 | 3.38 | | 4000 to 5000 | 0.38 |
| −200 to 0 (shelf) | 4.70 | | > 5000 | 0.12 |

Land above a threshold, as a share of land [fixture]:
- ≥ 500 m: 44.8 %
- ≥ 1 km: **25.8 %**
- ≥ 2 km: **10.6 %**
- ≥ 3 km: **4.9 %**

These include the Antarctic and Greenland ice surfaces. Recompute without ice-sheet cells
when comparing with bedrock worlds.

**On our mesh.**
- Area-weighted histogram of `elevation` over cells, with Voronoi `cell_area` as the weight.
- Mean land and ocean elevations are area-weighted means.
- **Bimodality index:** let p_cont be the probability mass in [−500, +2000] m and p_abyss
  the mass in [−6000, −3000] m. Earth [fixture]: p_cont ≈ 34.5 % (sum of the bands from
  −1000 to +2000, roughly), p_abyss ≈ 53.2 %.
- **Earth's mover's distance (W₁)** between the world's and Earth's hypsometric CDFs, in
  metres. One robust number per world.
- *Ocean-fraction conditioning:* our ocean fraction is a user setting. Compare the
  **land-only** and **ocean-only** CDFs separately, each normalised to its own area, so a
  60 % ocean world is not penalised for its sea level.

**Elevation vs crust type / age.**
- **Ocean depth vs age:** Parsons & Sclater (1977), d ≈ 2500 + 350·√t m for t ≲ 70 Myr,
  flattening to about 6.4 km for old crust ([PDF](https://topex.ucsd.edu/geodynamics/parsons_sclater77.pdf)).
  We already *impose* this law in Phase F. The test is that the **history** delivers a
  sensible age field (§4), not that the law holds.
- **Continental crust thickness by province** ([Christensen & Mooney 1995, JGR 100(B6), 9761–9788](https://doi.org/10.1029/95JB00259)):
  - extended crust 30.5 km;
  - orogens 46.3 km;
  - shields and platforms ≈ global mean, ≈ 39 km (the follow-up compilations give a world
    mean of 39.2 ± 8.5 km).
- **Cogley's estimate:** continental crust *including margins* averages **36 km**, with a
  volume of 7.2 × 10⁹ km³ ([Cogley 1984, Rev. Geophys. 22(2), 101–122](https://doi.org/10.1029/RG022i002p00101)).
- **Test on our mesh:**
  - area-weighted mean `crustThickness` over continental crust (target 35–40 km);
  - per-class means: craton ≈ 38–42 km, orogen 45–50 km, rift < 32 km.
- **Data:** CRUST1.0, 1° global, 8 layers including 3 sediment layers ([Laske et al. 2013](https://igppweb.ucsd.edu/~gabi/crust1.html)).

## 2. Land, continental crust and shelf fractions

| Quantity | Earth | Source |
|---|---|---|
| Continental crust area (incl. shelves and slopes) | **210.4 × 10⁶ km² = 41 %** of surface, in **14 continents** | [Cogley 1984](https://doi.org/10.1029/RG022i002p00101) |
| Land + shelf to −200 m | 33.7 % | [fixture] |
| Land | 29.0 % | [fixture] |

**On our mesh.**
- `continental_area_fraction` = Σ area(crustType ∈ {continental, orogen, arc-on-continent, craton, rift}) / 4πR².
- Flooded continental crust = continental area − land area. Earth: 41 − 29 = **12 % of the
  surface**, i.e. ≈ 29 % of continental crust is submerged as shelves and slope.
- **Spaghetti / area-conservation check (new):** track `continental_area_fraction(t)` over
  the history. On Earth, continental area changes slowly, by a few % per Gyr.
  - Proposed tolerance: |Δ| < 5 % (relative) per 1000 Myr, unless growth by arc accretion
    is intended.
  - A systematic decline means crust is lost in overlaps or resampling. This is a cheap
    regression detector for the long-run degradation.

## 3. Landmass size distribution and continent shape

### 3.1 Count and size of landmasses [fixture, 0.5°]

8-connectivity merges Afro-Eurasia via Suez and the Americas via Panama:
- **136** landmasses ≥ 1 cell (4-connectivity: 185);
- largest five, in 10⁶ km²: **79.5** (Afro-Eurasia), **39.2** (Americas), **13.8**
  (Antarctica), **7.6** (Australia), **2.5** (Greenland);
- largest landmass holds **53.8 %** of all land; the top 3 hold **89.6 %**.

Cumulative counts N(A ≥ a):

| a (km²) | 3e3 | 1e4 | 3e4 | 1e5 | 3e5 | 1e6 | 3e6 | 1e7 |
|---|---|---|---|---|---|---|---|---|
| N | 97 | 43 | 33 | 16 | 9 | 5 | 4 | 3 |

The **Korčák slope** (log N(≥A) vs log A over 10⁴–10⁶ km²) is **−0.49**. Korčák's law says
N(≥A) ∝ A^(−b) with b ≈ D/2, where D is the coastline fractal dimension (summary in
[Imre 2015, Arab. J. Geosci.](https://link.springer.com/article/10.1007/s12517-014-1481-0)).
A recent global analysis of 131,063 islands over > 8 decades of area, from ASTER topography,
fits self-affine scaling ([Oline et al., arXiv:2512.16659](https://arxiv.org/abs/2512.16659),
preprint; exponents not quoted here).

At 55 km the mesh resolves islands only from about 3 × 10³ km². So the test should use the
**10⁴–10⁶ km² range** and the **big-landmass statistics**.

**On our mesh.**
- Connected components of land cells over the Delaunay adjacency (CSR). Use a union-find
  with a fixed index order, which is deterministic.
- Sum cell areas per component; sort with an index tiebreak.
- Metrics:
  - `n_landmasses(A ≥ 10⁴ km²)`, Earth **43**;
  - `share_largest`, Earth **0.54**;
  - `share_top3`, Earth **0.90**;
  - Korčák slope, Earth **−0.49 ± 0.15**;
  - number of "continents" (≥ 10⁶ km²), Earth **5** with 8-connectivity; Cogley counts 14
    continents of continental crust.
- *Note:* on a world with a different ocean fraction, use the same metrics with tolerance
  bands that widen with |ocean_frac − 0.71|.

### 3.2 Compactness / anti-spaghetti metrics

The isoperimetric quotient **Q = 4πA/P²** is fragile: P is resolution- and stencil-dependent,
and isthmuses merge continents. On the fixture's staircase perimeter:
- Antarctica 0.235, Australia 0.274;
- Afro-Eurasia 0.048 and the Americas 0.044, both joined by isthmuses.

So Q is only useful when computed with the **same code on ETOPO sampled to the same mesh**.

**Recommended primary metric: distance-to-coast distribution.** It is robust and needs no
perimeter. Multi-source Dijkstra from all ocean cells over the mesh adjacency, with edge
length = great-circle distance between cell centres. Earth [fixture], centre-to-centre,
area-weighted over land:

| Quantity | Earth |
|---|---|
| Median distance to coast | **445 km** (436 km excl. > 60°S) |
| Mean | **551 km** |
| 75th / 90th / 99th percentile | 848 / 1218 / 1634 km |
| Maximum ("pole of inaccessibility") | 1924 km (literature value for Eurasia ≈ 2,500 km measured from true coastline; the 0.5° grid underestimates) |
| Land within 250 / 500 / 1000 km of coast | 32.9 % / 54.1 % / 81.7 % |

Spaghetti continents collapse this distribution. A 300 km-wide filament has *all* its land
within ≈ 150 km of the coast. Proposed **regression thresholds** for an Earth-like ocean
fraction:
- median ≥ 300 km;
- 90th percentile ≥ 800 km.

These should be met at 500, 1000, 2000 and 3000 Myr of history.

**Secondary shape metrics:**
- **Interior fraction:** share of continental-crust cells whose entire k-ring
  (k = 3 on Standard, ≈ 165 km) is also continental. It is sensitive to filamentation.
- **Elongation:** ratio of the principal second moments of a landmass's cell positions,
  projected into its tangent plane at the centroid. Report the area-weighted mean over
  landmasses ≥ 10⁶ km², with the Earth reference computed in-test.
- **Coast length per land area** (km/km²), at matched resolution.

### 3.3 Coastline fractal dimension

Richardson's data, as interpreted by
[Mandelbrot 1967, *Science* 156, 636–638](https://doi.org/10.1126/science.156.3775.636),
give **D ≈ 1.25** for the west coast of Britain (among the most irregular) and **D ≈ 1.02**
for South Africa. Typical rugged coasts lie at 1.15–1.3. Coasts are fractal only over
finite ranges.

**On our mesh / tiles.** Divider (Richardson) method. Measure the coast polyline length
L(ε) at rulers ε = 2, 4, 8, 16 cells; then D = 1 − slope(log L, log ε).
- At 55 km over 110–880 km, D mostly reflects continental-scale shape. Expected D ≈
  1.05–1.2.
- At detail tiles (1 km–250 m) it tests amplification. Target 1.15–1.3 on rugged,
  tectonically active or glaciated coasts and ≈ 1.05 on passive sandy coasts.

## 4. Seafloor age

| Quantity | Earth | Source |
|---|---|---|
| Mean ocean-crust age | **64.2 Myr** | [Seton et al. 2020, G³ 21, e2020GC009214](https://doi.org/10.1029/2020GC009214) |
| Area–age distribution | Roughly triangular: dA/dt = C₀(1 − t/t_m), with C₀ ≈ 3 km²/yr and t_m ≈ 180 Myr | Parsons 1982, JGR 87(B1), 289–302 ([record](https://scilit.com/publications/54097597a17d16f92107ff5897a88b91)). Values as summarised in [Becker et al. 2009 preprint](https://www-udc.ig.utexas.edu/external/becker/preprints/bcbm08.pdf); the interpretation is debated |
| Spreading-rate mix | intermediate (55–75 mm/yr) crust ≈ 20 % of preserved floor; ultraslow 5 %; super-fast 3 % | Seton 2020 |

**On our mesh.**
- Histogram of `crustAge` over oceanic cells in 10 Myr bins.
- Fit a linear decline. Report the mean age, the max age (99th percentile), and the RMS
  misfit of the normalized histogram against the triangle with t_m = 180 Myr.
- *Expectation for our sim:* with the "> 180 Myr preferentially subducted" rule, the 99th
  percentile should sit ≈ 170–200 Myr and the mean ≈ 55–75 Myr.
- A mean ≫ 80 Myr means too little subduction. A pile-up at the cap means the cap is
  doing all the work.
- For a triangular distribution the mean is t_m/3 = 60 Myr, which matches Earth well.

## 5. Plate sizes

| Quantity | Earth | Source |
|---|---|---|
| Plate count | **52** plates in PB2002 (14 large + 38 small) | [Bird 2003, G³ 4(3), 1027](https://doi.org/10.1029/2001GC000252) ([archive](https://webarchive.library.unt.edu/web/20121010044626/http://peterbird.name/publications/2003_PB2002/2003_PB2002.htm)) |
| Cumulative size distribution | N(≥A) ∝ A^(−μ), **μ = 0.25 ± 0.05**, for 0.002–1 sr | [Sornette & Pisarenko 2003, "Fractal plate tectonics"](https://arxiv.org/abs/cond-mat/0202320). Bird himself reads several sub-populations |

**On our mesh.**
- Areas per `plateId` in steradians. Fit the slope on plates in 0.002–1 sr; report count
  and the largest plate's share.
- With Draft cells (≈ 1.2 × 10⁴ km² ≈ 3 × 10⁻⁴ sr) we resolve plates down to ≈ 0.005 sr,
  so the full range is barely resolved. Test μ on plates ≥ 0.01 sr: target 0.15–0.40.
- Expect 10–25 plates at Earth size by default. Microplates in orogens are below our
  resolution.

## 6. Relief and roughness

**Power spectrum of topography.**
- E(k) ∝ k^(−β) with β ≈ 2: Vening Meinesz 1951, confirmed by Balmino and Bell.
- Over ETOPO-type data, **continents β = 2.09** and **oceans β = 1.63**.
- Universal-multifractal parameters: α = 1.79, C₁ = 0.12, H = 0.66 (continents).
- The spectrum is scaling over ≈ 2 decades, with a break near 50 km in their data.
- Source: [Gagnon, Lovejoy & Schertzer 2006, *Nonlin. Processes Geophys.* 13, 541–570](https://doi.org/10.5194/npg-13-541-2006).
- At planetary scale: S(k) ∝ k⁻² below ≈ 10,000 km, flattening at larger scales
  (Turcotte 1987; Balmino 1993; as cited there).

**Mesh-friendly estimator: second-order structure function** (no FFT on an unstructured
sphere needed).
- S₂(d) = ⟨(h(x) − h(y))²⟩ over cell pairs at great-circle distance d, binned at 1, 2, 4,
  8, 16 cell spacings.
- S₂ ∝ d^(ξ₂) with ξ₂ = β − 1. Earth target: **ξ₂ ≈ 1.1 on land** and **≈ 0.6 at sea**,
  over ≈ 100–1500 km.
- Sample pairs along k-ring BFS shells from a deterministic subset of seed cells, e.g.
  every 37th cell.
- The reference is computed in-test on ETOPO sampled to the mesh.
- This catches too-smooth noise (ξ₂ → 2) and too-white noise (ξ₂ → 0).

**Hypsometric integral of mountain belts / relief.**
- Local relief = max − min elevation in a 1-ring (Standard ≈ 55 km radius).
- Earth references to compute from ETOPO: the share of land with relief > 1 km; the
  99.9th percentile elevation, and its location in orogens.

**Slope distributions.** Slope is resolution-dependent (Earth's mean slope rises steeply
as the DEM is refined). So validate slopes **only on detail tiles**, against SRTM-derived
distributions at matched resolution. Do not validate slopes at 55 km.

## 7. Hydrology and lakes

**Hack's law.**
- L ∝ A^h, with **h ≈ 0.57–0.60** over most basin sizes. It tends toward 0.5 for very
  large basins and decreases slightly above ≈ 2 × 10⁴ km².
- Horton ratios link to it: h = ln R_L / ln R_A.
- Source: [Dodds & Rothman, "Unified view of scaling laws for river networks"](https://arxiv.org/abs/cond-mat/9808244).

**Horton ratios.**
- Bifurcation R_B ≈ 3–5, length R_L ≈ 1.5–3.5, area R_A ≈ 3–6.
- These are textbook-typical ranges, not from a single global study; see the review in
  [Tarboton 1996, J. Hydrol.](https://hydrology.usu.edu/dtarb/TarbotonFractalRiverNetworksJH96.pdf).

**On our mesh.**
- From `flowTo` and the drainage area, compute for each outlet basin with A ≥ 10⁵ km²
  (≥ ≈ 30 Standard cells) the main-stem length L, following the max-area upstream path.
- Fit log L vs log A across basins. Report h (target 0.50–0.65) and the Strahler-order
  R_B (target 3–5).
- Basin-size distribution: largest basin share of land (Amazon ≈ 6.1 × 10⁶ km² ≈ 4 % of
  land; standard value, not re-verified here). Number of basins > 10⁶ km² (Earth ≈ 20–25;
  compute in-test from a HydroBASINS-derived fixture, or label as indicative).

**Lake area fraction.**
- HydroLAKES: 1.42–1.43 × 10⁶ lakes ≥ 10 ha; natural lakes **2.67 × 10⁶ km² = 1.8 % of
  land**; reservoirs another 0.2 %
  ([Messager et al. 2016, *Nat. Commun.* 7, 13603](https://doi.org/10.1038/ncomms13603)).
- GLOWABO: ≈ 117 × 10⁶ lakes ≥ 0.002 km², ≈ 5 × 10⁶ km² = **3.7 % of non-glaciated land**
  ([Verpoorter et al. 2014, GRL 41, 6396](https://doi.org/10.1002/2014GL060641)).
- At 55 km only large lakes resolve. Use the **HydroLAKES 1.8 %** figure as the upper
  reference, with a 0.5–3 % band. SPEC §6.7 already targets 1–3 %.

## 8. Climate, biome and cryosphere shares

| Quantity | Earth | Source |
|---|---|---|
| Köppen A / B / C / D / E share of land | 19.0 / 30.2 / 13.4 / 24.6 / 12.8 % | [Peel, Finlayson & McMahon 2007, HESS 11, 1633–1644](https://doi.org/10.5194/hess-11-1633-2007). Already used in `earth_climate.rs` |
| Köppen at 1 km, 1980–2016 | Gridded map, same scheme, for recomputing shares at any mask | [Beck et al. 2018, *Sci. Data* 5, 180214](https://doi.org/10.1038/sdata.2018.214) (shares not re-quoted here) |
| Glaciated land | **≈ 10 % of land**, > 15 × 10⁶ km²; ≈ 32 % at the LGM | [NSIDC glacier facts](https://nsidc.org/learn/parts-cryosphere/ice-sheets/ice-sheet-quick-facts). Antarctica ≈ 85 %, Greenland ≈ 11 % of glacierized area ([USGS PP 1386-A](https://pubs.usgs.gov/pp/p1386a/pdf/notes/3-8glaciers_508.pdf)) |
| Drylands | 41.3 % of land: hyper-arid 6.6 %, arid 10.6 %, semi-arid 15.2 %, dry sub-humid 8.7 % | [Millennium Ecosystem Assessment ch. 22](https://millenniumassessment.org/documents/document.291.aspx.pdf); [UN summary](https://www.un.org/en/events/desertification_decade/whynow.shtml) |
| "Desert" (BW) share | Peel's B is 30.2 %, of which BW ≈ 14–18 % depending on mask. Hyper-arid + arid ≈ 17 % | as above |

**Biome shares:** compute them on the Earth fixture with our own classifier, then check that
generated worlds fall within bands around the fixture run. A literature table would need a
specific biome scheme (Olson/WWF, MODIS IGBP) mapped onto ours, which adds its own error.

**On our mesh.**
- Area-weighted shares of `koppen` major class over land.
- Ice fraction = land cells with ice thickness > 0. Earth 10 %, but this depends strongly
  on the world's pole configuration. Use a wide band of 0–25 % and flag only extremes.
- Dryland share via the aridity index P/PET < 0.65.

## 9. Sediment

GlobSed is a 5′ total-sediment-thickness grid for the oceans
([Straume et al. 2019, G³ 20, 1756–1772](https://doi.org/10.1029/2018GC008115)):
- its wider coverage raises the estimated total ocean sediment volume by **29.7 %** over
  earlier grids;
- thickness grows with crustal age and is strongly latitude- and margin-dependent. Thick
  wedges (> 5–10 km) sit on passive margins and deltas; thin cover (< 200 m) lies on young
  ridge flanks.

I did not verify a global mean-thickness number. The test should compute **sediment
thickness vs crust age** on the dataset and on our worlds, and compare the *shape*:
monotone increase with age, plus a margin excess.

**On our mesh.**
- Median `sediment_m` per 20 Myr ocean-age bin.
- Ratio of the passive-margin median (ocean cells within 300 km of continental crust) to
  the abyssal median. Earth's ratio is large (≫ 3); compute the exact figure from GlobSed
  offline and hard-code it with a citation.

---

## 10. Gaps in our sim (relative to these statistics)

1. **Nothing checks world shape.** The only automated realism test is climate on Earth
   topography. Generated worlds are judged visually.
2. **No continental-area bookkeeping.** SPEC §6.2 has overlaps where "the other is lost"
   and nearest-neighbour resampling, but no conserved-quantity monitor. The spaghetti bug
   needs `continental_area(t)` and `median_dist_to_coast(t)` series to diagnose.
3. **Seafloor age is shaped by a hard rule** ("> 180 Myr preferentially subducted"). The
   histogram may be triangular for the wrong reason. Test both the mean (≈ 64 Myr) and the
   shape.
4. **Plate-size statistics** are untested. Rifting rules could produce too-uniform plates
   (μ too low) or one mega-plate.
5. **Relief spectra** are untested. Terrain noise "by tectonic context" (§6.4) may be too
   smooth or too white at Standard; the structure function would show it.
6. **River-network scaling** (Hack/Horton) is untested, even though stochastic D-inf and
   Priority-Flood make it cheap to compute.

## 11. Candidate features

### F1. Earth-likeness scorecard test suite
- **What it is:** an ignored-by-default integration test (`tests/earthlike_scorecard.rs`)
  plus a CLI subcommand (`worldcore scorecard --seeds 8 --preset draft`). It computes the
  metrics below on generated worlds and on ETOPO1 sampled to the same mesh, scores each
  metric, and prints a table plus JSON.
- **Scientific basis:** the statistics in §§1–9 and their citations.
- **Improves:** *reliability* (catches regressions such as spaghettification
  automatically), *consistency* (the same yardstick across engine versions) and *realism*
  (puts numbers on gut checks).
- **Resolution:** Draft history mesh (metrics per history snapshot) and Standard finished
  map. Detail tiles only for slope and coastline D (optional).
- **Cost:**
  - Metrics are O(N) or O(N log N): components, Dijkstra, histograms.
  - On Standard (163,842 cells) all metrics together take < 0.3 s per world, with
    Dijkstra dominating at ≈ 50 ms.
  - The cost is world generation: 8 Draft seeds × (history < 15 s + Phase F at Draft) is
    about 2–3 min; 3 Standard seeds ≈ 3 min. Fine for a nightly/ignored test.
- **Determinism:**
  - Seeds fixed in the test.
  - Union-find and Dijkstra with index tiebreaks.
  - Sorted reductions; no HashMap iteration.
  - Golden JSON of metric values (rounded to 3 significant figures) can double as a
    determinism hash.
- **Validation metric:** itself. Plus a sanity test: **ETOPO sampled to the mesh must
  score ≥ 0.95** on its own scorecard.
- **Priority / effort:** **P1 / M**.

**Proposed metric set, references and tolerances.** Let x_E be the in-test ETOPO value
(literature value in brackets).

| # | Metric | Earth | "Good" band (score 1) | "Fail" edge (score 0) | Weight |
|---|---|---|---|---|---|
| M1 | W₁ distance, land hypsometric CDF | 0 | ≤ 150 m | ≥ 600 m | 2 |
| M2 | W₁ distance, ocean hypsometric CDF | 0 | ≤ 250 m | ≥ 1000 m | 1 |
| M3 | Land ≥ 1 km / ≥ 2 km / ≥ 3 km share | 25.8 / 10.6 / 4.9 % | ±40 % rel. | ±150 % rel. | 1 |
| M4 | Mean ocean depth | 3.69 km | 3.3–4.1 km | < 2.5 or > 4.8 km | 1 |
| M5 | Flooded continental crust / continental crust | ≈ 0.29 | 0.15–0.40 | < 0.05 or > 0.6 | 1 |
| M6 | Continental-area drift over the history | ≈ 0 | ≤ 5 %/Gyr | ≥ 20 %/Gyr | **3** |
| M7 | Median distance to coast (land) | 445 km | ≥ 330 km | ≤ 180 km | **3** |
| M8 | 90th pct distance to coast | 1218 km | ≥ 900 km | ≤ 450 km | 2 |
| M9 | Largest landmass share / top-3 share | 0.54 / 0.90 | 0.3–0.8 / 0.7–1.0 | < 0.15 / < 0.45 | 1 |
| M10 | N landmasses ≥ 10⁴ km² (at Earth ocean frac) | 43 | 15–90 | < 5 or > 200 | 1 |
| M11 | Korčák slope 10⁴–10⁶ km² | −0.49 | −0.35 to −0.7 | > −0.15 or < −1.1 | 1 |
| M12 | Seafloor mean age | 64 Myr | 50–80 Myr | < 30 or > 120 Myr | 1 |
| M13 | Seafloor age histogram RMS vs triangle | 0 | ≤ 0.25 | ≥ 0.6 | 1 |
| M14 | Plate-size exponent μ (plates ≥ 0.01 sr) | 0.25 | 0.15–0.40 | < 0.05 or > 0.7 | 1 |
| M15 | Structure-function exponent ξ₂, land / ocean | 1.1 / 0.6 | ±0.25 | ±0.7 | 1 |
| M16 | Hack exponent h | 0.57–0.60 | 0.50–0.65 | < 0.4 or > 0.8 | 1 |
| M17 | Bifurcation ratio R_B | 3–5 | 3–5 | < 2 or > 7 | 0.5 |
| M18 | Lake share of land | 1.8 % | 0.5–3 % | < 0.1 or > 8 % | 0.5 |
| M19 | Köppen major-class shares (L1 distance) | 0 | ≤ 15 pts | ≥ 45 pts | 1 (only for Earth-like orbit/CO₂ configs) |
| M20 | Mean continental crust thickness | 36–39 km | 33–42 km | < 28 or > 50 km | 1 |

**Scoring.** For each metric:
- s = 1 inside the good band;
- s falls linearly to 0 at the fail edge;
- s = 0 beyond the fail edge.

Report per-metric scores, the per-category mean (Hypsometry M1–M5, Continents M6–M11,
Oceans/plates M12–M14, Relief M15, Hydro M16–M18, Climate M19, Crust M20), and an
aggregate weighted **geometric mean** with s floored at 0.05, so one catastrophic failure
drags the total down. Aggregate across seeds with the **median** for each metric and also
the **worst seed**, so regressions in a single seed stay visible.

**Gates (CI).**
- Fail if any metric with weight ≥ 2 scores < 0.5 on the median seed.
- Fail if the aggregate drops by > 0.05 against the committed golden.
- **Long-history gate** for the spaghetti fix: M6–M8 evaluated at t = 1000, 2000 and
  3000 Myr on Draft for 4 seeds.

**Config-aware.** Metrics M1, M9–M11 and M19 are evaluated only for "Earth-like presets"
(ocean fraction 0.65–0.75, radius 1 R⊕). Other configs get the shape metrics (M6–M8,
M12–M16), which do not depend on sea level.

### F2. History metric time series ("continent health" trace)
- **What it is:** cheap per-snapshot metrics recorded during the history:
  - continental area;
  - median distance-to-coast of continental crust (not land: use crust cells, since sea
    level moves);
  - interior fraction;
  - number of continental fragments ≥ 10⁵ km².

  Exposed in the history scrubber as a sparkline, and in tests.
- **Basis:** §2 and §3.2.
- **Improves:** reliability and debugging of the long-run spaghetti problem. It shows
  *when* and *by which operator* area is lost (log Δarea per operator: overlap loss,
  resample loss, rift thinning to oceanic).
- **Resolution:** Draft, every 10 steps (20 Myr).
- **Cost:** Dijkstra on 40,962 cells ≈ 10 ms. Every 10 steps over 1500 steps adds < 2 s
  to a 3000 Myr run. Can be test-only.
- **Determinism:** pure function of state.
- **Validation:** continental area drift ≤ 5 %/Gyr; median crust distance-to-margin
  ≥ 300 km after 3 Gyr.
- **Priority / effort:** **P1 / S**.

### F3. Earth reference fixtures beyond ETOPO
- **What it is:** small, test-only fixtures (never shipped, like the ETOPO one):
  - seafloor age histogram (from the EarthByte 2020 grid);
  - sediment-vs-age curve (GlobSed);
  - crustal thickness histogram (CRUST1.0);
  - Hack/Horton statistics from HydroBASINS/HydroRIVERS.

  Store them as hard-coded tables with citations, not raw grids, where licences require
  attribution.
- **Improves:** realism (better targets) and consistency.
- **Cost:** negligible at runtime. A one-off offline extraction script.
- **Determinism:** static data.
- **Validation:** see the respective metrics.
- **Priority / effort:** **P2 / S–M**.

### F4. Detail-tile realism checks
- **What it is:** on detail patches (1 km / 250 m), check:
  - slope histogram vs SRTM-like targets by tectonic context;
  - coastline divider-D (1.15–1.3 on active or glaciated coasts);
  - drainage density;
  - structure-function exponent at short range (ξ₂ ≈ 1.1–1.3).
- **Improves:** realism of amplification.
- **Cost:** per patch, ms.
- **Priority / effort:** **P3 / M**.

## 12. Public datasets and licences (test fixtures only; never used for generation)

| Dataset | Content | Licence (as verified) |
|---|---|---|
| ETOPO1 (Amante & Eakins 2009) / ETOPO 2022 (15″, doi:10.25921/fd45-gt74) | Global relief | NOAA product, public domain (the repo fixture is already documented as such). I did not find explicit licence text for ETOPO 2022; check the NCEI page |
| GEBCO Grid | Global bathymetry + land, 15″ | [Public domain, free of charge; attribution required; do not imply GEBCO endorsement](https://www.gebco.net/data-products/gridded-bathymetry/terms-of-use) |
| CRUST1.0 | 1° crust model, 8 layers | Academic distribution from [UCSD](https://igppweb.ucsd.edu/~gabi/crust1.html); no explicit open licence found. Cite Laske et al. 2013 and use derived summary numbers only |
| HydroSHEDS v2 / HydroBASINS / HydroRIVERS / HydroLAKES | Rivers, basins, lakes | v2 core products [CC-BY 4.0](https://www.hydrosheds.org/products/hydrosheds-v2); v1 products under a HydroSHEDS licence agreement, free for commercial and non-commercial use ([terms](https://hydrosheds.org/terms-of-use)); some mirrors list v1 as CC BY-NC 3.0, so check the version |
| Peel et al. 2007 Köppen | Köppen map / shares | HESS open-access paper (CC BY); numbers cited |
| Beck et al. 2018 Köppen 1 km | Köppen maps | *Sci. Data* open access; data on figshare / gloh2o.org (CC BY 4.0 per Sci. Data policy; verify on download) |
| GlobSed (Straume 2019) | Ocean sediment thickness, 5′ | Distributed via NOAA/AWI/UTas; G³ article. Licence not verified; cite and use summary curves |
| EarthByte seafloor age (Seton 2020) | Ocean crust age, 6/2/1′ | EarthByte data generally [CC BY 3.0](https://www.earthbyte.org/a-global-dataset-of-present-day-oceanic-crustal-age-and-seafloor-spreading-parameters/); the 2020 paper page indicates CC BY 4.0; NOAA mirror of the 2008 grid lists CC0 |
| Bird 2003 PB2002 | Plate boundaries, 52 plates | Supplementary data of the G³ paper; cite |

SPEC §14 #5 says no third-party data is used in generation. All of the above stay
**test-only** (or are reduced to cited summary numbers in test code), as with the existing
ETOPO1 fixture.

## References

- Amante, C., Eakins, B. W. (2009). *ETOPO1 1 Arc-Minute Global Relief Model.* NOAA Tech. Memo. NESDIS NGDC-24.
- Becker, T. W. et al. (2009). Seafloor age distributions (preprint "bcbm08"). https://www-udc.ig.utexas.edu/external/becker/preprints/bcbm08.pdf
- Beck, H. E. et al. (2018). Present and future Köppen–Geiger climate classification maps at 1-km resolution. *Sci. Data* 5, 180214. https://doi.org/10.1038/sdata.2018.214
- Bird, P. (2003). An updated digital model of plate boundaries. *G³* 4(3), 1027. https://doi.org/10.1029/2001GC000252
- Charette, M. A., Smith, W. H. F. (2010). The volume of Earth's ocean. *Oceanography* 23(2), 112–114. https://tos.org/oceanography/article/the-volume-of-earths-ocean
- Christensen, N. I., Mooney, W. D. (1995). Seismic velocity structure and composition of the continental crust: a global view. *JGR* 100(B6), 9761–9788. https://doi.org/10.1029/95JB00259
- Cogley, J. G. (1984). Continental margins and the extent and number of the continents. *Rev. Geophys.* 22(2), 101–122. https://doi.org/10.1029/RG022i002p00101
- Dodds, P. S., Rothman, D. H. Unified view of scaling laws for river networks. arXiv:cond-mat/9808244. https://arxiv.org/abs/cond-mat/9808244
- Gagnon, J.-S., Lovejoy, S., Schertzer, D. (2006). Multifractal earth topography. *Nonlin. Processes Geophys.* 13, 541–570. https://doi.org/10.5194/npg-13-541-2006
- Imre, A. R. (2015). Modified Korčák analysis of landmass areas. *Arab. J. Geosci.* (title paraphrased). https://link.springer.com/article/10.1007/s12517-014-1481-0
- Laske, G., Masters, G., Ma, Z., Pasyanos, M. (2013). Update on CRUST1.0: a 1-degree global model of Earth's crust. EGU2013-2658. https://igppweb.ucsd.edu/~gabi/crust1.html
- Mandelbrot, B. (1967). How long is the coast of Britain? *Science* 156, 636–638. https://doi.org/10.1126/science.156.3775.636
- Messager, M. L. et al. (2016). Estimating the volume and age of water stored in global lakes using a geo-statistical approach. *Nat. Commun.* 7, 13603. https://doi.org/10.1038/ncomms13603
- Millennium Ecosystem Assessment (2005). Ch. 22, Dryland Systems. https://millenniumassessment.org/documents/document.291.aspx.pdf
- Oline, M. et al. Self-affine scaling of Earth's islands. arXiv:2512.16659 (preprint, 2025/2026).
- Parsons, B. (1982). Causes and consequences of the relation between area and age of the ocean floor. *JGR* 87(B1), 289–302.
- Parsons, B., Sclater, J. G. (1977). An analysis of the variation of ocean floor bathymetry and heat flow with age. *JGR* 82. https://topex.ucsd.edu/geodynamics/parsons_sclater77.pdf
- Peel, M. C., Finlayson, B. L., McMahon, T. A. (2007). Updated world map of the Köppen–Geiger climate classification. *HESS* 11, 1633–1644. https://doi.org/10.5194/hess-11-1633-2007
- Seton, M. et al. (2020). A global data set of present-day oceanic crustal age and seafloor spreading parameters. *G³* 21, e2020GC009214. https://doi.org/10.1029/2020GC009214
- Sornette, D., Pisarenko, V. (2003). Fractal plate tectonics. *GRL* 30(3). https://arxiv.org/abs/cond-mat/0202320
- Straume, E. O. et al. (2019). GlobSed: updated total sediment thickness in the world's oceans. *G³* 20, 1756–1772. https://doi.org/10.1029/2018GC008115
- Tarboton, D. G. (1996). Fractal river networks, Horton's laws and Tokunaga cyclicity. *J. Hydrol.* 187. https://hydrology.usu.edu/dtarb/TarbotonFractalRiverNetworksJH96.pdf
- Verpoorter, C., Kutser, T., Seekell, D. A., Tranvik, L. J. (2014). A global inventory of lakes based on high-resolution satellite imagery. *GRL* 41, 6396–6402. https://doi.org/10.1002/2014GL060641
