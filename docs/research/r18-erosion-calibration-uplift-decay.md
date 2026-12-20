# R18: erosion calibration, long-run relief and uplift decay — design note

Status: implementation-ready design (Dec 2026). Branch `feature/r18-erosion-calibration`,
`ENGINE_VERSION` 0.15.18. Effort S–M. Base it on master **after** `wip/continent-fix` merges: it
edits the continental relaxation block the continent fix rewrote (idle-belt collapse,
`IDLE_BELT_FLOW_MYR = 80`). Never merge; the owner reviews.

## 1. Problem: land gets too high after ≈ 1 Gyr
R7 scorecard, long history (master 0.13.1, Standard):

| Metric | terraforge 2000 Myr | alpha 2000 Myr | Earth | 400 Myr (4 seeds) |
|---|---|---|---|---|
| Mean land elevation | 1202 m | 1259 m | 797 m | 657–733 m |
| Land ≥ 1 km | 47 % | 48 % | 26 % | 17–21 % |
| Mean elevation 150–500 km from coast | 1570 m | 1673 m | 746 m | 898–982 m |
| Land with neighbour relief > 1 km | 23 % | 28 % | 8 % | 10–14 % |

The continent fix (handoff, kepler 3000 Myr) lowers mean land from 1526 to 1088 m and mean
continental thickness from 46 to 40.3 km. That is still ≈ 1.0–1.1 km at 3 Gyr. Its handoff names
three candidates: sediment that never returns to crust (2.5–3 km on continents), margin
relaxation regrowing eroded crust, and belts thickening toward the 80 km cap.

## 2. Diagnosis from the code (to confirm with §3 Step 0)

### 2.1 The margin relaxation is a crust source
In the continental relaxation loop (`sim.rs`, the `match ct` after `coast_hops`; ≈ l. 800–830 on
the continent-fix branch), for `Continental`/`Craton` crust:
```text
if th < tgt − 2.0 || hops ≤ 5  → th += (tgt − th)·(1 − e^(−dt/18))     // both directions
else if th > tgt              → th −= (th − tgt)·(1 − e^(−dt/250))
else                          → th += (tgt − th)·(1 − e^(−dt/250))
```
`tgt = margin_target(hops)` is 30.8–36.9 km. Erosion in `surface.rs::step` thins crust
(`thick −= from_rock/1000`), and this loop then **regrows it within ≈ 18 Myr** wherever it falls
2 km below target, and everywhere within 5 hops of the coast. Eroded rock goes to sediment, so
every erosion cycle *adds* volume to the continents: the crust comes back and the sediment stays.
Nothing in the model plays this role on Earth; old continental surfaces stay low because the crust
that was eroded is gone.

### 2.2 Sediment lifts the surface twice as much per metre as the rock it came from
- `ROCK_LIFT = 0.15` (Airy, ρc/ρm = 0.85) and `SED_LIFT = 0.30` (ρs ≈ 2310 kg/m³).
- Erosion converts rock to sediment volume for volume (1 m of rock → 1 m of sediment). Moving 1 km
  of rock from a range into a continental basin lowers the range by 150 m and raises the basin by
  300 m: the mean continental surface goes **up** by ≈ 150 m per km moved.
- Physically, mass is conserved, not volume. Sediment grains are rock (≈ 2650 kg/m³); porosity
  decays with burial (Athy 1930; Sclater & Christie 1980, *JGR* 85:3711,
  [doi:10.1029/JB085iB07p03711](https://doi.org/10.1029/JB085iB07p03711): shale φ₀ = 0.63,
  λ = 1.96 km; sandstone φ₀ = 0.49, λ = 3.7 km). Buried, lithified sediment is crust in all but
  name.
- Over 2–3 Gyr, 2.5–3 km of sediment at 0.30/m is ≈ 750–900 m of lift on top of a crust already
  held at target thickness: this alone explains most of the ≈ 400 m excess in mean land height.

### 2.3 Expected sizes
A continental interior today: `isostasy(36.9 km) ≈ +685 m` + sediment (2.5 km × 0.30 ≈ +750 m) +
blanketing (≤ +800 m, R9) + swells. Earth's ice-free interiors average roughly 600–850 m.

## 3. Physics and calibration targets
- **Continental denudation.**
  - Global mean ≈ 30–100 m/Myr (Milliman & Syvitski 1992,
    [doi:10.1086/629606](https://doi.org/10.1086/629606), ≈ 20 Gt/yr sediment to the sea).
  - ¹⁰Be compilations: outcrops mean 12 m/Myr (median ≈ 5), drainage basins mean ≈ 218 m/Myr
    (median ≈ 54). Portenga & Bierman 2011, *GSA Today* 21(8):4,
    doi:10.1130/G111A.1 *(figures from memory; verify)*.
  - Cratons and shields 2–20 m/Myr; active orogens 0.3–3 mm/yr (Montgomery & Brandon 2002, *EPSL*
    201:481).
  - Denudation scales with relief: Ahnert 1970 (*AJS* 268:243) found it roughly linear in mean
    local relief; Montgomery & Brandon found it nonlinear, rising sharply as slopes near threshold.
- **Orogen decay.**
  - Detachment-limited stream power alone decays orogens in 1–10 Myr. Isostatic rebound lengthens
    that by ≤ 6×, and an erosion threshold by ≈ 20× (Baldwin, Whipple & Tucker 2003, *JGR* 108,
    doi:10.1029/2001JB000550).
  - Landslide–river coupling keeps relief for several hundred Myr (Egholm, Knudsen & Sandiford 2013,
    *Nature* 498:475, [doi:10.1038/nature12218](https://doi.org/10.1038/nature12218)).
  - Targets: post-orogenic half-life 30–100 Myr; ≥ 0.5–1 km of relief left at 250–400 Myr
    (Appalachians, Urals); old cratons near base level.
- **Stream-power exponents.** Steady-state data favour n ≈ 2 with m/n ≈ 0.5, i.e. m ≈ 1 (Harel,
  Mudd & Attal 2016, *Geomorphology* 268:184; Lague 2014, *ESPL* 39:38). The history uses n = 2
  with m = 0.5 (m/n = 0.25, outside the observed 0.35–0.6). Note it; changing m is optional
  (§4 Step 4).
- **Sediment on continents.** Roughly two-thirds of the land surface exposes sedimentary rock and
  about a quarter crystalline basement (Hartmann & Moosdorf 2012, GLiM, *G³* 13 *(shares to
  verify)*). Shields expose basement over large areas. Target: mean continental sediment ≤ 1.5 km
  and ≥ 15 % of continental area with < 100 m of cover at 2 Gyr.

## 4. Design

### Step 0 — budget ledger (diagnostic; commit 1, no output change)
Per sampled frame, added to the R7 `HistoryTrace` and printed by `examples/longrun.rs`:
- land mean elevation (history mesh) and the share of land ≥ 1 km;
- mean continental thickness; mean sediment on continental crust; share of continental area with
  < 100 m of sediment;
- denudation: area-weighted rock + sediment removed on land per Myr (all land, cratons, cells with
  `uplift` > 0.5 mm/yr);
- **ledger (km³/Myr):** rock eroded on continents, sediment deposited on continents, sediment
  delivered to the sea, and **crust added by relaxation** (Σ positive Δthick from the relaxation
  loop × area). To collect the last one, the relaxation loop returns its positive sum (one f64,
  cell-order).
This lets the PR show the regrowth term directly before changing behaviour.

### Step 1 — no regrowth of eroded crust (`sim.rs` relaxation block)
- `Continental`/`Craton`: relax **only downward** toward `tgt` (thinning of stretched margins and
  lower-crustal flow), never upward:
  - `th > tgt` and `hops ≤ 5` → `ef` (18 Myr), passive-margin stretching;
  - `th > tgt` elsewhere → `ek` (250 Myr);
  - `th ≤ tgt` → unchanged.
- Crust is added only by tectonic processes: convergence, arc magmatism, plume underplating,
  terrane accretion, and Step 2's lithified sediment.
- Keep the `Orogen`/`VolcanicArc` branches from the continent fix (idle-belt collapse) and the
  `th + (tgt − th)·ef` regrowth **only for arcs and orogens younger than 20 Myr** (fresh belts
  inflating to their margin profile), or drop it if Step 0 shows it is small.
- Coordination: R16 (in R8's PR) edits `margin_target`'s table; this step edits only the rule.

### Step 2 — mass-consistent sediment burial (`surface.rs::step`, `strata.rs`)
- Sediment buried deeper than `LITHIFY_M = 500 m` (already in `strata.rs`) **on continental crust**
  converts to crust at a burial e-folding time of 50 Myr: per step, `x = (sed − 500)·(1 − e^(−dt/50))`,
  `sed −= x`, `thick += x·(ρ̄_s/ρc)/1000` with ρ̄_s/ρc ≈ 2400/2800 (compacted sediment mass as crust).
- The surface drops by `x·(SED_LIFT − ROCK_LIFT·ρ̄_s/ρc)/g ≈ 0.17·x/g`: lithified sediment stops
  lifting like loose sediment.
- The strata column keeps its record (`col.fit(sed)` already trims the bottom). `exhum` is not
  touched.
- This is the on-continent half of research item R5. R5's margin/trench half (shelf wedges accreting
  to continental crust, trench sediment returned to arcs) stays a separate item.
- Do **not** touch `local_eq`/`sediment_lift` (owned by R8's PR) so the two branches do not
  conflict.

### Step 3 — constants in physical units (`surface.rs`)
Derivation for the history's n = 2 rule:
`E = K_FLUVIAL · k · √(A/ā) · S² · Δx² / DROP_REF` per Myr, with ā the mean cell area and Δx the
mesh spacing. So `K_phys = K_FLUVIAL · Δx² / (DROP_REF · √ā)`. At Draft (Δx ≈ 110 km,
√ā ≈ 102 km): `K_phys ≈ 5.9 (m^0)/Myr` in `E[m/Myr] = K_phys · k · √A[m²] · S²`. Example: A = 10⁴ km²,
S = 0.01, k = 0.4 → ≈ 24 m/Myr.
- Store `K_PHYS` and derive `K_FLUVIAL` from `mesh.spacing · radius_km` at run time, so the same
  physical erosion holds at any planet radius (today a 2 R⊕ world erodes differently).
- Same for diffusion: `KAPPA = 0.006` per Myr at 110 km is κ_eff ≈ 73 m²/yr (landsliding stand-in,
  landscape-evolution.md §1). Store `KAPPA_M2_PER_YR = 73` and compute `KAPPA = κ·1e6/Δx²`.
  Today a 2 R⊕ world's mesh diffusion is 4× stronger in physical terms.
- `WAVE` stays a per-Myr fraction (it is a height-proportional cut, not a length scale).
- At Earth radius the derived values equal today's, so Steps 3 alone change no Earth output.

### Step 4 (optional, separate commit) — m/n = 0.5
Switch the history to m = 1.0 (n = 2) and re-fit `K_PHYS` so active-orogen erosion stays
0.3–3 mm/yr. Only if Steps 1–2 leave relief metrics off. Riskier: it changes drainage-area
sensitivity and the Hack exponent.

### Step 5 — re-tune to targets
With Steps 1–2 in, tune in this order and stop when the targets hold: `K_PHYS` (±30 %), the
low-gradient retention share (`vol·0.2` in the routing), and `GRADE`.

## 5. Determinism
- No new random draws. Relaxation and burial are per-cell arithmetic in the existing sequential
  loops; ledger sums are f64 in cell order.
- `crate::math` only. Output changes: `ENGINE_VERSION` 0.15.18, re-bless goldens, SPEC §6.2 step 5
  and §6.8b, changelog.

## 6. Targets

| Metric | Today | Target |
|---|---|---|
| `mean_land_m` at 2000 Myr | 1202–1259 | 650–1000 |
| `land_above_1km_pct` at 2000 Myr | 47–48 % | ≤ 35 % |
| `elev_coast_150_500_m` at 2000 Myr | 1570–1673 | ≤ 1150 |
| `relief_1km_pct` at 2000 Myr | 23–28 % | ≤ 15 % |
| All 400 Myr metrics | – | within ±10 % of today or closer to Earth |
| Mean continental thickness drift (new) | +3 km/Gyr (master) | ≤ 1 km/Gyr |
| Mean sediment on continental crust at 2 Gyr (new) | 2.5–3 km | ≤ 1.5 km |
| Land denudation mean (new) | unknown | 30–100 m/Myr |
| Craton denudation (new) | unknown | 2–20 m/Myr |
| Active-orogen erosion (new) | unknown | 300–3000 m/Myr |
| Relief gate (preview, 400 Myr) | holds | must hold (coast 250–350 m, ≥ 2000 m ≤ 15 %, peaks 6–9 km) |
| `continent_shape` test (3 Gyr) | passes | must pass (fatness > 0.42) |

## 7. Tests
- **Orogen-decay unit test** (`surface.rs`, Draft mesh, synthetic state): one plate, a Gaussian
  60 km thick belt 500 km wide on 35 km crust, plates frozen. Run surface steps plus the relaxation
  rule for 400 Myr. Assert: relief (max − median land) halves in 30–100 Myr and stays ≥ 500 m at
  300 Myr; mean continental height falls monotonically after 50 Myr; total continental mass
  (crust + sediment as rock mass) is conserved to 0.1 % apart from sediment exported to the sea.
- **No-regrowth test:** thin one interior cell by 3 km; after 100 Myr of relaxation alone it is
  still ≥ 2.5 km below target.
- **Radius invariance:** at r = R⊕ derived `K_FLUVIAL` and `KAPPA` equal today's constants
  (bitwise for KAPPA to f32 precision); at 2 R⊕ physical κ is equal.
- `examples/longrun.rs` 3000 Myr on 4 seeds and scorecard at 400 and 2000 Myr, tables in the PR.

## 8. Risks
- **Coastal relief.** Margin regrowth also kept coastal plains above water. Without it, eroded
  margins sink; the coast 0–100 km mean may drop below 250 m (alpha is already 214 m on the
  continent-fix branch). Mitigate with R16's flatter hops 1–2 and the arc/orogen inflation rule,
  not by restoring regrowth.
- **Continental area.** Thinned margins (< 18 km) become ocean (`thick < 18 → Oceanic`). Watch
  `crust_drift` and the regulator in `regularize` (it now compensates any loss with new crust
  somewhere else, which would hide the problem). Step 0's ledger shows it.
- **Strata and landforms.** Lithifying deep sediment trims columns from the bottom only; mesas and
  karst read the top units, so they should not change. Check layered-landform counts.
- **R13 (PR #2)** uses the erosion rate for weathering supply. Recalibrate after both merge.

## 9. Implementation results (Dec 2026, branch `feature/r18-erosion-uplift-decay`)

Base: integration master at engine 0.14.1 (continent fix + worldcore audit fixes). Developed as
engine 0.15.18; merged to master as engine 0.16.0 (same output). The design's
"today" column was measured on 0.13.1; after the continent fix the long-run land height was already
much lower, so the baseline below is 0.14.1.

### What was implemented
- **Step 0 ledger** (commit 1, goldens unchanged): `tectonics::ledger` (cumulative budget in
  `SimState`, `Budget` per history frame, `Rates`), scorecard "Continental mass budget" table,
  `examples/longrun` ledger line.
- **Step 1** `sim::relax_stable`: inland stable crust only thins toward `margin_target`. Deviation
  from the note: the 2-cell margin strip (`MARGIN_STRIP_HOPS = 2`) keeps the two-way profile.
  Without it passive coasts at 400 Myr fell from ≈ 160 m to ≈ 100–130 m and the relief gate's
  0–100 km mean dropped below 250 m on kepler or alpha in every variant tried. The strip's regrowth
  is small (see ledger) and is the margin structure R21 will replace.
- **Step 2** `surface::lithify_deep_cover`: cover deeper than `BURIAL_DEPTH_M = 1000 m` (not 500 m)
  converts with e-folding `BURIAL_MYR = 150` (not 50) at `BURIED_ROCK = 0.893` (2500/2800, not
  2400/2800); `strata::Column::bury` removes the oldest units (`fit` trims the top, so the note's
  "fit already trims the bottom" was wrong). The note's 500 m / 50 Myr left ≈ 0.5 km of cover and
  lowered passive coasts by ≈ 25 m.
- **Step 3** `K_PHYS`, `KAPPA_M2_PER_YR` with `fluvial_k`/`diffusion_k(spacing, radius_km)`;
  the history mesh spacing equals √(mean cell area), so `K_FLUVIAL = K_PHYS · DROP_REF / Δx`.
- **Step 5** `K_PHYS = 7.25` (+30 %, the note's limit) and `IDLE_BELT_FLOW_MYR = 70` (was 80).
- Step 4 (m/n = 0.5) not attempted.

### Ledger: what actually drives the budget (mean of 1000–3000 Myr, km³/yr, 4 seeds)

| Term | 0.14.1 | R18 |
|---|---|---|
| Rock eroded from continents | 1.5–2.0 | 1.9–2.6 |
| Sediment deposited on continents | 1.1–1.3 | 1.1–1.3 |
| Sediment delivered onto oceanic crust | 1.7–2.4 | 2.0–2.6 |
| Crust added by relaxation (regrowth) | 0.28–0.39 | 0.13–0.17 |
| Crust removed by relaxation | 7.4–9.0 | 7.0–8.8 |
| Sediment buried into crust | 0 | 0.36–0.50 |
| Land denudation (m/Myr) | 19–24 | 20–26 |
| Craton denudation (m/Myr) | 1.7–2.5 | 1.0–1.5 |
| Active-uplift denudation (m/Myr) | 52–89 | 70–121 |

- §2.1's regrowth term is real but small: ≈ 15–20 % of continental rock erosion, not the main
  source. The dominant flux is tectonic thickening (≈ 8 km³/yr) removed again by relaxation;
  erosion removes only ≈ 2 km³/yr. Long-run hypsometry is therefore set mostly by the balance of
  tectonic thickening and belt relaxation, i.e. by how many belts exist at the sampled time.
- **Correction (from R23's split ledger, `docs/research/r23-collisional-thickening.md`).** An
  earlier version of this note called the ≈ 8 km³/yr "collisional thickening". It is not
  collisional. Splitting the thickening term by source gives, as means over 1–3 Gyr on 0.14.1:
  flat-slab far-field shortening 5–9 km³/yr (rising over time), continental arcs ≈ 2.5–3.6 km³/yr,
  and continent–continent collision (suture plus far field) only 0.1–0.2 km³/yr. The flux is
  Andean-type, and most of it comes from flat slabs, which the model put under ≈ 52 % of
  ocean–continent margins against Earth's ≈ 10 %. R23 addresses that.
- §2.2 is confirmed for sediment thickness (cover halves) but burying sediment **raises** mean land
  height relative to sea level: it lowers basins and coastal plains (where the cover is) and not
  belts, so the hypsometric cut at the fixed ocean fraction moves down. Variant without burial
  (Step 1 only): mean land 777/954 m (terraforge/beta) against 1030/1183 m with the note's burial.
- Denudation rates stay below the note's targets (land 30–100, craton 2–20, active 300–3000
  m/Myr): at the 110 km history spacing slopes are small; +30 % K does not close a factor 3–10.

### Long-run results (history mesh, mean over 1000–3000 Myr sampled every 250 Myr)

| Seed | Land mean (m) | Land ≥ 1 km | Cover (m) | Crust (km) | Fatness mean (min) |
|---|---|---|---|---|---|
| terraforge | 974 → 861 | 33 → 24 % | 2124 → 981 | 40.2 → 38.2 | 0.59 (0.45) → 0.62 (0.58) |
| alpha | 834 → 889 | 27 → 25 % | 2262 → 1083 | 39.8 → 38.9 | 0.58 (0.45) → 0.45 (0.35) |
| kepler | 879 → 1024 | 30 → 31 % | 1662 → 989 | 38.4 → 39.6 | 0.54 (0.39) → 0.50 (0.38) |
| beta | 1009 → 995 | 33 → 31 % | 1979 → 964 | 39.9 → 38.8 | 0.62 (0.58) → 0.56 (0.50) |

Share of continental area with < 100 m cover: 18–22 % → 21–27 %. Single snapshots (e.g. the
2000 Myr scorecard) swing ±200 m in land mean and ±8 points in relief with the belt configuration,
so compare time means. The relief gate at 400 Myr holds on all four seeds (0–100 km 254–339 m,
≥ 2000 m 5–10 %, synthesis peaks 7.9–8.9 km). The coastal mean is the most sensitive gate:
across 28 tuning variants it moved ±60 m per seed with no systematic bias once the margin strip
was kept.

### Effect on ocean depth (for R8+R16)
History sea level on the isostasy datum, where fresh ridges stand at −2600 m, so the value is the
excess of ridge depth over Earth's 2.6 km (R8's "sea-level offset"); mean continental crust in km.

| Seed | t = 250 Myr: offset, crust | t = 400 Myr | Mean 1000–3000 Myr |
|---|---|---|---|
| terraforge | 741 → 692 m, 36.96 → 36.72 | 936 → 760 m, 38.44 → 37.78 | 1157 → 613 m, 40.2 → 38.2 |
| alpha | 779 → 725 m, 36.77 → 36.51 | 750 → 557 m, 38.04 → 37.52 | 1346 → 792 m, 39.8 → 38.9 |
| kepler | 942 → 801 m, 37.14 → 36.59 | 933 → 831 m, 37.12 → 37.29 | 818 → 682 m, 38.4 → 39.6 |
| beta | 784 → 709 m, 37.00 → 36.80 | 791 → 799 m, 37.88 → 38.07 | 1036 → 604 m, 39.9 → 38.8 |

R18 lowers the offset by 50–140 m at 250 Myr, 0–190 m at 400 Myr and 140–550 m over 1–3 Gyr
(burial removes the sediment lift on continents, which the area-pinned sea level followed). Most
of the ≈ 0.5–0.9 km offset at 250–400 Myr remains: it comes from crust thickening at
ocean–continent margins, mostly flat-slab far-field shortening plus arc growth (35.3 → 37–38 km in
400 Myr), not from regrowth or from continental collisions.

### Decisions for the merge to master (engine 0.16.0)
The owner asked for the most physically realistic option on each open question. No output
changed for any of them; 0.16.0 is the 0.15.18 output.

- **Burial: kept.** Sediment compacts and cements with depth: Sclater & Christie (1980) give
  porosity ≈ 37 % at 1 km and ≈ 12 % by ≈ 3 km for shale and sandstone. At 12 % porosity, bulk
  density is ≈ 2500 kg/m³ (`BURIED_ROCK`). Below 2–3 km sedimentary rock is lithified, and its
  density and isostatic lift are those of upper crust. Without burial, 2–3 km of cover stays at
  loose-fill density (≈ 2310 kg/m³, `SED_LIFT`) for billions of years. That is not a state found
  on Earth, and it lifts the continental surface by ≈ 750–900 m. The conversion conserves mass.
  The model moves eroded rock to sediment volume for volume, so mass is approximate across the
  whole erosion–burial chain, but burial itself does not create or destroy rock. The 150 Myr
  e-folding time stands for the time cover takes to reach 2–3 km under later deposits
  (Bjørlykke & Høeg 1997, *Mar. Pet. Geol.* 14:267, chemical compaction below ≈ 2–3 km and
  70–100 °C). The cost, +50–150 m of mean land on some seeds, is real physics: compaction removes
  the sediment lift from basins, and the area-pinned sea level follows them down.
- **Two-cell margin strip: kept, as the stand-in for margin support until R20/R21.** Earth's
  passive coastal plains do not regrow eroded crust. They stay near sea level because of
  processes this model lacks: rift-inherited crustal thinning and thermal subsidence (McKenzie
  1978, *EPSL* 40:25), and flexural rebound of the onshore margin under offshore sediment loading
  and onshore erosion (Pazzaglia & Gardner 1994, *JGR* 99(B6):12143; Watts 2001, *Isostasy and
  Flexure of the Lithosphere*). Removing the strip without those processes lowers passive coasts
  at 400 Myr from ≈ 160 m to ≈ 100–130 m and pulls the 0–100 km coastal mean below Earth's
  250–350 m on kepler or alpha. The strip is a small crust source:
  0.13–0.17 km³/yr, against ≈ 3 km³/yr of arc addition on Earth. It is confined to ≈ 200 km of
  margin and does not touch the interior. R21 (rift history, McKenzie subsidence) and R20
  (flexure) are the missing Earth processes and replace it.
- **Erosion strength: K = 7.25 /Myr (+30 %), no further increase.** Global stream-power
  compilations put K for n ≈ 2 over a spread of orders of magnitude around this value (Harel,
  Mudd & Attal 2016). The deficit in denudation rate (land 20–26 m/Myr against 30–100) is a
  resolution effect. Earth's rates are set by kilometre-scale hillslopes and channel steepness
  near threshold slopes (Montgomery & Brandon 2002), which a 110 km history cell averages away.
  Raising K to match the rates on that grid would make broad, km-high plateaus and old belts
  wear down too fast; that is a compensating error, and ×2 already broke alpha's coastal gate.
  The rates should come from sub-grid relief (Step 4, m/n = 0.5, and the Phase F detail
  erosion), not from a larger K.
