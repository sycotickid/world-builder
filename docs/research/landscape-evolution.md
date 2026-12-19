# Landscape evolution: calibration notes for Terracana

Status: research note (no code changed). Author: research subagent, 2026-12-19.
Scope: fluvial incision (stream power, steepness, knickpoints, χ, divide migration), hillslopes
(linear and nonlinear diffusion, threshold slopes, landsliding), relief–erosion scaling,
orogen decay, glacial erosion, coasts and shelves, sediment budgets and transport-limited
models, regolith/soil production, karst, and how LEMs are calibrated.

## 1. What the sim does today

Deep time (Draft mesh, ≈110 km, Δt = 2 Myr; `tectonics/surface.rs`, SPEC §6.2 step 8):
implicit stream power on a priority-flood stack with **n = 2** (`K_FLUVIAL = 0.05` in
mesh units per Myr per √(cell discharge) for a 1000 m reference drop), erodibility 0.2
(basement) to 1 (soft cover), hillslope diffusion `KAPPA = 0.006` (fraction of neighbour
difference per Myr), sediment routing to closed basins, a 0.2 m/km graded-plain rule and
shelves built to `SHELF_DEPTH = 80 m`, wave planation (`WAVE = 0.08` of height per Myr on
soft cover, 5× slower on basement), Airy isostasy with eroded rock **thinning the crust**,
strata with six lithologies, and karst dissolution. Finished map (Standard ≈55 km,
`hydro/erosion.rs`): FastScape with m = 0.5, n = 1, `K_F = 4e-8 yr⁻¹`, 2 Myr at strength 1
(max 6 Myr), `KD_PER_MYR = 0.01`, talus at tan 0.08, transport capacity
`KCAP·A·S`, glacial ×3 for warm-based ice, marine deposition on shelves < 300 m, deltas
where the mouth is < 80 m deep. Detail (4 km → 250 m, `detail/`): steady-state stream power
(n = 1) with a diffusive (linear-slope) zone above `A_crit` and a threshold gradient
`S_max = 0.45–0.85`, constrained to coarse relief via a Montgomery & Brandon-style σ₂₈ target.

Effective physical values of the mesh constants (my own arithmetic, κ_eff ≈ k·Δx²):
- History diffusion: 0.006 × (110 km)² per Myr ≈ **73 m²/yr**. Phase F: 0.01 × (55 km)² per Myr ≈ **30 m²/yr**.
  Field values for soil creep are **10⁻³–10⁻² m²/yr** (§2.4), so mesh diffusion is a
  4-order-of-magnitude sub-grid parameterisation of landsliding and unresolved valleys, not
  creep. With κ_eff = 73 m²/yr, a sinusoid of wavelength λ decays with e-folding time
  λ²/(4π²κ): ≈ 9 Myr at λ = 160 km, ≈ 87 Myr at λ = 500 km, ≈ 350 Myr at 1000 km.
- Phase F stream power: K = 4×10⁻⁸ yr⁻¹ (m = 0.5) is at the hard-rock end of field values,
  and with 2 Myr of run time it cuts only a few m/Myr on lowland trunks (A = 10⁴ km²,
  S = 10⁻³ → E ≈ 4 m/Myr). That matches the SPEC intent ("light" pass).

## 2. Findings

### 2.1 Stream power law (SPL) and its parameters

Detachment-limited SPL: `∂z/∂t = U − K·A^m·S^n`. Steady state gives `S = k_s·A^(−θ)` with
concavity θ = m/n and steepness `k_s = (U/K)^(1/n)` (Whipple & Tucker 1999; Kirby & Whipple 2012).

- **Concavity.** Reference θ_ref = 0.45 is the community standard for the normalised
  steepness index `k_sn` (Kirby & Whipple 2012; Lague 2014). Full-length bedrock channel
  concavities range 0.3–1.2, with low values (< 0.4) on short steep catchments
  (Whipple 2004). A global ¹⁰Be-based analysis (Harel, Mudd & Attal 2016) finds m/n close
  to 0.5 (a follow-up quotes 0.51 ± 0.14).
- **Slope exponent n.** Still the "fundamental unknown" (Whipple & Tucker 1999). Steady-state
  k_sn vs erosion data give E ∝ k_sn^φ with φ = 1/n mostly < 1, which implies **n ≈ 2 (m ≈ 1)**
  for most datasets. Knickpoint propagation is better matched by n ≈ 1. Lague (2014)
  reconciles both with a **threshold-stochastic** SPL, where discharge variability plus an
  entrainment threshold produce an *apparent* n > 1 at steady state, while steep, narrow
  knickzones behave locally like n ≈ 1. Harel et al. (2016) likewise find n = 1 questionable
  at the global scale, and no global K–precipitation correlation even though local studies
  show one.
- **Steepness range.** Observed k_sn spans only ≈ 20–600 m^0.9 (θ_ref = 0.45) across about
  three orders of magnitude of erosion rate (Whipple 2004; Lague 2014 Fig. 1), so the system
  is strongly damped. In active ranges 70–90 % of relief lies in the fluvial slope–area
  regime above a critical area A_cr ≈ 1 km² (Whipple 2004).
- **K values.** K depends on m and n (units m^(1−2m)·yr⁻¹ for n = 1). Field calibrations
  vary over several orders of magnitude with lithology (Stock & Montgomery 1999). For
  m = 0.5, n = 1, values of ~10⁻⁷ (strong crystalline) to ~10⁻⁴ yr⁻¹ (weak mudstone) are
  typical in LEM studies. *Uncertain:* I could not open Stock & Montgomery's table to confirm
  the exact bounds; treat the range as approximate and calibrate on k_sn and denudation
  targets, not on K directly.
- **Response time.** For n = 1, the response time is the travel time of a knickpoint from
  the outlet to the channel head, `τ = ∫ dx / (K·A(x)^m)`. It is fairly insensitive to
  basin size for typical basin geometries and depends on climate, rock strength and, for
  n ≠ 1, on the size of the perturbation (Whipple & Tucker 1999).

### 2.2 Knickpoints

- For n = 1 the SPL is an advection equation: knickpoints retreat at celerity `V = K·A^m`
  (Whipple & Tucker 1999; Lague 2014 eq. 10). Empirically `V = C·A^p` with p = 1.12
  (Waipaoa mudstones, Crosby & Whipple 2006) and p = 0.5–0.62 (Berlin & Anderson 2007).
  Retreat distance `R = d·A^β` with β from 0.34 (NE Tibet) to 1.26 (Scotland), as compiled
  in Lague 2014.
- Example: with K = 10⁻⁶ yr⁻¹ and A = 1000 km², V = 10⁻⁶ × (10⁹)^0.5 ≈ 3 cm/yr ≈ **30 km/Myr**.
  So a knickpoint crosses a Draft cell in ≈ 4 Myr and a Standard cell in ≈ 2 Myr. Transient
  waves are resolvable at Standard over the Phase F window, but are sub-step in history.

### 2.3 χ analysis, divide migration and river capture

- χ transform (Perron & Royden 2013): `χ = ∫_{x_b}^{x} (A_0/A(x'))^θ dx'`. A steady-state
  channel is a straight line in z–χ with slope `k_s/A_0^θ`, and tributaries are collinear
  with their trunk. Knickpoints and lithologic or tectonic contrasts show as kinks.
- Willett et al. (2014) map χ at channel heads on both sides of a divide: a χ contrast
  means disequilibrium, and the divide migrates toward the side with higher χ (lower
  erosion). They show reorganisation in Taiwan and the SE USA. Larger basins tend to absorb
  smaller ones.
- Divide migration rates on Earth range **0.001–10 mm/yr, averaging ≈ 0.6 mm/yr
  (≈ 0.6 km/Myr)** (He et al. 2024, Nature Rev. Earth Environ., compilation over 8 regions).
  Divides move toward faster uplift, horizontal advection, flatter topography, stronger rock,
  less rainfall and glacial mass. Rift-margin escarpments keep their asymmetry for
  **> 100 Myr** (e.g. the Blue Ridge escarpment, ≈ 200 Myr old and still moving), and
  advance by discrete captures (He et al. 2024).

### 2.4 Hillslopes: diffusion, nonlinear transport, threshold slopes, landslides

- Linear creep: `q_s = −D·∇z`, D ≈ **10⁻³–10⁻² m²/yr** (semi-arid scarps 10⁻³–10⁻²; humid
  N. California/Oregon ≈ 5×10⁻³; frost-dominated summit flats ≈ 1.7×10⁻²; Hurst et al. 2013:
  8.8 m²/kyr on granodiorite, 4.8 m²/kyr on metavolcanics).
- Nonlinear transport (Roering, Kirchner & Dietrich 1999): `q_s = K·S / (1 − (S/S_c)²)`.
  Oregon Coast Range long-term fit **K = 30 ± 15 cm²/yr (0.003 m²/yr), S_c = 1.25 ± 0.1**.
  Post-fire **K = 110 ± 35 cm²/yr, S_c = 1.03 ± 0.2** (Roering & Gerber 2005, where both
  fits are tabulated). Flux rises without bound as S → S_c, so mean hillslope gradient
  saturates and stops reflecting erosion rate; hilltop curvature records it instead.
- **Threshold hillslopes and landslides.** Global analysis at 1 km grid scale shows erosion
  rising roughly linearly with relief at low rates, and nonlinearly as mean slopes approach
  a threshold. In active ranges, erosion adjusts to uplift mainly through **landslide
  frequency rather than steepness** (Montgomery & Brandon 2002). In the Tsangpo Gorge,
  landslide erosion tracks stream power and exhumation and decouples from hillslope gradient
  above **≈ 30°** (Larsen & Montgomery 2012).

### 2.5 Orogen steady state and post-orogenic decay

- Detachment-limited SPL alone decays orogenic topography in only **1–10 Myr**. Airy
  rebound of a thick root lengthens this by ≤ 6×, transport-limited alluvial cover by 2–3×,
  and an erosion threshold (critical shear stress) by ≈ **20×** (Baldwin, Whipple & Tucker 2003).
  Thresholds plus weathering limits are what let relief persist > 100 Myr.
- Egholm, Knudsen & Sandiford (2013): two-way coupling of landsliding and river incision
  (sediment cover that shields the bed versus abrasive tools) stabilises erosion rates and
  can keep significant relief **several hundred Myr** after tectonics stops (Appalachians,
  Urals). Orogenic decay runs in two phases: short-wavelength relief goes in a few Myr,
  long-wavelength relief much more slowly.
- Implication for n: with n = 2, relief R obeys roughly dR/dt ∝ −R², so it decays
  hyperbolically (R ≈ R₀/(1 + t/τ)) with a long tail. With n = 1 it decays exponentially. The
  sim's n = 2 history choice therefore stands in for the threshold effect that Baldwin et
  al. show is needed. Keep it, but validate with decay targets (§4).

### 2.6 Glacial erosion

- Classic sliding law: `E = K_g·u_s^l`. Herman et al. (2015, Franz Josef Glacier) find
  **l ≈ 2** (erosion ∝ sliding speed squared, consistent with abrasion theory). A
  38-glacier compilation (Cook et al. 2020) confirms a significant positive E–u_s
  correlation but with up to **100×** scatter at a given u_s, and a much lower fitted
  exponent (reported ≈ 0.69 in one fit). The fastest erosion is on temperate, high-
  precipitation glaciers; latitude itself is insignificant.
- Glacial buzzsaw: where ranges reach the snowline, glacial and periglacial processes cap
  altitude, relief and hypsometry whatever the uplift rate (Brozović, Burbank & Meigs 1997,
  NW Himalaya). Maximum mountain height tracks snowline altitude worldwide. In a model,
  sliding erosion drives elevations into a window just below the ELA, and peaks rarely stand
  more than **≈ 1.5 km above the snowline** (Egholm et al. 2009; the 1.5 km figure is
  press-reported).
- Cooling since ≈ 6 Ma, and strongly since 2 Ma, accelerated mountain erosion, most in
  glaciated ranges (Herman et al. 2013).
- Fjords and troughs need sliding speed, which concentrates in topographic lows where ice
  converges. This gives overdeepening (fjords up to hundreds of metres below sea level) and
  hanging valleys (knickpoint p ≈ 0.8 for Alpine hanging valleys, Lague 2014).

### 2.7 Coasts and shelves

- Cliff retreat (GlobR2C2 database, Prémaillon et al. 2018): medians are **hard rock
  2.9 cm/yr** (n = 341), **medium ≈ 10 cm/yr** (n = 63), **weak 23 cm/yr** (n = 403, some
  > 10 m/yr), rising 2–3× per class. Marine forcing (wave energy flux, storms) shows **no
  clear effect**, apart from a weak tidal-range signal (1–3 m). Rock resistance dominates.
  Over a Myr, 3–23 cm/yr would be 30–230 km of retreat. On Earth, glacio-eustatic
  oscillations and widening platforms that dissipate waves keep long-term net retreat far
  smaller, so a height-based planation rule like the sim's is a defensible deep-time proxy.
- Shelf widths (Harris et al. 2014): **passive margins ≈ 88 km, active margins ≈ 31 km**.
  Secondary sources give the global mean width as ≈ 57–80 km, with extremes of 11 km
  (Mediterranean/Black Sea) and 778 km (Weddell Sea). The shelf break sits at ≈ 120–140 m,
  inherited from glacial lowstands (secondary sources). Modern shelf hypsometry peaks near
  −40 m.

### 2.8 Sediment budgets, deltas and passive-margin wedges

- Global pre-dam river sediment flux ≈ **20 Gt/yr** (Milliman & Syvitski 1992, 280 rivers).
  Yield scales with basin area and maximum elevation, and small mountainous rivers on active
  margins carry a disproportionate share. Humans increased upland erosion transport by
  2.3 ± 0.6 Gt/yr but cut coastal delivery by 1.4 ± 0.3 Gt/yr through reservoirs (Syvitski
  et al. 2005).
- Back-of-envelope (mine): 20 Gt/yr ÷ 2650 kg/m³ ≈ 7.5 km³/yr. Over the ≈ 10⁸ km² of
  exorheic land that is a mean mechanical denudation of ≈ **75 m/Myr**. Over 1 Gyr,
  7.5 × 10⁹ km³ is moved, which is about the volume of the entire continental crust
  (≈ 2 × 10⁸ km² × ≈ 35–40 km ≈ 7–8 × 10⁹ km³). **Erosion recycles the equivalent of a whole
  continent's crust per Gyr.** On Earth this mass returns as continental material through
  margin accretion, sedimentary wedges, and arc and sediment recycling. A model that removes
  eroded rock from continents but never returns it shrinks continents over billions of years.
  This bears directly on the "spaghetti" issue (§3).
- Neogene passive margins kept about a third of their sediment budget on the shelf-margin
  topset and bypassed about two thirds beyond the shelf edge (a dissertation-level estimate;
  low confidence).

### 2.9 Transport-limited vs detachment-limited; sediment-flux-dependent incision

- **ξ–q model** (Davy & Lague 2009): erosion and deposition fluxes are separate, and
  deposition = Q_s/(transport length ξ(q)), so streams need not sit at capacity. Small ξ
  gives transport-limited behaviour, large ξ detachment-limited. Implemented as Landlab
  `ErosionDeposition`.
- **Yuan et al. (2019)** extend the O(n) implicit FastScape solver (Braun & Willett 2013) to
  this formulation: `∂h/∂t = U − K·A^m·S^n + (G/A)·Q_s`, with a dimensionless deposition
  coefficient G (G = 0 is pure detachment-limited; G ~ 1 gives basins aggrading toward base
  level). The scheme is unconditionally stable for large Δt, so it fits our 2 Myr history
  step and 0.1 Myr Phase F step.
- **SPACE** (Shobe, Tucker & Barnhart 2017): sediment and bedrock erode together. Bedrock
  erosion is shielded by alluvium thickness H via `exp(−H/H*)`, and sediment is entrained
  with `1 − exp(−H/H*)`. Analytical steady states exist for slope, H and Q_s, and the model
  spans detachment-limited, transport-limited and mixed regimes.
- The FastScape scheme reaches the right steady state for any Δt, but transient accuracy
  depends on the time step (Landlab documentation).

### 2.10 Regolith and soil production

- Soil production function (Heimsath et al. 1997): `P = P₀·exp(−h/h*)`, from cosmogenic
  ¹⁰Be/²⁶Al under soils of different depth. Reported P₀ is ≈ **0.05–0.14 mm/yr
  (50–140 m/Myr)** in SE Australia, with decay constant 2–4 m⁻¹, so **h* ≈ 0.25–0.5 m**
  (values via the Wikipedia summary of Heimsath's papers; northern California values are
  higher). Some sites show a humped function with peak production under thin soil.
- Consequence: on soil-mantled hillslopes, weathering caps denudation at ≈ P₀. Where erosion
  is faster, bedrock is exposed and landslides dominate, which is the threshold regime of
  §2.4.

### 2.11 Karst

- Carbonate denudation rises roughly linearly with net precipitation (runoff) and dissolved
  Ca. A Kananaskis (Canadian Rockies) estimate gives **≈ 14 mm/kyr at 470 mm/yr precip**
  (arXiv:0909.1674). Cosmogenic studies (French Jura, 1200–1700 mm/yr) suggest precipitation
  control modulated by vegetation. Mechanical erosion may supply ≈ 50 % of total denudation
  in carbonate landscapes (ESurf 11, 247, 2023).
- Sim check: `K_DISSOLVE = 0.06 m/Myr per mm/yr runoff` gives 28 m/Myr if all 470 mm ran
  off, and ≈ 10–15 m/Myr at a realistic runoff ratio. That matches the Kananaskis figure, so
  the calibration is reasonable.

### 2.12 Calibrating LEMs

- Tucker & Hancock (2010) review LEMs as hypothesis-testing laboratories. Calibration
  targets in common use include k_sn–erosion relations, slope–area concavity, hilltop
  curvature (for D), denudation from cosmogenic nuclides and thermochronology, sediment
  yield, and response timescales.
- Braun & Willett (2013): O(n) implicit SPL. Yuan et al. (2019): implicit with deposition.
  Both are compatible with our determinism (sequential stack order, no iteration-order
  dependence).

## 3. Gaps in our sim

1. **Eroded continental rock is never returned to continental crust (spaghetti driver,
   high confidence it contributes).** In `tectonics/surface.rs`, erosion subtracts
   `from_rock` from the parcel's crust thickness (`*thick -= from_rock/1000`), but deposits
   only add to the advected `sed` layer of whichever parcel receives them, often ocean
   parcels on shelves and rises. Sediment never converts back into continental thickness,
   type or area. Wave planation adds to the loss. Per §2.8, Earth-like erosion moves about a
   continent's worth of crust per Gyr. Without a return path (sediment accreted as
   continental margin, metamorphosed wedges, arc recycling), margins thin toward
   `OCEAN_THICKNESS`, submerge, and over > 1 Gyr only thickened belts stay emergent. That
   produces stringy, filament-like land.
2. **n inconsistency in docs.** The module doc in `surface.rs` line 7 says `n = 1`, while the
   constant comment and SPEC say n = 2. Phase F and detail use n = 1. Field evidence
   supports apparent n ≈ 2 at steady state and n ≈ 1 for knickpoints (§2.1), so the split is
   defensible, but it should be documented as deliberate.
3. **Unphysical units.** `K_FLUVIAL` and `KAPPA` are in mesh units, so they change meaning
   with resolution (a planet-radius or mesh change rescales effective κ by Δx²). No test
   checks denudation rates, k_sn or decay timescales against Earth values.
4. **Shelf depths are inconsistent.** History fills shelves to 80 m, Phase F deposits on
   shelves < 300 m, and Earth's shelf break is at ≈ 120–140 m. There is no shelf-width
   validation against 88 km passive / 31 km active.
5. **Mesh diffusion is 10⁴× creep.** That is fine as a landslide/sub-grid closure, but it is
   linear and acts equally on gentle plains and steep ranges. Earth relief–erosion scaling
   is nonlinear, with threshold slopes (Montgomery & Brandon 2002; Roering 1999).
6. **No transport-limited dynamics in history.** Ad hoc rules (graded 0.2 m/km plains,
   spill-fill basins, shelf apron) stand in for sediment-flux physics. There are no
   alluvial cover or tools effects, which Baldwin 2003 and Egholm 2013 identify as key to
   long orogen lifespans.
7. **Glacial erosion is a constant 3× multiplier**, not sliding-based. There is no
   buzzsaw validation (peaks ≲ ELA + 1.5 km).
8. **No soil/regolith thickness field.** Biomes, population and the carbon-cycle weathering
   term lack a weathering-limited versus supply-limited distinction.
9. **No χ / divide-stability diagnostics.** There is no drainage-reorganisation record (river
   captures) for the chronicle's geology events, even though captures are well documented
   and their rates are known.

## 4. Candidate features

### LE-1. Sediment return to continental crust (crustal mass budget)
- **What:** Close the continental mass budget. Marine sediment deposited on or beside
  continental crust (shelf, rise, foreland, closed basins) accretes back into continental
  thickness after burial (e.g. sediment over ≈ 2–5 km thick compacts into crust; a share of
  each step's sediment converts with an e-folding time of ~50 Myr). On ocean crust adjacent
  to a continent (passive-margin wedge), the cell flips to continental type once thick
  enough. Sediment on subducting ocean crust is partly returned to the overriding plate's
  arc or accretionary wedge (and partly lost to the mantle) instead of vanishing. Track a
  global continental-crust volume metric.
- **Scientific basis:** Milliman & Syvitski 1992 (≈ 20 Gt/yr, ≈ 1 crust volume per Gyr by
  my arithmetic); passive-margin sediment partitioning (§2.8). Sediment budget physics:
  Yuan et al. 2019.
- **Improves:** consistency (mass conservation), reliability over long runs (> 1 Gyr), and
  realism (compact continents that keep area; wide passive-margin coastal plains).
- **Modelling:** History, Draft mesh, per step. Purely per-cell plus the existing routing
  graph.
- **Cost:** negligible (O(n) per step; one extra f32 per cell for buried sediment age, or
  reuse strata).
- **Determinism:** per-cell arithmetic, no new RNG.
- **Validation:** continental crust volume drift ≤ ±5 % per Gyr (with steady tectonics);
  continental area fraction within ±10 % of its start over 3 Gyr; passive shelf width mean
  ≈ 88 km and active ≈ 31 km.
- **Priority / effort:** **P1 / M**. Coordinate with the concurrent spaghetti fix.

### LE-2. Physical-unit calibration and Earth-number regression tests for history erosion
- **What:** Express `K_FLUVIAL`, `KAPPA` and `WAVE` in physical units, scaled internally by
  Δx and planet radius, and add a calibration test suite that runs 2–3 seeds and asserts:
  mean continental denudation 30–100 m/Myr; active orogens (uplift ≥ 0.5 mm/yr)
  0.3–3 mm/yr; old cratons 2–20 m/Myr; k_sn-equivalent (from mesh slope–area) spanning
  ≈ 20–600 m^0.9; relief decay of a ceased orogen to half in ≈ 30–100 Myr, still with
  ≥ 0.5–1 km of relief at 250–400 Myr (Appalachians, Urals).
- **Scientific basis:** Whipple 2004; Kirby & Whipple 2012; Lague 2014; Baldwin et al.
  2003; Egholm et al. 2013; Milliman & Syvitski 1992.
- **Improves:** reliability (resolution-independent behaviour) and consistency (Draft vs
  Standard vs custom radii).
- **Modelling:** History constants only. Tests run at Draft.
- **Cost:** none at runtime. Tests take ~10–30 s each.
- **Determinism:** unaffected.
- **Validation:** the numbers above.
- **Priority / effort:** **P1 / S–M**.

### LE-3. Threshold / nonlinear hillslope closure at mesh scale
- **What:** Replace linear mesh diffusion with a relief-dependent closure: low transport at
  gentle mesh slopes, rising steeply as cell-scale mean slope (inferred from sub-grid relief,
  e.g. the detail module's σ₂₈) nears a threshold, as in a Roering-style
  `q = κ·S/(1 − (S/S_c)²)` applied to *sub-grid* mean slope with S_c ≈ tan 30–40°. Plains
  stop being smoothed and steep ranges are landslide-limited.
- **Scientific basis:** Roering et al. 1999 (S_c = 1.25, K = 0.003 m²/yr); Montgomery &
  Brandon 2002; Larsen & Montgomery 2012 (≈ 30°).
- **Improves:** realism (old cratons keep subtle relief, active ranges saturate rather than
  grow without bound) and consistency with the detail solver's `S_max` (already
  0.45–0.85, within field S_c 0.5–1.25).
- **Modelling:** History and Phase F. Needs a per-cell sub-grid relief proxy (exists in
  detail inputs).
- **Cost:** O(n·deg) per step, about the same as now.
- **Determinism:** fine (fixed neighbour order).
- **Validation:** mean slope vs erosion saturates near 30°; cratonic plains below 0.1 m/km
  are not diffused flat; hilltop curvature in detail tiles ≈ −E/D.
- **Priority / effort:** **P2 / S**.

### LE-4. Sediment-flux-aware implicit erosion–deposition (Yuan 2019 "G" term)
- **What:** Replace the graded-plain and shelf-apron heuristics with the implicit
  erosion–deposition SPL (`+ G·Q_s/A`), optionally adding SPACE-style alluvial cover
  shielding bedrock.
- **Scientific basis:** Davy & Lague 2009; Yuan et al. 2019; Shobe et al. 2017; Baldwin
  et al. 2003 (cover lengthens decay 2–3×).
- **Improves:** realism (alluvial fans, foreland and intermontane basin fill, natural
  piedmonts, longer orogen lifespans) and consistency (one sediment law instead of four
  rules).
- **Modelling:** History (Draft, 2 Myr steps are fine thanks to unconditional stability)
  and Phase F (Standard).
- **Cost:** about 1.5–2× the current fluvial solve (one extra pass up the stack). Phase F
  adds perhaps 0.2–0.5 s on Standard.
- **Determinism:** stack order is already deterministic.
- **Validation:** fraction of land in depositional basins (Earth: foreland and intracratonic
  basins); global sediment delivery normalised to land area ≈ 15–20 Gt/yr-equivalent
  (≈ 75 m/Myr).
- **Priority / effort:** **P2 / M**.

### LE-5. χ-map and divide-migration diagnostics, with river-capture events
- **What:** After hydrology, compute χ (θ = 0.45) on the Standard network. Report Δχ across
  divides as a "divide instability" layer. In history, detect capture events (a parcel's
  outlet basin changing between steps for basins > N cells) and record them for the
  chronicle backdrop ("the upper X was captured by the Y").
- **Scientific basis:** Perron & Royden 2013; Willett et al. 2014; He et al. 2024 (rates
  0.001–10 mm/yr, mean 0.6).
- **Improves:** realism and storytelling (feeds Chronicle geology events), plus validation.
- **Modelling:** Standard (χ is O(n) along the stack). History capture detection on Draft
  is O(n) per frame.
- **Cost:** < 50 ms on Standard. Negligible per history frame.
- **Determinism:** fine.
- **Validation:** mean |Δχ| across major divides decreases with time since the last
  tectonic event. Escarpment divides migrate ≲ 1 km/Myr.
- **Priority / effort:** **P2 / S**.

### LE-6. Sliding-based glacial erosion and a buzzsaw check
- **What:** In Phase F, compute a crude shallow-ice sliding proxy (flux from ELA mass
  balance routed down the ice-surface gradient, u_s ∝ flux/thickness in troughs, zero where
  cold-based) and erode with `E = K_g·u_s^l`, l = 1–2. This replaces the ×3 multiplier.
  Valleys with converging ice overdeepen naturally into fjords and finger lakes.
- **Scientific basis:** Herman et al. 2015 (l ≈ 2); Cook et al. 2020 (scatter, weaker
  exponent); Brozović et al. 1997; Egholm et al. 2009; Herman et al. 2013.
- **Improves:** realism (trough and fjord placement emerges from ice flow, not
  temperature), consistency (peaks cap near ELA + 1.5 km).
- **Modelling:** Standard for the LGM sheets. Detail inherits via the cascade.
- **Cost:** O(n) per ice step. Perhaps 0.3 s on Standard.
- **Determinism:** fine.
- **Validation:** peaks above ELA + 1.5 km ≤ 1 % of glaciated ranges; fjord depths
  200–1000 m in previously ice-covered coasts; hypsometric peak just below ELA in glaciated
  ranges.
- **Priority / effort:** **P2 / M**.

### LE-7. Unified shelf / wave-base constants and shelf-width validation
- **What:** One shelf-break depth (≈ 120–140 m, or tied to the recent-epoch −120 m lowstand)
  used by history (`SHELF_DEPTH = 80`), Phase F (`SHELF = 300`) and deltas. Add shelf-width
  stats by margin type to the realism report.
- **Scientific basis:** Harris et al. 2014.
- **Improves:** consistency.
- **Modelling:** constants plus a metric.
- **Cost:** none.
- **Determinism:** n/a.
- **Validation:** passive ≈ 88 km, active ≈ 31 km mean shelf width; shelf break at
  120–140 m.
- **Priority / effort:** **P1 / S**.

### LE-8. Lithology-rated cliff retreat in Phase F/detail coasts
- **What:** At Standard and detail, express coastal retreat in m/yr by lithology (hard
  2.9 cm/yr, medium ≈ 10, weak 23) over the recent sea-level stand (≈ 6–7 kyr since the
  Holocene highstand, i.e. ≈ 0.2–1.5 km), cutting platforms and cliffs. Resistant headlands
  and soft bays emerge. Keep history's height-based planation.
- **Scientific basis:** Prémaillon et al. 2018.
- **Improves:** realism of coastlines at detail zoom (headland–bay alternation, sea cliffs
  emerging instead of being placed).
- **Modelling:** detail 1 km–250 m mainly. Standard cannot resolve km-scale retreat.
- **Cost:** small, per coastal detail cell.
- **Determinism:** fine.
- **Validation:** headland spacing and lithology correlation; cliff heights vs relief.
- **Priority / effort:** **P3 / S**.

### LE-9. Soil / regolith thickness field
- **What:** At Standard, compute steady-state soil thickness from
  `P₀·exp(−h/h*) = E` (E from the erosion pass): h = h*·ln(P₀/E), with P₀ scaled by
  temperature and runoff (≈ 50–140 m/Myr baseline, h* ≈ 0.4 m). Where E > P₀, the cell is
  bedrock or thin soil. Expose it to biomes, population capacity and carbon-cycle weathering
  (supply- vs kinetic-limited).
- **Scientific basis:** Heimsath et al. 1997.
- **Improves:** realism (soil depth map; rocky highlands vs deep tropical saprolite on
  cratons) and consistency between erosion and biomes/agriculture.
- **Modelling:** Standard (one pass). Detail can modulate by hillslope position.
- **Cost:** O(n), negligible.
- **Determinism:** fine.
- **Validation:** soil thicker than 1 m on low-relief humid cratons; bedrock exposure in
  ranges above ≈ 0.15 mm/yr erosion.
- **Priority / effort:** **P3 / S**.

### LE-10. Two-regime SPL documented and tested (n = 2 steady, n = 1 transient)
- **What:** Make the history (n = 2) vs Phase F/detail (n = 1) split explicit in SPEC and
  code docs (fix the `surface.rs` header). Optionally add a threshold term (Braun–Deal
  style) to Phase F so the light pass does not over-incise flat cratons.
- **Scientific basis:** Lague 2014 (threshold-stochastic SPL reconciles n ≈ 2 steady
  state with n ≈ 1 knickpoints); Whipple & Tucker 1999.
- **Improves:** consistency and code clarity.
- **Cost:** none. Doc fix plus optional threshold.
- **Validation:** knickpoint celerity at Standard ≈ C·A^p with p ≈ 0.5–1.1.
- **Priority / effort:** **P3 / S**.

## 5. References (verified in this session)

- Baldwin, J.A., Whipple, K.X., Tucker, G.E. (2003). Implications of the shear stress river incision model for the timescale of postorogenic decay of topography. *JGR Solid Earth* 108(B3). https://doi.org/10.1029/2001JB000550
- Braun, J., Willett, S.D. (2013). A very efficient O(n), implicit and parallel method to solve the stream power equation governing fluvial incision and landscape evolution. *Geomorphology* 180–181, 170–179. https://doi.org/10.1016/j.geomorph.2012.10.008
- Brozović, N., Burbank, D.W., Meigs, A.J. (1997). Climatic limits on landscape development in the northwestern Himalaya. *Science* 276, 571–574. https://doi.org/10.1126/science.276.5312.571
- Cook, S.J., Swift, D.A., Kirkbride, M.P., Knight, P.G., Waller, R.I. (2020). The empirical basis for modelling glacial erosion rates. *Nature Communications* 11, 759. https://doi.org/10.1038/s41467-020-14583-8
- Davy, P., Lague, D. (2009). Fluvial erosion/transport equation of landscape evolution models revisited. *JGR Earth Surface* 114, F03007. https://doi.org/10.1029/2008JF001146
- Egholm, D.L., Nielsen, S.B., Pedersen, V.K., Lesemann, J.-E. (2009). Glacial effects limiting mountain height. *Nature* 460, 884–887. https://doi.org/10.1038/nature08263
- Egholm, D.L., Knudsen, M.F., Sandiford, M. (2013). Lifespan of mountain ranges scaled by feedbacks between landsliding and erosion by rivers. *Nature* 498, 475–478. https://doi.org/10.1038/nature12218
- Harel, M.-A., Mudd, S.M., Attal, M. (2016). Global analysis of the stream power law parameters based on worldwide ¹⁰Be denudation rates. *Geomorphology* 268, 184–196. https://doi.org/10.1016/j.geomorph.2016.05.035
- Harris, P.T., Macmillan-Lawler, M., Rupp, J., Baker, E.K. (2014). Geomorphology of the oceans. *Marine Geology* 352, 4–24. https://doi.org/10.1016/j.margeo.2014.01.011
- He, C., Braun, J., Tang, H., Yuan, X., Acevedo-Trejos, E., Ott, R.F., Stucky de Quay, G. (2024). Drainage divide migration and implications for climate and biodiversity. *Nature Reviews Earth & Environment* 5, 177–192. https://doi.org/10.1038/s43017-023-00511-z
- Heimsath, A.M., Dietrich, W.E., Nishiizumi, K., Finkel, R.C. (1997). The soil production function and landscape equilibrium. *Nature* 388, 358–361. https://doi.org/10.1038/41056
- Herman, F., Seward, D., Valla, P.G., et al. (2013). Worldwide acceleration of mountain erosion under a cooling climate. *Nature* 504, 423–426. https://doi.org/10.1038/nature12877
- Herman, F., Beyssac, O., Brughelli, M., et al. (2015). Erosion by an Alpine glacier. *Science* 350, 193–195. https://doi.org/10.1126/science.aab2386
- Hurst, M.D., Mudd, S.M., Yoo, K., Attal, M., Walcott, R. (2013). Influence of lithology on hillslope morphology and response to tectonic forcing in the northern Sierra Nevada of California. *JGR Earth Surface* 118 (title from my recollection; the PDF record is at https://nora.nerc.ac.uk/id/eprint/512325/, and the D values were read via a search summary).
- Kirby, E., Whipple, K.X. (2012). Expression of active tectonics in erosional landscapes. *J. Structural Geology* 44, 54–75. https://doi.org/10.1016/j.jsg.2012.07.009
- Lague, D. (2014). The stream power river incision model: evidence, theory and beyond. *Earth Surf. Process. Landforms* 39, 38–61. https://doi.org/10.1002/esp.3462
- Larsen, I.J., Montgomery, D.R. (2012). Landslide erosion coupled to tectonics and river incision. *Nature Geoscience* 5, 468–473. https://doi.org/10.1038/ngeo1479
- Milliman, J.D., Syvitski, J.P.M. (1992). Geomorphic/tectonic control of sediment discharge to the ocean: the importance of small mountainous rivers. *J. Geology* 100, 525–544. https://doi.org/10.1086/629606
- Montgomery, D.R., Brandon, M.T. (2002). Topographic controls on erosion rates in tectonically active mountain ranges. *EPSL* 201, 481–489. https://doi.org/10.1016/S0012-821X(02)00725-2
- Perron, J.T., Royden, L. (2013). An integral approach to bedrock river profile analysis. *Earth Surf. Process. Landforms* 38, 570–576. https://doi.org/10.1002/esp.3302
- Prémaillon, M., Regard, V., Dewez, T.J.B., Auda, Y. (2018). GlobR2C2 (Global Recession Rates of Coastal Cliffs). *Earth Surf. Dynam.* 6, 651–668. https://doi.org/10.5194/esurf-6-651-2018
- Roering, J.J., Kirchner, J.W., Dietrich, W.E. (1999). Evidence for nonlinear, diffusive sediment transport on hillslopes and implications for landscape morphology. *Water Resour. Res.* 35, 853–870. https://doi.org/10.1029/1998WR900090
- Roering, J.J., Gerber, M. (2005). Fire and the evolution of steep, soil-mantled landscapes. *Geology* 33, 349–352 (source of the tabulated K, S_c values). https://doi.org/10.1130/G21260.1
- Shobe, C.M., Tucker, G.E., Barnhart, K.R. (2017). The SPACE 1.0 model. *Geosci. Model Dev.* 10, 4577–4604. https://doi.org/10.5194/gmd-10-4577-2017
- Stock, J.D., Montgomery, D.R. (1999). Geologic constraints on bedrock river incision using the stream power law. *JGR* 104, 4983–4993. https://doi.org/10.1029/98JB02139
- Syvitski, J.P.M., Vörösmarty, C.J., Kettner, A.J., Green, P. (2005). Impact of humans on the flux of terrestrial sediment to the global coastal ocean. *Science* 308, 376–380. https://doi.org/10.1126/science.1109454
- Tucker, G.E., Hancock, G.R. (2010). Modelling landscape evolution. *Earth Surf. Process. Landforms* 35, 28–50. https://doi.org/10.1002/esp.1952
- Whipple, K.X. (2004). Bedrock rivers and the geomorphology of active orogens. *Annu. Rev. Earth Planet. Sci.* 32, 151–185. https://doi.org/10.1146/annurev.earth.32.101802.120356
- Whipple, K.X., Tucker, G.E. (1999). Dynamics of the stream-power river incision model. *JGR* 104(B8), 17661–17674. https://doi.org/10.1029/1999JB900120
- Willett, S.D., McCoy, S.W., Perron, J.T., Goren, L., Chen, C.-Y. (2014). Dynamic reorganization of river basins. *Science* 343, 1248765. https://doi.org/10.1126/science.1248765
- Yuan, X.P., Braun, J., Guerit, L., Rouby, D., Cordonnier, G. (2019). A new efficient method to solve the stream power law model taking into account sediment deposition. *JGR Earth Surface* 124, 1346–1365. https://doi.org/10.1029/2018JF004867
- Karst rates: "Past annual variations of the karst denudation rates", arXiv:0909.1674 (Kananaskis estimate); Earth Surf. Dynam. 11, 247 (2023) (carbonate denudation vs runoff, mechanical share). https://arxiv.org/abs/0909.1674, https://esurf.copernicus.org/articles/11/247/2023/

Caveats on verification: DOIs for Herman 2013/2015, Kirby & Whipple 2012, Whipple 2004,
Roering & Gerber 2005, Syvitski 2005 and Stock & Montgomery page range come from my
knowledge of standard citations; the papers themselves were confirmed via search records.
The Hurst et al. values were read from a secondary summary. Numbers flagged "uncertain" or
"press-reported" above should be checked before being hard-coded.
