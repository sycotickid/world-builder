# Hydrology: validation statistics and realism ideas for Terracana

Status: research note (no code changed). Author: research subagent, 2026-12-19.
Scope: river-network statistics usable as validation targets (Hack, Horton, area
distributions, drainage density, sinuosity, meanders, hydraulic geometry), lakes,
endorheic basins, water balance (Budyko / Fu), runoff, groundwater and baseflow, wetlands,
floodplains, continental drainage asymmetry and divides. It ends with concrete ideas for
making rivers look and behave realistically at our resolutions (Standard ≈ 55 km mesh;
detail 4 km → 1 km → 250 m).

## 1. What the sim does today

Phase F hydrology (SPEC §6.7, `hydro/`):
- Priority-Flood depressions, judged by water balance: open lakes spill, endorheic lakes
  balance inflow against evaporation, and small remnants become playas. Each low of a closed
  basin has its own balance and spills into the next only when full. Outlets are breached
  unless the lake is structurally protected. The target is 1–3 % of land in lakes.
- Rivers use single-flow steepest descent. Wetness uses MFD.
- Runoff is P − ET from Thornthwaite PET with a soil bucket and snow pack (`hydro/water.rs`),
  accumulated into monthly discharge.
- Rivers are cells above a discharge threshold, with Strahler order and width ∝ Q^0.5. They
  are vectorised as one polyline per segment through mesh-cell centres, Chaikin-smoothed
  twice (`hydro/rivers.rs`).
- Karst losing streams, floodplains and wetlands come from slope, order and discharge
  variance (epoch). Meander belts and braided rivers are detected landforms.
- Detail cascade: steady-state stream power with stochastic D∞ routing, coarse trunk rivers
  injected across patch rims. Trunks follow the world network (`docs/design/detail-erosion.md`).
- Concurrent work: "rivers follow carved valleys".

## 2. Findings

### 2.1 Network scaling laws (validation targets)

| Statistic | Earth value | Source |
|---|---|---|
| Hack's law L = c·A^h | h = 0.57–0.60 for small to medium basins; tends to 0.5 for very large basins | Dodds & Rothman 1999 (compiling Hack 1957; Maritan et al. 1996; Rigon et al. 1996) |
| Drainage-area exceedance P(A > a) ∝ a^(1−τ) | τ = 1.43 ± 0.02, consistent with τ = 2 − h | Dodds & Rothman 1999 |
| Horton bifurcation ratio R_B | typical ≈ 4 (textbook range ≈ 3–5) | Dodds & Rothman 1999 |
| Horton length ratio R_L | typical ≈ 2 (range ≈ 1.5–3) | Dodds & Rothman 1999 |
| Network fractal dimension | ≈ 1.8 ± 0.1 (= ln R_B / ln R_L) | Dodds & Rothman 1999 |

Hack's exponent, basin elongation and fractal properties are linked (Rigon et al. 1996).
These statistics are invariant under coarse-graining over a wide range of scales, so they
are valid on a 55 km mesh for basins that span at least 3–4 Strahler orders.

### 2.2 Hydraulic geometry and planform

- **Downstream hydraulic geometry** (Leopold & Maddock 1953, averages): width w ∝ Q^0.5,
  depth d ∝ Q^0.4, velocity v ∝ Q^0.1 (the exponents sum to 1 by continuity). Exponents vary
  between rivers, especially for width.
- **Global check** (Frasson et al. 2019, every river wider than 90 m from 60° N to 56° S): a
  single width–discharge power law predicts width to within −35 % / +81 % over
  100–50,000 m³/s. Width also scales with catchment area and meander wavelength. Narrow
  rivers span a wider range of slope and sinuosity than wide ones. The authors present this
  as the first global-scale meander wavelength and sinuosity dataset, and the classical
  relations hold at global scale.
- **Meanders** (Leopold & Wolman 1957, 1960): radius of curvature / width = **2–3** (modal);
  wavelength ≈ **7–12 widths**, with the regression λ ≈ 11·W^1.01 (metres), i.e. ≈ 11 widths.
- **Sinuosity** is defined as centreline length over half a meander wavelength (Frasson
  dataset). Vegetation density raises meander sinuosity, and aridity complicates the trend
  (2024 global study, PMC10912106). Large lowland rivers keep or raise their sinuosity near
  the outlet (Nature Geoscience 2023).
- **River surface area:** ≈ 773,000 km², about 0.5 % of non-glaciated land, 44 % more than
  earlier estimates (Allen & Pavelsky 2018, GRWL).

### 2.3 Drainage density

US basins analysed from metre-scale DEMs show drainage density changing trend with mean
annual precipitation near ≈ 1000–1100 mm/yr. Above that, thicker soils and denser vegetation
lower drainage density. Density falls as vegetation cover rises, and no significant
lithology effect was found (Sangireddy et al. 2016). Our river threshold is a discharge
threshold, so drainage density rises monotonically with runoff. That is the non-humid half
of the observed curve.

### 2.4 Lakes

| Inventory | Minimum size | Count | Area | Share of land |
|---|---|---|---|---|
| HydroLAKES (Messager et al. 2016) | 10 ha | 1.42 M natural lakes (1.43 M incl. reservoirs) | 2.67 × 10⁶ km² | ≈ 2 % of ice-free land (my arithmetic, ÷ ≈ 134 M km²) |
| GLOWABO (Verpoorter et al. 2014) | 0.002 km² | ≈ 117 M | ≈ 5 × 10⁶ km² | 3.7 % of non-glaciated land |
| Downing et al. 2006 (Pareto extrapolation) | — | 304 M | 4.2 × 10⁶ km² | > 3 % (incl. impoundments 0.26 M km²) |

- Lake volume is ≈ 181,900 km³ (HydroLAKES). Mean and median residence times are 1834 and
  456 days.
- Size–frequency follows an approximate Pareto (power-law) distribution. Verpoorter et al.
  (2014) find fewer lakes but more total area than the Pareto extrapolation, and **large and
  intermediate lakes dominate total lake area**. Downing's small-lake dominance was an
  overestimate. This matters for us: at a 55 km mesh we resolve roughly the HydroLAKES tail
  above ~10³ km², and that tail carries a large share of lake area.
- Our target (1–3 % of land in open plus salt lakes) is consistent with the HydroLAKES-scale
  2 %. GLOWABO's 3.7 % includes millions of sub-km² ponds that only detail tiles could show.

### 2.5 Endorheic basins

The global endorheic system covers **about one fifth (≈ 20 %) of the continental surface**.
Most of it is in arid Central Asia, Sahara/Arabia, Australia, the Altiplano and the Great
Basin. It lost ≈ 106 Gt/yr of water storage over 2002–2016 (Wang et al. 2018). Endorheic
regions are a large part of Australasia, Asia and Africa, and leaving them out explains some
differences between continental discharge estimates (Syed et al. 2009).

**Nested lows.** Closed basins are rarely one bowl. The Great Basin (about 200,000 square
miles, draining internally) is made up of many small basins between ranges, each with its own
drain: Great Salt Lake, Pyramid Lake and the Humboldt Sink are three (NPS). Lows spill into one
another only when wet enough. In the Pleistocene the Owens River filled a chain, Owens → China →
Searles → Panamint → Death Valley, and the number of lakes in the chain and the size of the last
one followed the balance of runoff against the evaporation of all lakes above it; China and
Searles merged into one lake at high water. Whether Panamint overflowed into Death Valley after
about 135–150 ka is disputed. *Read as search summaries and abstracts only; the USGS, GSA and
Bacon et al. (2020) texts could not be opened.* The engine follows the same rule since 0.16.15
(SPEC §6.7), with the depression hierarchy of Barnes et al. (2020, 2021; abstracts only).

### 2.6 Water balance, runoff ratio and Budyko

- **Fu's equation** (Budyko framework):
  `ET/P = 1 + PET/P − [1 + (PET/P)^ω]^(1/ω)`. **ω = 2.6** reproduces Budyko's original curve.
  Forested catchments have higher ω (more ET) than grassland (Zhang et al. 2004, as cited by
  HESS papers using it). Runoff is Q = P − ET.
- **Global continental discharge** ≈ **37,288 ± 662 km³/yr**, which is 35 % of terrestrial
  precipitation, i.e. a **global runoff ratio ≈ 0.35** (Dai & Trenberth 2002). A GRACE-based
  estimate gives 30,354 ± 1212 km³/yr for 2003–05 (Syed et al. 2009).
- Seasonality: peak discharge to the Arctic, Pacific and global ocean comes in June, to the
  Atlantic in May, to the Indian Ocean in August. It is snow-dominated except for the Indian
  Ocean and Mediterranean (Dai & Trenberth 2002).

### 2.7 Groundwater and baseflow

- Groundwater in the upper 2 km of continental crust is ≈ 22.6 M km³. **Less than 6 %** of it
  is modern (< 50 yr). Modern groundwater is concentrated in tropical and mountain regions
  and scarcest in arid zones (Gleeson et al. 2016).
- The baseflow index (share of streamflow from slow storage) and recession constant are
  predicted best by mean annual PET, snow-water equivalent and the abundance of surface
  water bodies. Neural networks reach R² = 0.82 for BFI over 3394 catchments, and global
  maps exist (Beck et al. 2013). In practice, lake-rich, snowy, low-PET catchments have high
  BFI and flashy semi-arid ones low BFI.

### 2.8 Wetlands and floodplains

- Since 1700, about **3.4 M km² (2.9–3.8)** of inland wetland has been lost, ≈ 21 % of the
  1700 extent, mostly to cropland, concentrated in Europe, the USA and China (Fluet-Chouinard
  et al. 2023). By my arithmetic the pre-agricultural extent is ≈ 16 M km², about 12 % of
  ice-free land. That is the right target for an untouched world, which ours is before
  population.
- Floodplains: GFPLAIN250m (Nardi et al. 2019) maps geomorphic floodplains globally at 250 m
  from SRTM with a hydrogeomorphic (height-above-river versus discharge-scaled flow depth)
  method. The method transfers directly to our detail levels. I did not obtain its global
  area total.

### 2.9 Continental drainage asymmetry and divides

- The **Atlantic receives ≈ 55 %** of global freshwater discharge and the Indian Ocean ≈ 5 %
  (Syed et al. 2009). Long rivers drain toward passive margins (Amazon, Congo, Mississippi,
  Paraná), while active margins host the high topography and the main continental divides
  close to the coast. The Americas' divide separates Pacific from Atlantic/Arctic drainage.
- Divides migrate toward faster uplift, stronger rock and less rainfall. Escarpments along
  rifted margins keep their asymmetry for > 100 Myr and retreat inland. Measured divide
  migration is 0.001–10 mm/yr, mean ≈ 0.6 mm/yr (He et al. 2024). Mountain asymmetry
  increases with convergence velocity, and climate can amplify or counteract it (He et al.
  2024).

## 3. Gaps in our sim

1. **No network-statistics validation.** Nothing checks Hack's h, τ, R_B, R_L, river area,
   lake size distribution, endorheic share, runoff ratio or the passive-margin discharge
   share.
2. **Rivers are mesh-centre polylines with 2× Chaikin.** At Standard, a river is a chain of
   55 km straight-ish segments: no meanders or sub-grid sinuosity, and gentle 120° turns set
   by the hexagonal Voronoi geometry. Frasson et al. and Leopold & Wolman give exactly the
   statistics (λ ≈ 11 W, R_c ≈ 2–3 W, sinuosity vs slope/width) needed to synthesise
   plausible sub-grid planforms.
3. **Width ∝ Q^0.5 has no calibrated coefficient or depth.** There is no d ∝ Q^0.4 field
   that rendering or the population and navigation layers could use.
4. **Thornthwaite PET plus bucket** is known to overestimate PET in warm climates and is not
   anchored to Budyko. There is no check that the land-mean runoff ratio is ≈ 0.35 or that
   catchments plot on a Fu curve with ω ≈ 2–3.
5. **Wetlands/floodplains are rule-based** (slope, order, variance) rather than derived from
   height above the nearest drainage and water-table position. There is no extent target
   (≈ 12 % of ice-free land, pre-agriculture).
6. **No baseflow / groundwater store.** Monthly discharge goes straight from monthly runoff,
   so semi-arid rivers may be too steady or too flashy, and lake-rich basins are not damped.
   Karst losing streams have no aquifer between sink and spring.
7. **Endorheic fraction unvalidated** (Earth ≈ 20 %). The lakes target (1–3 %) is checked,
   but closed-basin area is not.
8. **Drainage asymmetry is emergent but unchecked.** The divide should sit near active
   margins, with ≳ 50 % of discharge reaching the ocean bordered mostly by passive margins
   (where the plate geometry is Earth-like).

## 4. Candidate features

### HY-1. River-network realism report (validation suite)
- **What:** A `realism` test/report computing on Standard: Hack h (regress main-stream length
  vs area over all junctions with A > 10 cells), τ from the junction-area distribution,
  R_B and R_L from Strahler orders, river surface area share (width × length), lake area
  share and the slope of the lake size–frequency distribution, endorheic area share, land
  runoff ratio, share of discharge to passive-margin coasts, and mean distance of the main
  divide from the nearest active margin vs passive margin.
- **Scientific basis:** Dodds & Rothman 1999; Rigon et al. 1996; Allen & Pavelsky 2018;
  Messager et al. 2016; Verpoorter et al. 2014; Wang et al. 2018; Dai & Trenberth 2002;
  Syed et al. 2009.
- **Improves:** reliability (catches regressions in climate, erosion and hydrology at once)
  and consistency across seeds.
- **Modelling:** Standard, post-hydrology. Draft as a smoke test.
- **Cost:** O(n), ≪ 0.1 s.
- **Determinism:** pure function of the world.
- **Validation targets:** h 0.5–0.6; τ 1.40–1.47; R_B 3–5; R_L 1.5–3; rivers ≈ 0.3–0.8 % of
  land at the threshold used; lakes 1.5–3 % with power-law exceedance; endorheic 10–25 %;
  runoff ratio 0.30–0.40; ≥ 50 % of discharge to passive-margin coasts on Earth-like seeds.
- **Priority / effort:** **P1 / S**.

### HY-2. Sub-grid meander synthesis for river rendering and export
- **What:** When vectorising (`hydro/rivers.rs`) and in detail tiles, replace Chaikin-only
  smoothing with deterministic sub-grid planforms:
  1. width W from hydraulic geometry (HY-3);
  2. a target sinuosity from channel slope and width (low slope plus large width gives 1.5–2.5,
     steep reaches ≈ 1.0–1.1), modulated by vegetation/aridity;
  3. a meander train with wavelength λ ≈ 11·W (jittered ±30 %) and amplitude set by the
     sinuosity, with bend radius ≥ 2–3 W, confined to the valley/floodplain width so meanders
     stay inside carved valleys;
  4. phase seeded by a hash of the global segment ID.
  Option: a cheap curvature-driven migration (Howard–Knutson-style kinematics) for a few
  hundred iterations in detail tiles to produce cutoffs and oxbows feeding the existing
  `MeanderBelt` landform.
- **Scientific basis:** Leopold & Wolman 1957/1960 (λ ≈ 7–12 W, λ ≈ 11 W^1.01; R_c/W 2–3);
  Frasson et al. 2019 (global width–wavelength–sinuosity relations).
- **Improves:** realism. This is the single biggest visual gain for rivers at zoom.
- **Modelling:** vector output at any zoom. Amplitude scales with W, so meanders appear only
  where λ exceeds the render pixel size. Detail 1 km–250 m resolves λ for rivers wider than
  ≈ 25–100 m.
- **Cost:** O(total river length / λ) vertices. A few MB extra for export, and render cost
  only for visible tiles.
- **Determinism:** hash-seeded phases per global segment ID. Identical across tiles and
  requests.
- **Validation:** λ/W median ≈ 10–12; R_c/W mode 2–3; sinuosity distribution wider for narrow
  rivers than wide (Frasson).
- **Priority / effort:** **P1 / M**.

### HY-3. Calibrated hydraulic geometry fields (width, depth, velocity)
- **What:** Store `w = a·Q^0.5`, `d = c·Q^0.4`, `v = k·Q^0.1` (a·c·k = 1) per river cell, with
  coefficients fit to GRWL/Frasson (width) and bankfull vs mean flow distinguished. Use
  these fields in rendering (line width), detail channel carving (cross-section), floodplain
  height-above-river thresholds (HY-5), navigability for population, and meander scale
  (HY-2).
- **Scientific basis:** Leopold & Maddock 1953; Frasson et al. 2019.
- **Improves:** consistency between rendering, detail carving and population. Realism.
- **Modelling:** Standard per cell. Detail inherits.
- **Cost:** 3 floats per river cell, or computed on demand.
- **Determinism:** fine.
- **Validation:** predicted width within −35 / +81 % of the Frasson regression; river area
  share ≈ 0.5 % of land.
- **Priority / effort:** **P2 / S**.

### HY-4. Budyko/Fu-anchored runoff
- **What:** Either replace Thornthwaite-plus-bucket annual runoff with Fu's equation
  (ω ≈ 2.6, raised for forest and lowered for sparse vegetation or flashy, seasonal
  rainfall), keeping the monthly bucket only to distribute runoff through the year, or keep
  the bucket and add a test that catchments plot near Fu curves. Also consider a better PET
  (e.g. Hargreaves or Priestley–Taylor from the EBM's net radiation, which is already
  available).
- **Scientific basis:** Fu 1981 / Zhang et al. 2004 (ω = 2.6); Dai & Trenberth 2002 (global
  runoff ratio 0.35).
- **Improves:** reliability and realism of discharge, lakes (endorheic balance), deserts and
  biomes. Connects to the climate refinement work.
- **Modelling:** Standard climate grid. Cheap.
- **Cost:** negligible.
- **Determinism:** libm-only power functions (`crate::math`).
- **Validation:** land runoff ratio 0.30–0.40; land-mean runoff ≈ 250–300 mm/yr on Earth-like
  seeds (≈ 37,000 km³ / ≈ 134 M km², my arithmetic); arid-belt runoff < 50 mm/yr.
- **Priority / effort:** **P1 / S**.

### HY-5. HAND-based floodplains and wetlands (height above nearest drainage)
- **What:** Compute height above nearest drainage (HAND) along the flow tree. A cell is
  floodplain if HAND < k·d_bankfull (k ≈ 2–3, d from HY-3) for its receiving river, as in
  GFPLAIN. A cell is wetland if it is floodplain or low-HAND, and P − PET or a shallow
  water-table proxy (high topographic wetness index from MFD, low slope) keeps it saturated.
  Calibrate total pre-agricultural wetland to ≈ 10–12 % of ice-free land.
- **Scientific basis:** Nardi et al. 2019 (GFPLAIN250m hydrogeomorphic method);
  Fluet-Chouinard et al. 2023 (3.4 M km², 21 % loss → ≈ 16 M km² baseline, my arithmetic).
- **Improves:** realism (wide floodplains on big gentle rivers, boreal peatland belts,
  tropical swamps) and consistency (population capacity already reads floodplains).
- **Modelling:** Standard (HAND at 55 km is coarse but meaningful for big rivers).
  Detail 1 km–250 m gives true floodplain outlines.
- **Cost:** O(n) per level.
- **Determinism:** fine.
- **Validation:** wetland share 8–14 % of ice-free land; floodplain share rising with river
  order; boreal and humid tropical wetland maxima.
- **Priority / effort:** **P2 / M**.

### HY-6. Two-store runoff routing (quick flow plus baseflow reservoir)
- **What:** Split monthly runoff into quick flow and recharge using a BFI-like factor driven
  by PET, snow and lake/wetland fraction. Recharge feeds a linear groundwater reservoir per
  cell or basin with recession constant κ, and its outflow joins the river. Karst losing
  streams feed that reservoir and re-emerge at springs downstream.
- **Scientific basis:** Beck et al. 2013 (BFI controls: PET, snow, surface water); Gleeson et
  al. 2016 (modern groundwater distribution).
- **Improves:** realism of discharge seasonality (dry-season flow, perennial vs ephemeral
  rivers) and consistency for karst and lakes.
- **Modelling:** Standard, monthly. 12-month spin-up loop.
- **Cost:** small. One float per cell, 12 × a few iterations.
- **Determinism:** fixed-order loop.
- **Validation:** semi-arid rivers ephemeral (zero-flow months) where runoff < ~50 mm;
  lake-rich boreal basins have the lowest seasonal amplitude.
- **Priority / effort:** **P3 / M**.

### HY-7. Endorheic-share and divide-placement checks (with tuning hooks)
- **What:** Report endorheic area share (target ≈ 20 %, range 10–25 % depending on aridity
  and continent size) and divide asymmetry (main divide distance to active vs passive
  coasts). If a seed is far off, the report explains why (too wet, or breaching too
  aggressive). Optionally tune outlet breaching for dry basins to keep closed basins closed.
- **Scientific basis:** Wang et al. 2018; Syed et al. 2009; He et al. 2024.
- **Improves:** consistency and realism (deserts with interior drainage, Great Basin and
  Altiplano analogues).
- **Modelling:** Standard. **Cost:** negligible. **Determinism:** fine.
- **Validation:** endorheic 10–25 %; ≥ 50 % of discharge to passive margins on Earth-like
  seeds.
- **Priority / effort:** **P2 / S**.

### HY-8. Detail-level lakes and ponds from a Pareto tail
- **What:** In detail tiles, keep the small closed depressions that the steady-state solver
  fills or breaches, where the climate allows (glacial scour beds, karst, low-relief humid
  terrain). Alternatively, sample sub-grid lakes from a Pareto size distribution conditioned
  on cell lake-propensity (glaciated, flat, wet), so lake counts per area match
  GLOWABO-scale statistics at 250 m.
- **Scientific basis:** Verpoorter et al. 2014; Downing et al. 2006; Messager et al. 2016.
- **Improves:** realism at zoom (Canadian Shield or Finland lake districts).
- **Modelling:** detail 1 km–250 m only. Standard keeps the 1–3 % big-lake target.
- **Cost:** small per patch.
- **Determinism:** hash of global grid cell.
- **Validation:** lake exceedance slope near the observed Pareto exponent; total lake share
  approaches 3–4 % only in lake-district regions.
- **Priority / effort:** **P3 / M**.

### HY-9. Drainage-reorganisation events for the Chronicle backdrop
- **What:** Reuse LE-5 (landscape-evolution.md): when history frames show a basin above N
  cells switching outlet (river capture, divide breach, drainage reversal by uplift or
  rifting), emit a dated geology event ("the ancestral X reversed to drain into the Y").
- **Scientific basis:** Willett et al. 2014; He et al. 2024.
- **Improves:** storytelling (user asked for geology/climate events in the chronicle).
- **Modelling:** Draft history frames. **Cost:** O(n) per frame.
- **Determinism:** fine.
- **Validation:** a handful (≈ 5–30) of major reorganisations per Gyr per continent;
  qualitative.
- **Priority / effort:** **P3 / S**.

## 5. Concrete notes for rivers at our resolutions

- **Standard (55 km):** Rivers are graph edges, so realism comes from network statistics
  (HY-1), a correct divide position and discharge (HY-4, HY-7), and smart vectorisation:
  - draw through the *lowest point of the shared Voronoi edge* (or the carved valley floor)
    rather than through cell centres;
  - give confluences realistic junction angles (narrower for steep tributaries, ≈ 45–70°
    typical);
  - add meanders by HY-2 only when λ ≈ 11 W is larger than the screen pixel.
- **Detail 4 km:** Main valleys and divides are decided here. Trunk widths of large rivers
  (≥ 1 km) become visible, so carve a channel of width W and depth d (HY-3) and a valley
  floor of a few W.
- **Detail 1 km / 250 m:** Meander belts with λ ≈ 11 W are resolvable for rivers wider than
  about 100 m (λ > 1 km) or 25 m at 250 m resolution. Floodplain width typically spans
  several meander amplitudes. Oxbows come from cutoffs in a kinematic migration run.
  Braided reaches where slope is high and banks weak (outwash, below glaciers).
  Distributary deltas at mouths with high sediment supply.
- **Seams:** meander phases and positions must be hashed on global segment or grid IDs (as
  the cascade already does for D∞), so neighbouring patches agree.

## 6. References (verified in this session unless noted)

- Allen, G.H., Pavelsky, T.M. (2018). Global extent of rivers and streams. *Science* 361, 585–588. https://doi.org/10.1126/science.aat0636
- Beck, H.E., van Dijk, A.I.J.M., Miralles, D.G., de Jeu, R.A.M., Bruijnzeel, L.A., McVicar, T.R., Schellekens, J. (2013). Global patterns in base flow index and recession based on streamflow observations from 3394 catchments. *Water Resour. Res.* 49, 7843–7863. https://doi.org/10.1002/2013WR013918
- Dai, A., Trenberth, K.E. (2002). Estimates of freshwater discharge from continents: latitudinal and seasonal variations. *J. Hydrometeorology* 3, 660–687. https://doi.org/10.1175/1525-7541(2002)003<0660:EOFDFC>2.0.CO;2
- Dodds, P.S., Rothman, D.H. (1999). Unified view of scaling laws for river networks. *Phys. Rev. E* 59, 4865–4877. https://arxiv.org/abs/cond-mat/9808244
- Downing, J.A., Prairie, Y.T., Cole, J.J., et al. (2006). The global abundance and size distribution of lakes, ponds, and impoundments. *Limnol. Oceanogr.* 51, 2388–2397. https://doi.org/10.4319/lo.2006.51.5.2388
- Fluet-Chouinard, E., Stocker, B.D., Zhang, Z., et al. (2023). Extensive global wetland loss over the past three centuries. *Nature* 614, 281–286. https://doi.org/10.1038/s41586-022-05572-6
- Frasson, R.P.M., Pavelsky, T.M., Fonstad, M.A., et al. (2019). Global relationships between river width, slope, catchment area, meander wavelength, sinuosity, and discharge. *Geophys. Res. Lett.* 46, 3252–3262. https://doi.org/10.1029/2019GL082027
- Bacon, S.N., et al. (2020). Late Pleistocene Owens Lake overflow (not opened, search summary only). https://eprints.whiterose.ac.uk/161025/
- Barnes, R., Callaghan, K.L., Wickert, A.D. (2021). Computing water flow through complex landscapes – Part 3: Fill–Spill–Merge: flow routing in depression hierarchies. *Earth Surface Dynamics* 9, 105–121 (abstract only). https://esurf.copernicus.org/articles/9/105/2021/
- Gleeson, T., Befus, K.M., Jasechko, S., Luijendijk, E., Cardenas, M.B. (2016). The global volume and distribution of modern groundwater. *Nature Geoscience* 9, 161–167. https://doi.org/10.1038/ngeo2590
- He, C., Braun, J., Tang, H., et al. (2024). Drainage divide migration and implications for climate and biodiversity. *Nature Reviews Earth & Environment* 5, 177–192. https://doi.org/10.1038/s43017-023-00511-z
- Leopold, L.B., Maddock, T. (1953). The hydraulic geometry of stream channels and some physiographic implications. USGS Prof. Paper 252. https://doi.org/10.3133/pp252
- Leopold, L.B., Wolman, M.G. (1957). River channel patterns: braided, meandering, and straight. USGS Prof. Paper 282-B. https://pubs.usgs.gov/publication/pp282B
- Leopold, L.B., Wolman, M.G. (1960). River meanders. *GSA Bulletin* 71, 769–793. https://pubs.usgs.gov/publication/70185557
- Messager, M.L., Lehner, B., Grill, G., Nedeva, I., Schmitt, O. (2016). Estimating the volume and age of water stored in global lakes using a geo-statistical approach. *Nature Communications* 7, 13603. https://doi.org/10.1038/ncomms13603
- Nardi, F., Annis, A., Di Baldassarre, G., Vivoni, E.R., Grimaldi, S. (2019). GFPLAIN250m, a global high-resolution dataset of Earth's floodplains. *Scientific Data* 6, 180309. https://doi.org/10.1038/sdata.2018.309
- National Park Service. The Great Basin (search summary only). https://nps.gov/grba/planyourvisit/the-great-basin.htm
- Rigon, R., Rodriguez-Iturbe, I., Maritan, A., Giacometti, A., Tarboton, D.G., Rinaldo, A. (1996). On Hack's law. *Water Resour. Res.* 32, 3367–3374. https://doi.org/10.1029/96WR02397
- Sangireddy, H., Carothers, R.A., Stark, C.P., Passalacqua, P. (2016). Controls of climate, topography, vegetation, and lithology on drainage density extracted from high resolution topography data. *J. Hydrology* (US basins). Record: https://pmc.ncbi.nlm.nih.gov/articles/PMC5216664
- Syed, T.H., Famiglietti, J.S., Chambers, D.P. (2009). GRACE-based estimates of terrestrial freshwater discharge from basin to continental scales. *J. Hydrometeorology* 10, 22–40. https://doi.org/10.1175/2008JHM993.1
- Verpoorter, C., Kutser, T., Seekell, D.A., Tranvik, L.J. (2014). A global inventory of lakes based on high-resolution satellite imagery. *Geophys. Res. Lett.* 41, 6396–6402. https://doi.org/10.1002/2014GL060641
- Wang, J., Song, C., Reager, J.T., et al. (2018). Recent global decline in endorheic basin water storages. *Nature Geoscience* 11, 926–932. https://doi.org/10.1038/s41561-018-0265-7
- Zhang, L., Hickel, K., Dawes, W.R., Chiew, F.H.S., Western, A.W., Potter, N.R. (2004). A rational function approach for estimating mean annual evapotranspiration. *Water Resour. Res.* 40, W02502 (ω = 2.6 ↔ Budyko; confirmed via citing HESS papers, original not opened). https://doi.org/10.1029/2003WR002710

Caveats: some author lists, page ranges and DOIs (Allen & Pavelsky, Fluet-Chouinard,
Gleeson pages, Zhang 2004, Dai & Trenberth DOI) come from standard citation knowledge, with
the paper confirmed via search records. Derived numbers marked "my arithmetic" are
back-of-envelope. Leopold & Maddock exponents are the commonly quoted averages (via Wohl
2004 review), not read from PP 252 itself.
