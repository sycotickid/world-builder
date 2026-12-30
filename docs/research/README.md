# Research: making Terracana's generation more consistent, reliable and realistic

Status: research only (Dec 2026). Nothing here is implemented yet. Implementation-ready design
notes and the priority order for the next batch (R8+R16, R9, R10, R11, R18, R19, R20, R21) are in
[next-batch.md](next-batch.md). Each entry below is a
candidate feature, ranked by value to the simulation divided by effort. Full findings,
equations, parameter values and references are in the topic files:

| File | Scope |
|---|---|
| [crust-and-cratons.md](crust-and-cratons.md) | Craton stability, continental buoyancy and area conservation, rifting mechanics, terranes, orogenic collapse, **numerical transport of continental crust (anti-spaghetti)** |
| [early-earth.md](early-earth.md) | Crust differentiation, continental growth curves, freeboard, ocean volume, faint young Sun, secular cooling, supercontinent period |
| [tectonics.md](tectonics.md) | Plate driving forces, speed limits, plate-size statistics, reorganisations, subduction initiation, rollback, supercontinent/Wilson cycle, true polar wander, plumes/LLSVPs, seafloor age distribution |
| [volcanism.md](volcanism.md) | Magma budgets by setting, arc position vs slab depth, LIP cadence, calderas, seamounts, hotspot tracks, volcanic CO₂ |
| [sea-level-and-isostasy.md](sea-level-and-isostasy.md) | Airy/Pratt, elastic thickness and flexure, GDH1 ocean depth, McKenzie stretching, dynamic topography, hypsometry, long-term eustasy, GIA |
| [climate-coupling.md](climate-coupling.md) | Weathering thermostat and carbon cycle, snowball, orographic rain (Smith–Barstad), monsoons, marine inversion, fixes for the known climate biases |
| [landscape-evolution.md](landscape-evolution.md) | Stream-power calibration, knickpoints, χ and divide migration, hillslope laws, orogen decay, glacial erosion, coasts, sediment budgets, regolith, karst |
| [hydrology.md](hydrology.md) | Hack/Horton statistics, hydraulic geometry, meanders, lakes, endorheic share, Budyko water balance, floodplains, groundwater |
| [validation-stats.md](validation-stats.md) | Earth reference statistics (several computed from the repo's ETOPO1 fixture) and an "Earth-likeness scorecard" test design |
| [procgen-literature.md](procgen-literature.md) | Cortial 2019, Cordonnier 2016/2017/2018, Schott 2023, Génevaux 2013, Galin 2019, Tzathas 2024, Tectonics.js, platec, gplates, FastScape/Landlab |

**How reliable the sources are.** The web-search quota shared by the research agents ran out
near the end, so a few figures and DOIs in the topic files are marked *(unverified)* or
"verify". Check those before hard-coding them. Numbers marked "computed from fixture" come from
`crates/worldcore/tests/fixtures/earth_etopo1_0p5deg.i16`; the script is in a scratchpad that
will not persist.

---

## Why continents spaghettify (what the code review found)

Several agents read `tectonics/sim.rs` (`advect`, `resample`, `regularize`, `rift_continent`)
and `tectonics/surface.rs`. These causes are reasoned from the code and have not been measured:

1. **Overlaps delete continental crust.** In a continent–continent overlap, the winning cell
   gains only `0.012·h·thick` of the losing cell (≈ 2.4 % per step). The rest is thrown away,
   and the global continental-area controller regrows the lost area in notches elsewhere, so
   the original shape is lost.
2. **Gaps leak continent into ocean.** Gaps also appear as one-cell rounding artefacts on
   transform and convergent boundaries. A continental gap cell with fewer than 3 continental
   neighbours, or ≤ 25 km thick, becomes ocean. Rifts break up at 25 km thickness, which is a
   stretching factor of only β ≈ 1.2–1.5; real margins break at β ≥ 3.
3. **Every resample bakes in nearest-neighbour rounding** (`RESAMPLE_EVERY = 5`, plus forced
   resamples whenever the plate set changes). The coastline random-walks by ≈ 3 cells RMS per
   Gyr. The clean-up rules are asymmetric: drowning cells with ≤ 1 continental neighbour and
   shards under 10 cells, against accreting only into deep notches. That asymmetry turns the
   noise into net loss and thin necks.
   *Since SPEC v0.4.40 parcels keep their true position through a resample, except beside plate
   boundaries* ([true-crust-positions.md](true-crust-positions.md)).
4. **Rifts are too frequent and ignore cratons.** Large continents rift about every
   55–220 Myr along fresh noise-perturbed great circles straight through their interiors,
   which is 5–9 cuts per Gyr, or 20–50 over 3 Gyr. On Earth, rifting happens mostly once per
   supercontinent cycle (400–600 Myr), along old sutures and around cratons. Cratons are inert
   apart from −0.3 km of thickness and lower erodibility, and no new cratons form.
5. **Erosion drains crust off the continents.** `surface.rs` (≈ l. 787) subtracts eroded rock
   from continental thickness. The sediment goes to an advected `sed` layer, often on ocean
   cells, and never becomes continental crust again. At Earth's ≈ 20 Gt/yr (≈ 7.5 km³/yr;
   [Milliman & Syvitski 1992](https://doi.org/10.1086/629606)), 1 Gyr of erosion moves about
   the whole volume of continental crust. Margins thin and sink, and only the thickened belts
   stay above sea level.
6. **Land can spaghettify even when the crust does not.** Sea level is solved for a fixed ocean
   fraction. If old interiors erode toward base level, only the linear orogens stay emergent.
   Measure compactness on both the crust mask and the land mask.

Prior art agrees on the cure. Cortial et al. 2019
([doi:10.1111/cgf.13614](https://doi.org/10.1111/cgf.13614)) never destroy continental crust:
a colliding terrane is detached whole and attached to the other plate once the plates overlap
by more than ≈ 300 km. They resample globally only every 10–60 steps, with barycentric
interpolation. Their demos run only ≈ 250 Myr. Tectonics.js hit our exact symptom ("missing
crust … crumpled continents") and fixed it with global fields, morphological clean-up of plate
masks, and crust created or destroyed only at plate boundaries
([v2 notes](https://davidson16807.github.io/tectonics.js/2017/09/16/version2.html)).

Suggested order for the spaghetti work: **R1 → R2 + R3 + R6 → R4 + R5 → re-measure → R22 if
shapes still drift.**

---

## Ranked candidates (top 21 in detail)

Resolutions: **H** = Draft history mesh (~110 km, 2 Myr steps), **F** = Standard finished mesh
(~55 km), **D** = detail cascade (4 km → 250 m). Effort: S < 1 week, M 1–3 weeks, L > 3 weeks.
Every item must stay a pure function of seed and state: counter-hash RNG, libm only, fixed
reduction order, ties broken by cell id. Any output change bumps `engineVersion` and the
goldens.

### R1. Continent-health metrics and a long-history gate — P1 / S
- **What:** a per-frame trace of the following, plus a test that runs 1, 2 and 3 Gyr histories
  on several seeds and checks drift:
  - continental crust area;
  - continental area lost or gained, by operator (overlap, gap, regularize, rift, erosion);
  - median and 90th-percentile distance to the coast, on both the crust mask and the land mask;
  - interior fraction (> 500 km from the coast);
  - fragment count, and the largest-landmass share.
- **Basis:** continental crust covers ≈ 41 % of the surface, including shelves
  ([Cogley 1984](https://doi.org/10.1029/RG022i002p00101)). Values computed from the ETOPO
  fixture: median distance to the coast is 445 km, the 90th percentile is 1218 km, and 54 % of
  land lies within 500 km of the coast. The largest landmass holds 54 % of land and the top
  three hold 90 %. See validation-stats.md §4 and crust-and-cratons.md F8.
- **Improves:** *reliability*. It turns "spaghetti" into a number, so every later fix can be
  measured.
- **Model:** H, computed every frame with a multi-source BFS from the coast (O(n)).
- **Cost:** < 1 ms per frame at Draft.
- **Determinism:** pure diagnostics, no effect on output.
- **Validation:** median distance to the coast ≥ 300 km at 3 Gyr. Continental area drift
  ≤ 2 % per Gyr apart from explicit growth or recycling.

### R2. Volume-conserving continental overlaps with terrane transfer — P1 / S–M
- **What:** in a continental overlap, the losing parcel's crust volume is added as thickening
  to the winner, instead of 2.4 % of it. Once penetration passes ≈ 200–300 km, the connected
  continental fragment of the subducting plate changes plate ownership (it is accreted). It is
  never deleted.
- **Basis:**
  - Cortial et al. 2019 collision and terrane operators.
  - Continental crust resists subduction: mean density ≈ 2830 kg/m³, mean thickness ≈ 41 km,
    against a mantle density of 3300 kg/m³.
  - Terrane accretion built much of the North American Cordillera.
  - See crust-and-cratons.md F1 and procgen-literature.md L1.
- **Improves:** *consistency* (crust volume is conserved) and *realism* (sutures, accreted
  terranes, compact shapes).
- **Model:** H. Fragments come from a connected-component pass over the overlap front. Thickness
  is capped at 80 km, and the excess goes to R6.
- **Cost:** O(boundary cells) per step, under 1 ms.
- **Determinism:** components are labelled in cell-id order, and the transfer happens on a
  fixed rule.
- **Validation:** overlap loss in R1 is ≈ 0. Suture count grows over time.

### R3. Divergence-checked gaps and conservative continental-fraction remap — P1 / S–M
- **What:**
  - A gap cell becomes new ocean only if the two plates really diverge there (positive relative
    velocity along the edge normal). Rounding gaps copy the majority of their neighbours.
  - Carry a continuous continental fraction `f_c ∈ [0,1]`. Remap it conservatively (by area
    overlap, or barycentrically) at each resample, then renormalise each plate's continental
    volume.
  - Resample less often and adaptively.
  - After each reset, run a close-then-open morphological clean-up of the continental mask that
    turns removed cells into thickening, so no volume is lost.
- **Basis:** Cortial 2019 (barycentric resampling every 10–60 steps); the Tectonics.js v2
  mask clean-up; mass-conserving semi-Lagrangian remapping. See crust-and-cratons.md F2/F6b and
  procgen-literature.md L2/L3.
- **Improves:** *reliability*. It removes the numerical diffusion and net loss that thin out
  coastlines.
- **Model:** H only. The finished map inherits clean masks.
- **Cost:** about one extra f32 field (+160 KB at Draft); remapping costs ≈ the current
  resample.
- **Determinism:** sums are reduced in a fixed order; morphology goes in cell-id order.
- **Validation:** R1 area drift and coastline roughness stay flat over 3 Gyr.

### R4. Craton-aware, supercontinent-gated rifting — P1 / M
- **What:**
  - Make cratons rigid: very high rift resistance and low erodibility.
  - Route rifts as least-cost paths (Dijkstra on a weakness field) through sutures, old
    orogens and mobile belts, around cratons.
  - Tie the rift hazard to assembly state: high after a supercontinent has formed and its
    interior has warmed (thermal blanketing), low otherwise.
  - Reject paths that leave fragments narrower than ≈ 400 km or smaller than 10⁶ km².
  - Break up only at stretching β ≈ 3–4, with some rifts failing (aulacogens).
  - Let new cratons stabilise over time.
- **Basis:**
  - Craton keels are 200–350 km thick and ≈ 1.5 % less dense than the mantle beneath
    ([Artemieva & Mooney 2001](https://doi.org/10.1029/2000JB900439)).
  - Cratons survive through high yield strength and weak mobile belts around them that absorb
    stress ([Lenardic et al. 2003](https://doi.org/10.1029/2002JB001859)).
  - Rifts reuse sutures ([Buiter & Torsvik 2014](https://doi.org/10.1016/j.gr.2013.06.007)).
  - Supercontinent cycle of ≈ 400–600 Myr
    ([Nance & Murphy 2013](https://doi.org/10.1016/j.gr.2012.12.026)).
  - See crust-and-cratons.md F3/F5, tectonics.md T1 and procgen-literature.md L4.
- **Improves:** *realism*: compact continents, Wilson cycles, rifted margins along old belts.
- **Model:** H. Least-cost paths run on the Draft graph, with one Dijkstra per rift event.
- **Cost:** ≈ 5 ms per rift event; there are only a few events per Gyr.
- **Determinism:** ties broken by cell id; the hazard draw is `rand(key, plate, step)`.
- **Validation:** 3–6 supercontinent assemblies per 3 Gyr, every 400–800 Myr. Rifts cross a
  craton in < 5 % of events.

### R5. Sediment return to continental crust — P1 / M
- **What:**
  - Deposited sediment on shelves and continental rises adds to continental thickness and
    continental fraction (passive-margin wedges accrete), instead of living only in an
    advected `sed` layer.
  - Sediment that reaches a trench is partly underplated or returned to the arc.
  - An explicit continental volume budget replaces the hidden area controller: arc addition
    ≈ 2.7 km³/yr against recycling ≈ 3.2 km³/yr, so net growth is about zero.
- **Basis:** Milliman & Syvitski 1992 sediment flux; the crustal growth and recycling budget in
  crust-and-cratons.md F7; landscape-evolution.md LE-1.
- **Improves:** *consistency* (closes the mass budget) and *realism* (margins prograde instead
  of drowning).
- **Model:** H, inside the existing sediment routing.
- **Cost:** negligible.
- **Determinism:** no new randomness.
- **Validation:** continental volume stays within ±5 % over 3 Gyr with growth off. Passive
  margins keep shelves 50–150 km wide.

### R6. Orogenic collapse (volume-conserving lateral spreading) — P1 / S
- **What:** crust thicker than ≈ 60 km spreads into its neighbours, conserving volume, with an
  e-folding time of tens of Myr. Thickening that reaches the 80 km cap is redistributed instead
  of clipped.
- **Basis:** [Dewey 1988](https://doi.org/10.1029/TC007i006p01123), extensional collapse of
  orogens. See crust-and-cratons.md F4.
- **Improves:** *consistency* (no volume clipped at the cap) and *realism* (broad plateaus,
  widened orogens, fatter continents).
- **Model:** H; a diffusion step on thickness above the threshold.
- **Cost:** under 1 ms per step.
- **Determinism:** fixed-order explicit stencil.
- **Validation:** no thickness clipping events. Plateau widths of 300–1000 km, like Tibet and
  the Altiplano.

### R7. Earth-likeness scorecard test suite — P1 / M
- **What:** about 20 metrics with good/fail bands and weights. They include:
  - hypsometry bands, with mean land and mean ocean height;
  - landmass Korčák slope and largest-landmass share;
  - distance to the coast;
  - seafloor age mean and maximum;
  - Hack exponent and Horton ratios;
  - lake and endorheic shares;
  - Köppen shares;
  - ice and desert fractions.

  Scores combine as a weighted geometric mean, and across seeds as the median plus the worst
  seed. The reference values are computed in-test from ETOPO sampled to the same mesh, and
  that ETOPO run must itself score ≥ 0.95.
- **Basis:**
  - ETOPO fixture: land 29.0 %, mean land +798 m, mean ocean −3686 m; land above 1, 2 and 3 km
    is 25.8, 10.6 and 4.9 %.
  - Köppen shares from [Peel et al. 2007](https://doi.org/10.5194/hess-11-1633-2007).
  - Lakes from HydroLAKES ([Messager 2016](https://doi.org/10.1038/ncomms13603)).
  - See validation-stats.md F1 and hydrology.md HY-1.
- **Improves:** *reliability*. Regressions show up in CI, and tuning becomes measurable.
- **Model:** runs on finished worlds (F); history metrics on H.
- **Cost:** ignored-by-default test, ≈ 15 s per seed at Standard.
- **Determinism:** pure.
- **Validation:** the suite is itself the validation metric.

### R8. Physically driven eustasy and GDH1 ocean depth — P1 / M
- **What:** conserve ocean water volume, calibrated once at t = 0 so the user's ocean fraction
  holds then. After that, sea level follows ocean-basin volume (ridge age distribution,
  sediment, plateaus, continental area) with hydro-isostatic loading, and the ±80 m clamp goes.
  Use the two-branch GDH1 depth–age curve with sediment-load correction.
- **Basis:**
  - [Müller et al. 2008](https://doi.org/10.1126/science.1151540): ridge-volume highstands of
    about 170 m in the Cretaceous.
  - [Stein & Stein 1992](https://doi.org/10.1038/359123a0), GDH1.
  - Our own estimate: mean ocean-floor age falling from 60 to 40 Myr raises sea level by
    ≈ 140 m.
  - See sea-level-and-isostasy.md F1/F2 and early-earth.md S3.
- **Improves:** *realism* (epeiric seas at assembly-driven lows of seafloor age, supercontinent
  lowstands) and *consistency* (sea level follows the tectonics).
- **Model:** H every step (a binary search on the hypsometry, as now); F uses the same curve.
- **Cost:** ≈ the current solve.
- **Determinism:** fixed-order area sums.
- **Validation:** sea-level range 0–250 m over a cycle. Present-day calibration reproduces the
  user's ocean fraction.
- **Note:** this is a user-facing behaviour change. Ocean fraction would become "ocean fraction
  at start", or an option.

### R9. Rescale dynamic topography and thermal blanketing — P1 / S
- **What:** ocean swells up to ±1 km; continental dynamic topography × 0.3–0.5;
  supercontinent blanketing ≤ 500 m (now up to 1.6 km and 800 m).
- **Basis:** [Hoggard et al. 2016](https://doi.org/10.1038/ngeo2709) observe residual
  topography of ±1 km at ~10³ km wavelength in the oceans. Molnar et al. 2015 argue for
  ≲ 100 m on continents. See sea-level-and-isostasy.md F5.
- **Improves:** *realism*: fewer unexplained continental bulges, more hypsometry from crust
  thickness.
- **Model:** H, constants only.
- **Cost:** none.
- **Determinism:** unchanged.
- **Validation:** hypsometry bands in R7.

### R10. Plate speed limits, slab pull ∝ √age, seafloor-age diagnostics — P1 / S
- **What:**
  - Cap plate speed by continental fraction: ≈ 20 cm/yr for oceanic plates, ≈ 10 cm/yr for
    plates more than 50 % continental (now 11 cm/yr for all).
  - Let slab pull grow with the √age of the subducting plate.
  - Track seafloor age-area statistics and production. Once the emergent age distribution is
    right, drop the forced "subduct > 180 Myr" rule.
- **Basis:**
  - [Zahirovic et al. 2015](https://doi.org/10.1016/j.epsl.2015.02.037) for the speed caps.
  - Forsyth & Uyeda 1975 and Conrad & Lithgow-Bertelloni 2002 for driving forces.
  - The triangular seafloor age-area distribution: mean 55–70 Myr, maximum 180–200 Myr,
    production ≈ 3 km²/yr.
  - See tectonics.md T3/T4.
- **Improves:** *realism* and *consistency*.
- **Model:** H.
- **Cost:** negligible.
- **Determinism:** unchanged.
- **Validation:** seafloor age mean and maximum, plate speed histogram.

### R11. Plume lifecycles and LIP cadence — P1 / S
- **What:**
  - Plumes are born throughout the run, ≈ 1 head (LIP) per 20–30 Myr, preferentially at the
    edges of two antipodal deep-mantle source zones.
  - Plumes have finite lives and a 20× spread in tail flux.
  - Today only plumes born at 30–370 Myr get a head, about 3–4 LIPs per run.
- **Basis:**
  - [Bryan & Ernst 2008](https://doi.org/10.1016/j.earscirev.2007.08.008) on the LIP record.
  - [Torsvik et al.](https://doi.org/10.1016/j.earscirev.2012.06.007) on plume generation zones
    at the edges of the large low-shear-velocity provinces (LLSVPs).
  - Hawaii's flux of 0.02–0.21 km³/yr.
  - See volcanism.md V1 and tectonics.md T6.
- **Improves:** *realism* in long runs: traps and plateaus of all ages, LIP pulses for the
  carbon cycle.
- **Model:** H.
- **Cost:** negligible.
- **Determinism:** birth draws `rand(key, "plume", step)`.
- **Validation:** LIP count ≈ duration / 25 Myr; tail flux spread ≈ 20×.

### R12. Fixes for the remaining Earth-climate biases — P1 / S–M (four sub-items)
Each sub-item lists the bias it targets in `docs/earth-validation.md`. Full parameter sets are
in climate-coupling.md §7.
- **C3 Marine-inversion cap** (Namib and Atacama too wet). An inversion-strength proxy combines
  cold upwind SST with subsidence; onshore lift above the inversion is suppressed, and a fog
  field is added.
- **C6 Mountains block transient-eddy moisture mixing** (India too dry). After Boos & Kuang's
  insulation argument ([2010](https://doi.org/10.1038/nature08707)), high terrain blocks the
  eddy mixing of dry extratropical air.
- **C9 Moisture-budget audit** (midlatitude land ≈ 1.8× too wet). The front and warm-advection
  terms draw on one shared ascent budget.
- **C5 Summer subtropical highs pinned over the eastern oceans** (SE China, SE USA and
  E Australia too dry). Adds Sverdrup ascent on poleward flow and a jet-anchored Meiyu-type
  rain band.
- **Improves:** *realism* of the finished worlds' climate.
- **Model:** F climate stage.
- **Cost:** ≤ 0.3 s at Standard.
- **Determinism:** no randomness.
- **Validation:** the `earth_climate` test, aiming for zonal P RMSE < 300 mm and Namib below
  150 mm.
- **R12b follow-up (polar climate):** interglacial-optimum survival of glacial ice sheets,
  Clausius–Clapeyron snowfall on raised ice, a sheet-size albedo share, an overturning that
  reaches polar-connected seas and adds poleward heat transport where no circumpolar channel
  blocks it, and a fog-desert gate to cold upwelling coasts. See `r12b-polar-climate.md`.
- **R12c follow-up (seasonal ocean mixed layer):** shallow summer and deep winter mixed
  layer with heat-conserving entrainment of a subsurface reservoir (reemergence), latent
  heat of seasonal sea ice, OLR recalibration. Earth Köppen E 17.0 → 15.1 %, C 8.8 →
  11.8 %, zonal T RMSE 1.66 → 1.26 K. See `r12c-seasonal-mixed-layer.md`. Still open: the
  Norwegian Sea and W European winters (an annual-mean heat deficit of the Nordic Seas, not
  a storage problem) and zonally asymmetric subtropical highs.

### R13. Steady-state carbon cycle (outgassing vs kinetic- and supply-limited weathering) — P1 / M
- **What:** solve CO₂ each history step, since the carbon cycle turns over in ≪ 2 Myr, so it
  can be in equilibrium each step.
  - **Outgassing:** from ridges, arcs, plumes and LIPs (from the magma flux) and collisions.
  - **Silicate weathering:** E = 63 kJ/mol activation energy, a runoff term, and the
    supply/kinetic limit of Maher & Chamberlain, with denudation supply taken from the
    history's erosion rate.
  - **Seafloor weathering.**
  - **Solve:** bisection on ln CO₂.
- **Basis:**
  - [Maher & Chamberlain 2014](https://doi.org/10.1126/science.1250770).
  - GEOCARB III constants (ACT = 0.09, RUN = 0.045).
  - Walker et al. 1981.
  - See climate-coupling.md C1 and volcanism.md V5.
- **Improves:** *consistency* (greenhouse/icehouse states follow tectonics) and *realism*
  (glaciations after orogenies and tropical assemblies).
- **Model:** H, using the existing cheap annual climate.
- **Cost:** ≈ 20 bisection iterations of a scalar function per step.
- **Determinism:** fixed iteration count.
- **Validation:** CO₂ 200–3000 ppm over Phanerozoic-like histories; icehouses coincide with
  high weathering.

### R14. Rivers-first detail tiles and sub-grid meanders — P1 / M
- **What:**
  - Detail patches inherit the Standard river graph and carve discharge-sized valleys along it
    first, then fill the relief with the steady-state stream-power solve.
  - Rendered rivers get meanders: wavelength ≈ 11 channel widths, bend radius 2–3 widths,
    sinuosity from slope and width. Meanders stay inside the carved valley floor, with phases
    hashed so they line up across patch seams.
- **Basis:** Génevaux et al. 2013; [Schott et al. 2023](https://doi.org/10.1145/3592787);
  Leopold & Wolman meander geometry. See procgen-literature.md L6 and hydrology.md HY-2.
- **Improves:** *consistency* between the coarse rivers and the detail relief ("rivers follow
  carved valleys") and *realism* at zoom.
- **Model:** D, plus vector tiles.
- **Cost:** ≈ +10 % per patch.
- **Determinism:** per-cell hashes of global grid ids.
- **Validation:** fraction of the coarse network lying within one detail cell of the carved
  thalweg ≥ 95 %; sinuosity distribution 1.0–2.5.

### R15. Runoff anchored to the Budyko/Fu curve — P1 / S
- **What:** compute annual evapotranspiration with Fu's equation, ω ≈ 2.6, from P and PET, and
  scale the monthly P − ET. Optionally take PET from net radiation instead of Thornthwaite.
- **Basis:** Fu 1981 and Zhang et al. 2004; land runoff ratio ≈ 0.35. See hydrology.md HY-4.
- **Improves:** *realism* of discharge, lakes and endorheic basins.
- **Model:** F hydrology.
- **Cost:** negligible.
- **Determinism:** pure.
- **Validation:** land runoff ratio 0.30–0.40; global river discharge ≈ 37–40 × 10³ km³/yr
  scaled to the land area.

### R16. One shelf-break depth and a shelf-width check — P1 / S
- **What:** one shelf-break constant of 120–140 m. Today the history uses 80 m, Phase F
  300 m and deltas 80 m. Add a shelf-width check: passive margins average ≈ 88 km, active
  margins ≈ 31 km.
- **Basis:** see landscape-evolution.md LE-7.
- **Improves:** *consistency* between the history and the finished map.
- **Model:** H and F.
- **Cost:** none.
- **Determinism:** unchanged.
- **Validation:** shelf share ≈ 6.6 % of ocean area (ETOPO fixture).

### R17. Planet age and secular cooling — P1 / S
- **What:**
  - A starting age plus a cooling mode (off / sluggish per Korenaga / conventional).
  - It drives mantle potential temperature, radiogenic heat (≈ 2.4× today's at 3 Ga), plate
    speed, plume strength and rift hazard over the run.
  - Optional continental-growth presets.
  - Default continental crust fraction 0.35 → 0.41.
- **Basis:** [Korenaga 2006](https://doi.org/10.1029/164GM03);
  [Herzberg, Condie & Korenaga 2010](https://doi.org/10.1016/j.epsl.2010.01.022); the
  Dhuime 2012 and Belousova 2010 growth curves. See early-earth.md S1/S2.
- **Improves:** *consistency* of long runs: tectonics no longer runs at constant intensity for
  3 Gyr.
- **Model:** H. Global scalars are a function of time.
- **Cost:** none.
- **Determinism:** pure function of time.
- **Validation:** plate speeds decline ≲ 2× over 3 Gyr.

### R18. Physical-unit calibration of history erosion — P1 / S–M
- **What:** state K, m, n and diffusivity in physical units with explicit mesh-scale
  corrections. Today's diffusivity of ≈ 73 m²/yr at Draft and 30 m²/yr at Standard is a
  sub-grid stand-in for landsliding whose meaning changes with spacing and radius. Add Earth
  checks: mean continental denudation 30–100 m/Myr, active orogens 0.3–3 mm/yr, and post-orogenic
  half-life 30–100 Myr with ≥ 0.5–1 km of relief at 250–400 Myr.
- **Basis:** [Lague 2014](https://doi.org/10.1002/esp.3462);
  [Roering et al. 1999](https://doi.org/10.1029/1998WR900090); Montgomery & Brandon 2002;
  Egholm 2013. See landscape-evolution.md LE-2/LE-3.
- **Improves:** *reliability* across planet radius and quality preset.
- **Model:** H and F.
- **Cost:** none.
- **Determinism:** unchanged.
- **Validation:** the denudation and decay numbers above.
- **Status:** implemented in PR #8 (engine 0.16.0); results in
  [r18-erosion-calibration-uplift-decay.md](r18-erosion-calibration-uplift-decay.md) §9. Its
  mass ledger found that tectonic thickening (≈ 8 km³/yr), not regrowth, is the largest
  continental crust flux. R23's split shows this is mostly flat-slab far-field shortening
  (5–9 km³/yr) and continental arcs (≈ 3 km³/yr); continental collisions add only 0.1–0.2 km³/yr.

### R19. Degree-1/degree-2 mantle mode for an emergent supercontinent cycle — P1 / M
- **What:** a slowly evolving low-order mantle flow pattern. One upwelling with a downwelling
  ring (degree 1) gathers continents. Assembly then produces an antipodal pair of upwellings
  (degree 2), which disperses them. Plate forces are biased toward the downwellings, so the
  successor supercontinent forms ≈ 90° from its predecessor (orthoversion).
- **Basis:** Zhong et al. 2007; Mitchell et al. 2012
  ([PubMed](https://pubmed.ncbi.nlm.nih.gov/22422979/)); Nance & Murphy. See tectonics.md T2.
- **Improves:** *realism*: supercontinents recur instead of continents drifting at random, and
  continents get re-gathered, which also counters fragmentation.
- **Model:** H, as a low-order spherical-harmonic field.
- **Cost:** negligible.
- **Determinism:** seeded phases.
- **Validation:** same as R4's assembly count and period.

### R20. Variable elastic-thickness flexure — P2 / L
- **What:** thin-plate flexure, D = E·Te³ / 12(1 − ν²), with a Te field: oceanic
  ≈ 3.5·√age km, continental 15–100 km, high on cratons, low on hot orogens. Solved every
  ≈ 5 steps. It replaces the fixed FLEX = 0.25 and the 85 % volcanic smoothing.
- **Basis:** Watts 2001; Burov & Diament. See sea-level-and-isostasy.md F3.
- **Improves:** *realism*: foreland basins, peripheral bulges, moats around volcanic islands.
- **Model:** H, with a CG solve on the mesh Laplacian squared.
- **Cost:** ≈ 20–50 ms per solve at Draft.
- **Determinism:** fixed iteration count and reduction order.
- **Validation:** foreland basin widths of 100–300 km.

### R21. McKenzie post-rift thermal subsidence — P2 / S–M
- **What:** record the stretching factor β on rifted crust, then subside it as
  S(t) ∝ (1 − e^(−t/τ)) with τ ≈ 60 Myr.
- **Basis:** [McKenzie 1978](https://doi.org/10.1016/0012-821X(78)90071-7). See
  sea-level-and-isostasy.md F4.
- **Improves:** *realism* of passive margins and sag basins.
- **Model:** H.
- **Cost:** one extra field.
- **Determinism:** pure.
- **Validation:** margin subsidence ≈ 2–4 km after 100 Myr.

### R22. Lagrangian continental markers — P2 / L
Marker-in-cell transport of continental crust, ≈ 80 k markers at ≈ 1–2 ms per step. This is the
fallback if R2, R3 and R6 do not stop shape drift. See crust-and-cratons.md F6.

### R24. Ocean-floor production that follows the plate motions — P1 / S
- **What:** gap crust keeps ageing until the next resample; gaps on transform or convergent
  boundaries (cell-scale rounding holes) are filled from neighbouring ocean floor, not
  made as new ridge crust.
- **Basis:** Parsons 1982; Rowley 2002; Cogné & Humler 2006. See r24-ridge-production.md.
- **Improves:** *realism* of seafloor age and production. C₀ goes from 7–8 to 3–4 km²/yr and
  equals the plates' net opening; mean age goes from ≈ 39 to ≈ 50 Myr.
- **Status:** `feature/r24-ridge-production`, engine 0.15.26.

### R25. Age-dependent subduction initiation — P1 / S
- **What:** old ocean floor (> 100 Myr) founders at weak zones (passive margins; fracture
  zones, fossil ridges and transforms with a ≥ 30 Myr age contrast), on plate
  boundaries, where nearly all starts reverse a running trench, and inside plates. The rate of starts grows with the length
  of such sites and the cube of the floor's excess age. Slab pull and arcs grow with the slab, a trench sinks one way along its
  length, and a plate cut in two becomes two plates.
- **Basis:** Stern 2004; Hall et al. 2003; Crameri et al. 2020; Scholl & von Huene 2009. See
  r25-subduction-initiation.md.
- **Improves:** *realism* of the oldest ocean floor. 99th-percentile age goes from 343 to 238 Myr
  (Earth ≈ 180) over 3 Gyr on 32 seeds not used in tuning.
- **Costs:** mean age 61 → 54 Myr (Earth 64), core share 0.016 lower at 2 Gyr, plates 13 → 25.
- **Follow-up after R28:** trenches consume the plate that sinks, not the older floor, and starts are calibrated again. Mean age 59 → 63 Myr, plate
  outlines smoother, less high ground (§8 of the note). What is still open is in `docs/handoff/r25-subduction-initiation.md`.
- **Second follow-up:** crust behind a trench shortens at a rate set by the motion of the trench (about half of it is taken up), to a thickness of at most 65 km, and the first continent that reaches an ocean trench blocks
  it for 4 Myr and turns it if continents then hold most of it. Land above 2 km 7 → 10–11 % of land (Earth 10.4), but more landmasses at 2 Gyr and a higher highest cell at 400 Myr than the limits allowed; with R9 the highest cell meets its limit, landmasses miss it at both ages, and compactness and speed miss theirs (§9 of the note).
- **Status:** `feature/r25-subduction-initiation` (PR #21), engine 0.16.16; follow-ups `feature/r25-trench-direction` (PR #42), engine 0.16.23, and `feature/r25-continent-jam` (PR #43), engine 0.16.26.

### R28. Continents gather again after a breakup — P1 / S
- **What:** while continents are dispersed, an imposed one-sided mantle flow of tuned strength drags them together; the slabs
  only choose its direction. Under a supercontinent it dies down. Replaces the gathering phase of R19. Colliding continents converge for 70 Myr before their plates weld.
- **Basis:** Gurnis 1988; McNamara & Zhong 2005; Zhong et al. 2007; Copley et al. 2010; van Hinsbergen et al. 2012. See
  r28-continent-regathering.md.
- **Improves:** *realism* of the supercontinent cycle. On 24 seeds used for nothing before, 21 worlds have
  a gathering that follows an earlier one within 2 Gyr (1 on master) and are gathered 17 % of the time. Continents are more compact and the oldest floor is younger.
- **Costs:** plates move 17 % faster (3.72 cm/yr, Earth ≈ 4), and shelf seas in finished worlds at 2 Gyr shrink from 4.5 to 3.3 % of the globe (Earth 4.7).
- **Note:** earlier figures for assemblies in R24, R25 and R30 also counted continents strung together by narrow necks.
- **Status:** `feature/r28-continent-regathering` (PR #24), engine 0.16.21.

---

## Further candidates (P2–P3)

| Id (topic file) | Candidate | P / effort |
|---|---|---|
| T5 (tectonics) | Reorganisations triggered by collision, ridge subduction or slab detachment instead of at random | P2 / S |
| T10 (tectonics) | New subduction after a collision jams a trench (polarity flip or outboard jump) | P2 / S–M |
| T7 (tectonics) | Trench rollback and back-arc basins | P2 / M–L |
| V2 (volcanism) | Arc–trench distance from slab dip (125–290 km); recalibrate arc output | P1 / S |
| V3 (volcanism) | Caldera clusters (calderas within a system 15–80 km apart) instead of a ≥ 350 km rule | P2 / S |
| V4 (volcanism) | Background seamount population (> 10⁵ seamounts taller than 1 km) | P2 / S |
| F9 (crust) | Craton formation over time (done in R30); rare craton destruction | P2 / S |
| F10 (crust) | Keep thick microcontinents; ridge jumps over plumes | P3 / M |
| F11 (crust) | Plateau and terrane docking: oceanic plateaus, ridges, arcs and microcontinents on the downgoing plate dock onto the overriding plate (Wrangellia, Caribbean plateau, Ontong Java at the Solomon arc) instead of subducting whole (follow-up to R30) | P2 / M |
| S5 (early-earth) | Supercontinent-cycle metric and a 3 Gyr test | P2 / S |
| S4 (early-earth) | Faint young Sun, L = L₀ / (1 + 0.4·τ/4.57 Gyr) | P3 / S |
| F7 (isostasy) | GIA-lite for the recent epoch (−130 m LGM, forebulge) | P3 / M |
| C4 (climate) | Sub-grid orographic forcing at Standard; Smith–Barstad FFT on detail patches | P2 / M |
| C7 (climate) | Winter highs placed by upwind land fetch; ocean heat applied before the sea-ice test (W Europe, Norwegian Sea) | P2 / S–M |
| C8 (climate) | Sublimation on dry high plateaus (spurious ice outside the big sheets) | P2 / S |
| C2 (climate) | Snowball state machine with cap carbonates | P3 / M |
| C10 (climate) | Paleoclimate validation suite (Pangea megamonsoon, Cretaceous gradient, Drake Passage) | P2 / M |
| LE-4 (landscape) | Implicit erosion with deposition (Yuan 2019, [doi](https://doi.org/10.1029/2018JF004867)) | P2 / M |
| LE-5 / HY-9 | χ maps, divide migration, river-capture events for the Chronicle | P2 / S |
| LE-6 (landscape) | Sliding-based glacial erosion plus a buzzsaw check | P2 / M |
| LE-8, LE-9 | Cliff retreat by rock type at detail zoom; regolith thickness field (Heimsath 1997) | P3 / S |
| HY-3, HY-5 | Hydraulic-geometry fields; floodplains and wetlands from height above nearest drainage (HAND) | P2 / S–M |
| HY-6, HY-8 | Baseflow/groundwater; small lakes from a Pareto size tail at detail zoom | P3 / M |
| L7 (procgen) | Closed-form stream-power elevation in one pass (Tzathas 2024) | P2 / M |
| L8, L9 (procgen) | Glacial landforms and dune fields in detail tiles | P2–P3 / M–L |
| L10–L13 (procgen) | Seafloor fabric, peak prominence, GPlates export, vegetation-modulated erodibility | P3 / S–M |
| F3, F4 (validation) | Test-only reference tables (seafloor age, GlobSed, CRUST1.0, HydroBASINS); detail-tile realism checks | P2–P3 / S–M |

## Licensing notes
- **Code:** fastscapelib is GPL-3, so do not link it; keep re-implementing from the papers.
  Landlab is MIT.
- **Datasets:** CRUST1.0 and GlobSed carry no explicit open licence. Use only cited summary
  numbers from them, and keep every external dataset test-only (SPEC §14 #5).
- **Learned terrain amplification (Guérin):** needs real DEM training data, which conflicts
  with SPEC §14 #5 unless it is trained on our own erosion output.
