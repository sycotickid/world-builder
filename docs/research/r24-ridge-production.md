# R24: ocean-floor production and seafloor age — diagnosis and fix

Status: implemented on `feature/r24-ridge-production` (Dec 2026); R24 alone was `ENGINE_VERSION`
0.15.26, with R8 0.16.2, with the water-volume sea level and supercontinent breakup 0.16.4, with the girdle pull 0.16.5 (branch numbers, kept below as measured). Released on master as engine **0.16.2** after rebasing onto R23 (0.16.1); merged as is per the owner's merge-train decision.

## 1. Problem
R10's scorecard diagnostics (PR #12; its diagnostics-only commit `21dff5b` is cherry-picked here
to measure) show:
- ocean-floor production C₀ (area of the youngest 10 Myr bin per Myr, Earth radius) of
  7.2–8.3 km²/yr on the four default seeds at 400 Myr, about 2.5× Earth's;
- mean seafloor age ≈ 39 Myr against Earth's 64 Myr;
- a median plate speed of 4–5 cm/yr, which is Earth-like.

So production was too high for the speeds. The open question was why: ridge length,
spreading geometry, or a mesh artifact. Candidates were cells re-created as new crust at
divergent or gap-fill steps, an age reset on resampling, too many or too long ridges, and gaps
left by plate motion filled as zero-age floor.

## 2. Earth references
| Quantity | Value | Source |
|---|---|---|
| Area–age distribution | triangle dA/dt = C₀(1 − t/t_m), t_m ≈ 180 Myr | Parsons 1982, *JGR* 87:289, [doi:10.1029/JB087iB01p00289](https://doi.org/10.1029/JB087iB01p00289) |
| Production, 180 Ma–present | 3.4 km²/yr, roughly constant | Rowley 2002, *GSA Bull.* 114:927, [doi:10.1130/0016-7606(2002)114<0927:ROPCAD>2.0.CO;2](https://doi.org/10.1130/0016-7606(2002)114%3C0927:ROPCAD%3E2.0.CO;2) |
| Production; mean full spreading rate | 2.7 ± 0.2 km²/yr; 53 ± 6 mm/yr since ≈ 125 Ma | Cogné & Humler 2006, *G³* 7:Q03011, [doi:10.1029/2005GC001148](https://doi.org/10.1029/2005GC001148) |
| Present production (age grid) | ≈ 3.0 km²/yr | Becker et al. 2009, from the Müller et al. 2008 grid (*G³* 9:Q04006, [doi:10.1029/2007GC001743](https://doi.org/10.1029/2007GC001743)) |
| Mean seafloor age | 64 Myr | Seton et al. 2020; Müller et al. 2016, *Annu. Rev. Earth Planet. Sci.* 44:107, [doi:10.1146/annurev-earth-060115-012211](https://doi.org/10.1146/annurev-earth-060115-012211) |
| Triangle as an outcome of convection | age-independent subduction probability in convection models gives the triangle; production fluctuates | Coltice et al. 2012, *Science* 336:335, [doi:10.1126/science.1219120](https://doi.org/10.1126/science.1219120) |
| Ridge length | ≈ 65 000 km (C₀ / mean full rate ≈ 2.7 km²/yr ÷ 5.3 cm/yr ≈ 51 000 km) | Cogné & Humler 2006; textbook value |
| Total plate-boundary length | ≈ 260 000 km (5819 steps × 44.7 km, 52 plates) | Bird 2003, *G³* 4:1027, [doi:10.1029/2001GC000252](https://doi.org/10.1029/2001GC000252) |

For a triangle, mean age = t_m/3 and ocean area A = C₀ t_m / 2, so mean age = 2A / (3C₀). The
model keeps ≈ 3.3 × 10⁸ km² of ocean floor: C₀ = 7.5 km²/yr implies ≈ 30 Myr, and C₀ = 3.4
implies ≈ 65 Myr. The seafloor age follows from production, so production is the thing to fix.

## 3. Diagnosis
Tool: `cargo run -p terraforge-worldcore --release --example ridge_diag -- <seed> 400 100`
(new in this PR). For each step it measures:
- `young`: the scorecard's C₀;
- `net`: Σ over plate pairs of the net opening flux across their shared boundary. A rigid
  rotation's velocity field on the sphere is divergence-free with stream function ψ = ω·r,
  so the net flux across a boundary depends only on its end points (triple junctions), not
  on its shape. `net` is the production the plate motions call for;
- `gross`: the opening flux summed over boundary cells with opening > 0 (boundary normal
  smoothed over each cell's other-plate neighbours);
- ridge length and mean full spreading rate on boundaries opening faster than 0.5 cm/yr.

Master, Standard, means over 300–400 Myr (km²/yr, Earth radius):

| seed | young (C₀) | net | gross | ridge length (km) | full rate (cm/yr) |
|---|---|---|---|---|---|
| terraforge | 8.50 | 4.13 | 11.9 | 173 600 | 6.8 |
| alpha | 7.53 | 3.20 | 10.9 | 167 700 | 6.5 |
| kepler | 8.47 | 4.17 | 12.7 | 181 800 | 7.0 |
| beta | 7.97 | 3.75 | 11.2 | 169 500 | 6.6 |

Findings:
1. **The plate motions are Earth-like.** `net` is 3.2–4.2 km²/yr, close to Rowley's 3.4.
   `net` ÷ full rate gives an effective ridge length of 50 000–60 000 km, close to Earth's. Too
   many or too long ridges are not the cause, and neither is spreading that is too fast. The
   cell-counted "ridge length" of 170 000 km is inflated by boundary zig-zags; `gross` ≫ `net`
   shows the same.
2. **Age reset on gap fill (bookkeeping).** A gap cell (no plate maps back onto it) got new
   crust, age 0, on every step until the next resample, every 5 steps (10 Myr). At the resample
   the whole 10 Myr strip entered the reference at age 2 Myr. Seafloor ages were therefore
   biased young by ≈ 4 Myr everywhere, and the youngest bin held ≈ 13 Myr of production
   instead of 10. Tracing the gap area step by step confirms it: the area grows by
   ≈ 1.2 × 10⁷ km² per 2 Myr step and is all stamped with age 2 Myr. Fixing only this lowers C₀
   from ≈ 8 to 5.5–6.5 km²/yr.
3. **Churn at ragged boundaries (mesh artifact).** Advection maps each cell back to its
   nearest reference cell. Plate boundaries are cell-scale zig-zags, so along a transform or
   convergent boundary the sliding plates leave rounding holes, each paired with an overlap a
   cell away. Every hole became zero-age ridge crust, and every overlap consumed the older
   crust. This churn made the other ≈ 2–2.5 km²/yr of excess (`young` − `net` after fix 2). It
   grows as boundaries roughen: `young` ≈ `net` at 100 Myr, and `young` ≈ 2 × `net` by 300 Myr.
   Fresh crust in holes away from every plate boundary is negligible (< 2 %), and so are age
   resets on resampling other than finding 2.
4. **Not the drivers.** A weaker random mantle drive (× 0.5 or × 0) and a weaker slab pull
   (× 0.6) left C₀ at 5–7 km²/yr. Slab-pull maturity, where a new trench pulls only after
   ≈ 15 Myr of subduction, did not change it either. These were tried and discarded.

## 4. Fix (simulation-driven; no rule touches ages)
`tectonics/sim.rs::advect`, gap branch (oceanic case):
1. **A gap that stays a gap keeps its crust.** A cell that was already a gap on this plate on
   the previous step (`src == u32::MAX`, same plate, oceanic) keeps its state, so its age keeps
   growing by dt each step until the next resample. Ridge crust then enters the reference
   with its true age, from 0 up to 10 Myr.
2. **New crust only where plates move apart.** For a new gap, `gap_opening` takes the plates
   with crust within two cells. For each pair it computes the rate of change of the distance
   between their local crust centroids from the Euler vectors. If no pair is opening (> 0),
   the gap is a rounding hole on a transform or convergent boundary. `fill_source` then fills
   it with the crust of a neighbouring oceanic cell: the same plate's first, otherwise any.
   Only if no oceanic neighbour exists does it become new crust. Holes at continental margins
   still follow the continent-fix rules, unchanged.

A filled gap takes its neighbour's stratigraphic column. Columns are read before the write
loop, so the result does not depend on cell order. A persistent gap keeps its own column and
volcanic record, so the sediment cover still equals the column total.

Both changes are deterministic: fixed neighbour order, no RNG, per-cell pure functions inside
the existing parallel map. Both are local: `gap_opening` runs only for gap cells.

## 5. Results
`ridge_diag`, means over 300–400 Myr (`young` / `net`):

| seed | master | R24 |
|---|---|---|
| terraforge | 8.50 / 4.13 | 3.31 / 2.94 |
| alpha | 7.53 / 3.20 | 3.57 / 4.45 |
| kepler | 8.47 / 4.17 | 4.07 / 3.98 |
| beta | 7.97 / 3.75 | 4.32 / 3.42 |

Production now equals the net opening of the plate pairs.

R7 scorecard (Standard, four seeds; "history mean ≥ 100 Myr" metrics):

| metric | 400 Myr master | 400 Myr R24 | 2000 Myr master | 2000 Myr R24 |
|---|---|---|---|---|
| production C₀ (km²/yr) | 8.33 / 7.56 / 7.18 / 7.33 | 3.37 / 3.29 / 3.72 / 3.53 | 7.87 / 7.85 / 6.49 / 7.51 | 3.21 / 3.31 / 3.80 / 3.49 |
| mean seafloor age (Myr) | 38.7 / 38.2 / 39.3 / 39.5 | 49.2 / 56.6 / 48.6 / 48.6 | 40.3 / 40.7 / 55.0 / 49.0 | 66.4 / 54.4 / 60.3 / 63.8 |
| p99 seafloor age (Myr) | 230 / 281 / 232 / 207 | 210 / 265 / 253 / 272 | 313 / 270 / 345 / 326 | **551 ✗** / 271 / **452 ✗** / **356 ✗** |
| triangle fit R² | 0.56 / 0.52 / 0.58 / 0.61 | 0.69 / 0.56 / 0.56 / 0.57 | 0.52 / 0.57 / 0.54 / 0.49 | 0.46 / 0.61 / 0.46 / 0.57 |
| median plate speed (cm/yr) | 5.25 / 4.86 / 5.41 / 4.13 | 3.05 / 3.56 / 4.63 / 5.43 | 3.89 / 3.91 / 3.39 / 2.73 | 3.01 / 3.21 / 3.54 / 2.89 |
| mean ocean depth (m, hard) | 4907 / 4856 / 4753 / 4796 | 5282 / 5319 / 5053 / 5118 | 5263 / 5311 / 5092 / 5041 | 5339 / 5808 / 5279 / 5183 |
| land ≥ 2 km (%) | 7.63 / 9.45 / 5.64 / 10.2 | 6.34 / 7.00 / 3.83 / 8.81 | 13.9 / 10.3 / 12.0 / 11.6 | 12.2 / 13.1 / 11.4 / 10.4 |
| aggregate | 0.838 / 0.887 / 0.820 / 0.885 | 0.772 / 0.874 / 0.783 / 0.865 | 0.757 / 0.852 / 0.812 / 0.793 | 0.818 / 0.822 / 0.821 / 0.806 |

Seed order: terraforge / alpha / kepler / beta.

- **Ocean depth.** Older floor is deeper. Master's depth–age curve (`isostasy`: 2600 +
  345√t to 80 Myr, then 4 m/Myr more, capped at 6500 m) keeps subsiding instead of flattening
  like the plate model, which levels off near 5.6 km in GDH1 (Stein & Stein 1992, *Nature*
  359:123, [doi:10.1038/359123a0](https://doi.org/10.1038/359123a0)). So the hard
  mean-ocean-depth metric moves from ≈ 4.8 to ≈ 5.2 km at 400 Myr (warn). At 2000 Myr alpha
  reaches 5808 m, 94 m short of the 5.9 km fail edge. Earth's 3.7 km mean also counts shelves
  and margins, which the model lacks. R8 + R16 (PR #6: GDH1 depth, pelagic sediment,
  prograding shelves) addresses both and should land before or with this PR.
- **p99 age at 2000 Myr** rises to 271–551 Myr (fail on 3 seeds), against Earth's 180. Some old
  floor survives in enclosed basins where nothing subducts it. Master hid this: the churn at
  ragged boundaries consumed old floor everywhere.
- **Aggregate** falls at 400 Myr (mostly ocean depth, ocean hypsometry and history divergence)
  and rises at 2000 Myr on three of four seeds.
- **Relief gate** (`PREVIEW_TERRAIN_ONLY=1 preview`, first `[profile]` line, 400 Myr). Coast
  0–100 km mean (m) / ≥ 2000 m share / synthesized max (m):

  | seed | master | R24 |
  |---|---|---|
  | terraforge | 299 / 9.3 % / 7978 | 285 / 7.4 % / 7854 |
  | alpha | 256 / 10.4 % / 8161 | 350 / 7.9 % / 8059 |
  | kepler | 287 / 6.4 % / 8337 | 256 / 4.7 % / 6510 |
  | beta | 298 / 10.7 % / 8054 | 454 / 9.8 % / 8481 |

  All coasts are ≥ 250 m and all peaks are 6–9 km, so the gate passes. On the four default
  seeds the ≥ 2000 m share falls by 2–3 points. Four more seeds (gamma, delta, epsilon, zeta)
  rise instead: 5.1 / 8.3 / 9.9 / 6.5 → 6.8 / 14.4 / 11.7 / 8.5 %. Over all eight the mean is
  8.3 → 8.6 %, so this is history divergence, not a trend.
- Other scorecard changes (Köppen shares, largest landmass at 400 Myr, …) are chaotic history
  divergence. A new history arranges the continents differently.

## 6. Supercontinent cadence (owner decision: cycles wanted, not too often)

### 6.1 Earth reference
- Nuna/Columbia assembled ≈ 1.8–1.6 Ga and broke up by ≈ 1.4–1.3 Ga, Rodinia ≈ 1.0–0.9 Ga
  to ≈ 0.75 Ga, Pangaea ≈ 0.32 Ga to ≈ 0.18 Ga (Nance, Murphy & Santosh 2014, *Gondwana
  Res.* 25; Mitchell et al. 2021, *Nat. Rev. Earth Environ.* 2). Successive assemblies sit
  ≈ 600–650 Myr apart; each stayed whole ≈ 100–250 Myr (Nuna longer, ≤ 300–500 Myr). Over
  the last 2 Gyr the continents spent roughly a quarter to two fifths of the time assembled.
- A supercontinent holds about three quarters of the continental crust (Meert 2012,
  *Gondwana Res.* 21).
- Breakup is driven by the mantle under the supercontinent: insulation and the return flow
  of the subduction girdle warm and lift it (Anderson 1982; Gurnis 1988, *Nature* 332;
  Coltice et al. 2007, *Geology* 35; Zhong et al. 2007, *EPSL* 261). Rifts open about an
  Euler pole at their tip and unzip (South Atlantic, Red Sea); the far end of a scissor rift
  buckles into a fold belt instead of welding shut (Pyrenees as the Bay of Biscay opened).

### 6.2 Measure
`shape::SupercontinentCycle` samples the continental crust every 10 Myr. Assembled: largest
connected landmass ≥ 75 % of the continental crust; broken up below 65 % (hysteresis); an
assembly within 100 Myr of the last breakup is the same supercontinent (Pangaea's assembly
took ≈ 100 Myr of collisions). `examples/supercontinent_cycle` prints per-seed episodes,
spacing, share of time assembled and fatness while dispersed (largest share < 60 %).

### 6.3 Diagnosis (R24 head, 8 seeds, 0–3 Gyr)
Supercontinents formed every ≈ 590 Myr (fine) but lasted 363 Myr on average and up to 960 Myr
(terraforge assembled 71 % of the time, zeta 66 %). Traces showed four causes, none a missing
timer:
1. **Scissor rifts.** The rift's relative rotation axis lay 90° from the rift point on the cut.
   A sprawling supercontinent reaches past that pole, so the far end of every cut closed and
   the halves re-welded 4–20 Myr after rifting, 70–105° from the rift.
2. **Welding while spreading.** Contact anywhere sutured two plates even while most of their
   shared boundary was a spreading ridge.
3. **Rift clock reset by relabeling.** A suture keeps the larger plate's id and clock, often an
   oceanic plate's, and ocean splits moved the continent onto a fresh plate, so the
   incubation ramp restarted every few tens of Myr and a supercontinent went 300+ Myr without
   a rift attempt.
4. **Breakup drift died at the first terrane.** A rift's drift was a 35 Myr boost, zeroed when
   any microplate docked, and both halves kept the same mantle drive.
Sutures also welded plates into one spanning most of the globe (2–3 plates left), which any
rift then had to cut around the whole sphere.

### 6.4 Fix (`tectonics/sim.rs`)
- `rift_opening`: the Euler pole sits beyond the end of the continental crossing, so the whole
  cut opens like a zipper; cuts that cannot open whole score worse in proportion to the crust
  that would close.
- Plates whose shared divergent boundary is longer than their collision contact do not weld.
- The rifting clock follows the larger continent through sutures and ocean splits; the side
  of an ocean split carrying the continent keeps the plate.
- Breakup offsets the halves' mantle drives apart (the upwelling's divergent flow, decaying with
  the drive's 70 Myr memory); a docking terrane keeps the drift, a continental collision stops it.
- Ocean floor carried by a continental plate splits off once it is as large as the largest
  oceanic plates (0.22 of the sphere, as for oceanic plates).

### 6.5 Results (8 seeds: terraforge, alpha, kepler, beta, gamma, delta, omega, zeta)

| | Before (R24 head) | After (R24 + R8, engine 0.16.2) | Earth |
|---|---|---|---|
| Assemblies per Gyr per seed | 0.92 | 1.04 | ≈ 1.5–1.7 |
| Mean tenure | 363 Myr (max 960) | 210 Myr (max 560 after t = 0; alpha's initial one 1050) | 100–250 Myr |
| Mean spacing | 587 Myr (min 150) | 750 Myr (min 220) | ≈ 600–650 Myr |
| Share of time assembled | 0.33 (terraforge 0.71, zeta 0.66) | 0.22 (max 0.52, delta) | ≈ 0.25–0.4 |
| Fatness while dispersed, min / mean | 0.41 / ≈ 0.59 | 0.36 / ≈ 0.56 | – |

`tests/continent_shape.rs` now checks terraforge over 3 Gyr: share assembled < 0.45, minimum
spacing ≥ 200 Myr, every tenure ≤ 600 Myr, dispersed fatness mean > 0.45 and min > 0.30,
plus the old area, core and thin-strip bounds (terraforge after: 0.10, 320 Myr, ≤ 210 Myr,
0.63 / 0.43).

## 7. Ocean depth with R8 (PR #6 folded in)
- R8's GDH1 depth–age curve, water-loaded oceanic sediment, pelagic rain and prograding shelf
  are included. R8's eustasy mode A (free ±300 m anomaly, 250 Myr re-anchor) is dropped, as
  is a continental crust fraction of 0.40: with stretched margins 0.40 brings the ocean on
  continental crust to Earth's 17 % but raises the area-pinned sea level 400–500 m, so mean
  depth stays ≈ 4.3 km (terraforge, 200–1000 Myr).
- Cause (R23's finding, measured): with the ocean area pinned, sea level sits where the
  continents' lowest 6 % of the sphere ends. That was crust held at ≥ 30.8 km to the very
  edge, carrying 1–3 km of shelf sediment, so the ridge datum stood 3.2–3.5 km below sea
  level (Earth 2.6) and only 7–8 % of the ocean lay on continental crust (Earth 17 %,
  Cogley 1984).
- Fix: passive-margin crust is stretched toward the continent's edge (McKenzie 1978; β ≈ 1.3–1.6
  across the necking zone, Péron-Pinvidic et al. 2013): `margin_target` 22 / 28 / 31.5 km at
  hops 1–3, the old ramp moved one hop inland. Ridge datum 2.8–3.0 km below sea level, mean
  depth 4.0–4.1 km at 400–1000 Myr on terraforge (was 4.3–4.6). Scorecard numbers below.

## 8. Sea level from water volume (owner decision, 0.16.1-r24, water-volume iteration)

The owner likes a sea level set by the ocean's water volume rather than the configured ocean
area, but asked for whichever route is most likely to be realistic. Three routes were measured
(8 seeds, Standard, full R7 scorecard at 400 and 2000 Myr, means over seeds):

| Route | Myr | R7 agg. | land % | mean ocean depth (m) | ocean on cont. crust | W₁ ocean (m) | mean land (m) | land ≥ 1 km | largest eustatic anomaly (m) |
|---|---|---|---|---|---|---|---|---|---|
| Earth | – | – | 29.1 | 3689 | 17 % | 0 | 790 | 25.5 % | Phanerozoic ≈ ±200 |
| A0 area-pinned, 35 % crust (0.16.2 rule) | 400 / 2000 | 0.880 / 0.877 | 29.7 / 30.0 | 4400 / 4170 | 7.7 / 7.5 % | 709 / 494 | 855 / 1080 | 28.0 / 42.1 % | 67 / 71 (bounded 80) |
| A4 (a) water volume, old random 10–160 Myr starting floor | 400 | 0.839 | 24.8 | 4730 | 13.5 % | 1050 | 598 | 17.8 % | 396 |
| A1 (a) water volume, steady-state starting floor | 400 / 2000 | 0.864 / 0.880 | 27.4 / 28.0 | 4420 / 4450 | 10.4 / 9.8 % | 740 / 758 | 752 / 892 | 22.6 / 31.6 % | 127 / 157 |
| A2 (b) area-pinned, Earth's 41 % crust | 400 / 2000 | 0.828 / 0.844 | 30.4 / 30.5 | 4660 / 4610 | 15.2 / 15.2 % | 972 / 940 | 541 / 782 | 14.4 / 24.5 % | 68 / 74 |
| A3 (a)+(b) water volume, steady floor, 41 % crust | 400 / 2000 | 0.817 / 0.827 | 28.3 / 27.4 | 4630 / 4590 | 17.5 / 18.8 % | 1010 / 1010 | 568 / 713 | 16.4 / 24.3 % | 192 / 230 |
| A5 control: area-pinned, steady floor | 400 / 2000 | 0.885 / 0.850 | 29.8 / 29.9 | 4330 / 4170 | 7.6 / 7.5 % | 658 / 483 | 900 / 1100 | 30.3 / 42.2 % | 61 / 69 |

(These runs used the tectonics of §9 before its last revision; the final numbers are below.)

- **Sediment-starved slopes** were tried as hyperextended margin crust (14 / 22 / 28 km at hops
  1–3, β ≈ 2.5 at the ocean–continent transition). The thin crust drowns as oceanic and the
  continental crust collapsed to 2–21 % of the sphere (hard fails), so route (b) is the 41 %
  crust fraction alone. Making that work needs crust-type rules for hyperextended crust: out of
  scope here.
- **(a) calibrated at the start floods the continents.** The old starting floor (random
  10–160 Myr, mean ≈ 85) is older than the steady state the plates produce (≈ 50 Myr), so the
  basins shoal by ≈ 300 m in the first 100–200 Myr and the conserved water floods 5–9 points
  of land (A4). Starting the floor in steady state (Parsons' 1982 triangular age–area
  distribution, oldest 180 Myr as on Earth today) removes that transient: most seeds then stay
  within ±1 point of the setting at 400 Myr with 50–90 m swings (A1). The control A5 shows
  the steady floor alone changes nothing else.
- **(b) helps the land side but deepens the ocean.** 41 % crust gives Earth's share of ocean
  on continental crust and a near-Earth land hypsometry at 2000 Myr, but with the area pinned
  the shore climbs the continents and the ocean over oceanic crust deepens by ≈ 300–400 m.
  The aggregate falls on both durations.
- **The combination** gets the shelf and land metrics closest to Earth (17.5–18.8 % on
  continental crust, 24 % of land ≥ 1 km) but has the worst ocean depth and aggregate.
- No route closes the depth gap: depth follows from where the continents' hypsometry puts the
  shore relative to the ridges, not from how sea level is solved. It needs the missing margin
  process (wide hyperextended margins that stay continental), which is open.

**Choice: (a) water volume with a steady-state starting floor.** It is how Earth's sea level
works, the owner prefers it, it keeps the aggregate within noise of the area-pinned rule, and it
moves mean land, land ≥ 1 km and the share of ocean on continental crust toward Earth. Eustasy
becomes emergent: breakups raise sea level as young ridges displace water (kepler, after its
initial supercontinent breaks up, stands ≈ 450–500 m high with 21–23 % land, like an extreme
Cretaceous; Hays & Pitman 1973, Müller et al. 2008), and long runs drift slowly upward as
sediment fills the basins.

**What the user setting means now.** `planet.oceanFraction` is the ocean share **at the
start**: the water volume is the volume that fills the starting basins to it. The share then
evolves with the tectonics. The detailed terrain and timeline frames keep the history's own
sea level. Without a simulated surface (noise worlds), the share is still met exactly.

### Final results (0.16.1-r24, water-volume iteration, 8 seeds)

| | 400 Myr 0.16.2 → 0.16.4 | 2000 Myr 0.16.2 → 0.16.4 | Earth |
|---|---|---|---|
| R7 aggregate (mean) | 0.875 → 0.852 | 0.861 → 0.848 | – |
| hard failures | 0 → 0 | 0 → 0 | – |
| land % (range) | 29.7 (29.4–30.0) → 27.9 (23.1–30.2) | 30.0 (29.8–30.1) → 27.4 (21.2–29.6) | 29.1 |
| mean ocean depth (m) | 4350 → 4440 | 4130 → 4400 | 3689 |
| ocean on continental crust | 7.7 → 9.9 % | 7.6 → 10.5 % | 17 % |
| W₁ ocean (m) | 662 → 753 | 455 → 726 | 0 |
| mean land (m) | 881 → 785 | 1070 → 963 | 790 |
| land ≥ 1 km | 30.3 → 25.9 % | 42.8 → 34.4 % | 25.5 % |
| largest eustatic anomaly (m, mean / max) | 70 / 76 → 138 / 496 | 72 / 78 → 162 / 496 | ≈ 250 Cretaceous |

Per-seed land fraction at 2000 Myr: 28.1 / 27.5 / 21.2 / 28.5 / 29.6 / 29.2 / 29.4 / 25.8 %
(terraforge, alpha, kepler, beta, gamma, delta, omega, zeta).

## 9. Initial supercontinent breakup (owner decision, 0.16.1-r24, water-volume iteration)

A seed that starts as one block (alpha) kept it ≈ 1 Gyr; kepler, beta, gamma and zeta also
start assembled (300 / 360 / 180 / 120 Myr). Earth's supercontinents broke up ≈ 100–200 Myr
after assembly (Pangaea assembled ≈ 335 Ma and rifted ≈ 200–175 Ma). Traces of alpha (rift and
suture events, rifting clock and the pair's contact) showed four causes, none of them a missing
timer:

1. **The initial layout was not treated as assembled.** The starting continents touch, but
   each is its own plate; they weld one by one over 0–180 Myr, and every major weld restarted
   the rifting clock 40 Myr back. Now a collision records when the two continents first met,
   and a major weld restarts the clock from then. Continents that touched from the start keep
   their clock; a later assembly starts its clock when the continents meet.
2. **Failed rifts restarted the clock.** Alpha's first rift (238 Myr) welded back 84 Myr
   later, having never opened an ocean, and the clock restarted at 238. Halves whose
   continents collide again within 50 Myr of their rift (a failed rift; the Midcontinent Rift
   was active ≈ 25 Myr) now keep the clock they had before it.
3. **Pivoting rifts.** The rift's Euler pole sat on the continent, ≈ 10° from the crossing's
   end: the halves rotated about it, stayed joined near the pole (rotation about a pole is slow
   near it and a wobbly boundary converges there) and welded back. Crust within 20° of the pole
   or its antipode now counts against a cut like crust that would close. When the rifted block
   belongs to a landmass with ≥ 65 % of the continental crust, the upwelling under it pushes
   every plate carrying part of the landmass outward from its center at the rift speed
   (Gurnis 1988; Zhong et al. 2007), so kepler's supercontinent no longer re-welds through a
   third plate still touching both halves.
4. **A flat hazard has a long tail.** After the incubation ramp the rifting rate was constant,
   so a supercontinent could wait 250+ Myr by chance. The insulated mantle keeps warming while
   the continent stays whole (≈ 100 K in 100–200 Myr; Coltice et al. 2007), so the rate now
   grows by its base value every 100 Myr past the ramp.

A rift pole 90° from the middle of the crossing (both ends opening equally) was tried and
dropped: it made terraforge flicker in and out of assembly (spacing 120 Myr) and fail the
continent-shape test.

| 8 seeds, 0–3 Gyr | 0.16.2 | 0.16.4 | Earth |
|---|---|---|---|
| initial supercontinent tenure: alpha / kepler / beta / gamma / zeta | 1050 / 300 / 360 / 180 / 120 Myr | **250 / 330 / 280 / 180 / 120 Myr** | 100–250 Myr |
| mean tenure (max) | 210 (560 after t = 0) Myr | 159 (650: zeta, assembled at 2360 Myr) Myr | 100–250 Myr |
| assemblies per Gyr per seed | 1.04 | 0.96 | ≈ 1.5–1.7 |
| mean spacing (min) | 750 (220) Myr | 825 (300) Myr | ≈ 600–650 Myr |
| share of time assembled | 0.22 | 0.15 | ≈ 0.25–0.4 |
| fatness while dispersed, min | 0.36 | 0.34 | – |

Beta's initial block actually splits 0.66 / 0.33 at ≈ 160 Myr; the measure counts it
assembled until its largest landmass falls below 65 %. Kepler's 330 Myr comes from a rift
that lets a third plate weld the halves back; the dispersal push catches it only when the
landmass holds ≥ 65 % of the crust. `tests/continent_shape.rs` passes (terraforge).

## 10. The subduction girdle pulls supercontinents apart (owner decision, 0.16.1-r24, girdle breakup iteration)

The owner asked for the process by which the ring of subduction zones around a supercontinent
pulls it apart, modelled physically and without timers, and integrated with §9's insulation
warming and upwelling push so nothing is counted twice.

### 10.1 Earth reference
- A supercontinent is ringed by subduction: the ocean it displaced is consumed all around it
  (Panthalassa's margins around Pangaea). Slab pull and rollback at that girdle pull every
  margin outward; with trenches on opposite coasts the pulls cancel in the plate's motion and
  load the continent in tension (Collins 2003, *Tectonophysics* 375; Schellart et al. 2008:
  trenches retreat ≈ 1–4 cm/yr).
- The girdle's slabs sink as a ring of downwelling whose return flow rises under the
  supercontinent (Gurnis 1988, *Nature* 332; Zhong et al. 2007, *EPSL* 261, degree-1 then
  degree-2 convection; Yoshida 2013, *G³*). Insulation alone warms the mantle less (Lenardic et
  al. 2005; Heron & Lowman 2011 find the girdle's flow dominates); Coltice et al. 2007 give
  ≈ 100 K of warming over ≈ 100–200 Myr.
- Rifts reopen old sutures (Wilson cycle: the Atlantic along the Caledonian–Appalachian belt),
  and fragments drift outward from the upwelling, across the old girdle, toward the far side
  where the next assembly gathers (extroversion; Murphy & Nance 2003, *Geology* 31).

### 10.2 Model (`tectonics/sim.rs`)
- **Girdle share** (`landmass_girdle`), per connected landmass, each step: the share of its
  coast within 400 km (mesh hops) of a trench (subducting cell, or an overriding cell of a
  non-collisional convergent boundary) whose outward pulls balance, `(Σ|τ| − |Στ|) / coast`
  with τ the torque of a unit outward pull at each girdled coast cell. Assembled
  supercontinents go from 0 to 0.5–0.8 within ≈ 100 Myr of assembly; dispersed continents
  read 0.3–0.6 (the model's continents carry more trenches than Africa or South America).
- **Rifting rate.** The post-ramp warming term of §9 grows at `(0.35 + 0.65 × girdle)` of its
  old slope: insulation keeps 35 %, the girdle's return flow supplies the rest. This replaces
  the insulation-only term rather than adding to it. Rollback extension multiplies the rate by
  `1 + girdle`. Plates holding part of a supercontinent (≥ 65 % of the continental crust) use
  its assembly time when that is older than their own clock, so rift halves keep rifting on
  the warmed mantle (Pangaea's successive rifts were 20–50 Myr apart).
- **Rift location.** Under girdle tension weak belts (orogens, i.e. old sutures, arcs, rifts,
  crust thicker than 40 km) weigh `0.7 × (1 + girdle)` in a cut's score instead of 0.7.
- **Dispersal flow** (replaces §9's one-off push). A mantle upwelling warms under the current
  supercontinent toward `0.35 + 0.65 × girdle` over 100 Myr and cools as slowly after it
  disperses, staying where the supercontinent last stood. Each plate's continental crust
  moves away from it at `2 cm/yr × strength × sin θ` (θ: angle from the upwelling to the
  plate's continental centroid), the surface flow of a degree-1 cell. A plate carrying the
  whole landmass straddles the upwelling and barely moves (it is stretched instead, via the
  rifting rate); its fragments keep moving apart after they separate, which the 35 Myr push
  did not do. The kinematic share of rollback is this flow: the existing trench-suction force
  is unchanged and nothing else was added.

### 10.3 Variants tried (8 seeds, 3 Gyr)
| Variant | assemblies/Gyr | mean tenure (max) | share assembled | initial tenure α / κ / β / γ / ζ |
|---|---|---|---|---|
| 0.16.4 (before) | 0.96 | 159 (650) | 0.152 | 250 / 330 / 280 / 180 / 120 |
| hazard only (girdle warming + rollback gain), §9 push kept | 1.12 | 241 (1240) | 0.271 | 250 / 330 / 260 / 180 / 120 |
| + continuous outward flow while the landmass is connected | 1.58 | 131 (550) | 0.206 | 270 / 180 / 260 / 180 / 120 |
| same, flow ramped up over 100 Myr after assembly | 1.29 | 156 (490) | 0.201 | 250 / 290 / 330 / 180 / 420 |
| mantle-anchored upwelling, flow ∝ sin 2θ (rest over the girdle) | 1.17 | 103 (250) | 0.120 | 250 / 190 / 190 / 180 / 120 |
| mantle-anchored upwelling, flow ∝ sin θ (degree-1), 400 km distance field | 1.25 | 151 (620) | 0.188 | 120 / 190 / 180 / 190 / 120 |
| **final** (same, girdle reach in mesh hops) | **1.08** | **165 (740)** | **0.178** | **110 / 240 / 200 / 180 / 120** |
| final + keel drag on the flow, 2 cm/yr | 1.08 | 155 (780) | 0.167 | 300 / 260 / 180 / 230 / 190 |
| final + keel drag on the flow, 3 cm/yr | 1.04 | 176 (960) | 0.182 | 180 / 240 / 210 / 180 / 150 |

- The hazard alone left the long tail: traces showed supercontinents rifting every ≈ 20 Myr
  and re-welding 6–40 Myr later (zeta 2140–2760 Myr). The rate was not the bottleneck; the
  halves did not separate.
- Flow tied to the connected landmass stopped once the halves were separated by one ocean
  cell, and fragments recollided (beta 160–320 Myr). Anchoring the upwelling in the mantle
  fixed that. Stopping fragments 90° out (sin 2θ) cut assembly; letting them converge on the
  far side (sin θ) kept it.
- Comparing the instantaneous colliding length with the spreading length in the weld rule
  (instead of the accumulated contact area) stopped real collisions from welding (0.5
  assemblies/Gyr) and was dropped. Faster flow (3 cm/yr) or rollback gain 2 lowered the
  share; insulation share 0.5 gave 1.46/Gyr, tenure 130, share 0.19, within noise of 0.35.
- The two degree-1 rows differ only in how the 400 km reach is measured (the hop count is
  ≈ 10 % cheaper per step than the distance field). The runs are chaotic, so the spread of the
  last four rows (share 0.167–0.188, tenure 151–176, max 620–960) is the noise level of an
  8-seed, 3 Gyr cadence.
- Slowing the flow by continental keel drag, like the mantle drive, was tried to temper
  kepler's sea stand (below). It did not change kepler's ocean age (the collapse happens with
  the flow switched off too), delayed alpha's initial breakup at 2 cm/yr, and at 3 cm/yr
  failed `continent_shape`'s thin-strip bound (0.0427 against 0.042 at 1000 Myr), so it was
  dropped.

### 10.4 Results (final, 0.16.1-r24, girdle breakup iteration)
| 8 seeds, 0–3 Gyr | 0.16.4 | 0.16.5 | Earth |
|---|---|---|---|
| initial supercontinent tenure α / κ / β / γ / ζ | 250 / 330 / 280 / 180 / 120 Myr | **110 / 240 / 200 / 180 / 120 Myr** | 100–250 Myr |
| mean tenure (max) | 159 (650) Myr | 165 (740: delta) Myr | 100–250 Myr |
| assemblies per Gyr per seed | 0.96 | 1.08 | ≈ 1.5–1.7 |
| mean spacing (min) | 825 (300) Myr | 804 (170) Myr | ≈ 600–650 Myr |
| share of time assembled | 0.152 | 0.178 | ≈ 0.25–0.4 |
| fatness while dispersed, min | 0.341 | 0.296 | – |

Per seed (0.16.5): terraforge 0.13, alpha 0.06, kepler 0.23, beta 0.09, gamma 0.11, delta
0.43, omega 0.05, zeta 0.32 of the time assembled. Delta's 740 Myr tenure is a thin, sprawling
supercontinent (fatness 0.27) that breaks to 0.52–0.53 of the crust twice for under 100 Myr
and re-gathers, which the measure counts as one episode. `tests/continent_shape.rs` passes.

**R7 scorecard, 0.16.4 → 0.16.5** (Standard, terraforge / alpha / kepler / beta; per-seed
table in `docs/scorecard.md`): aggregate mean 0.841 → 0.826 at 400 Myr and 0.835 → 0.893 at
2000 Myr. One hard failure: kepler's land at 400 Myr, 23.1 → 15.8 % (fail edge 17.1 %). Its
eustatic high stand after the initial breakup grows from 496 to 805 m: the mean ocean-floor
age drops from 60 to ≈ 31–35 Myr between 120 and 200 Myr, and the same collapse happens with
the dispersal flow switched off and with the supercontinent clock off, so it comes from the
breakup's ridge production under the water-volume sea level (§8), now triggered sooner.
Earth's mean age stayed ≈ 50–60 Myr through Pangaea's breakup (Müller et al. 2008), so this
is a production-rate question for a follow-up. At 2000 Myr kepler has 22.1 % land.

**Relief gate** (`PREVIEW_TERRAIN_ONLY=1`, first `[profile]` line; 0.16.4 → 0.16.5): coast
0–100 km terraforge 253 → 275, alpha 345 → 196, kepler 243 → 291, beta 421 → 302 m (band
250–350); land ≥ 2000 m 10.3 / 5.5 / 15.3 / 8.2 %; peaks 8.10 / 7.03 / 7.68 / 8.51 km; the
interior stands above the coast on all four. Kepler and beta now pass the coast band and alpha
misses it low. Kepler's preview has 14.6 % land (the high stand above).

## 11. Open
- **Ocean depth (≈ 0.7 km deep at 2000 Myr).** Neither sea-level route closes it (§8). The
  missing process is wide, hyperextended passive margins that stay continental (Earth's
  slopes and rises on ≈ 10 km crust), which would also let Earth's 41 % crust fraction work.
- **Relief gate at 0.16.5.** Coast 0–100 km: terraforge 275, alpha 196, kepler 291, beta
  302 m (band 250–350): alpha now misses it low (at 0.16.4 kepler and beta missed). Land
  ≥ 2000 m and peaks pass on all four.
- **Kepler's high stand after its initial breakup (§10.4).** 805 m above the starting level
  and 15.8 % land at 400 Myr (a hard failure of the R7 land metric); the ocean-floor mean age
  falls to ≈ 31 Myr. Earth's stayed ≈ 50–60 Myr through Pangaea's breakup, so ridge
  production right after a breakup is too high. Follow-up.
- **Sea-level drift on long runs.** Sediment filling the basins raises sea level slowly
  (at 2000 Myr six of eight seeds are within 2 points of the setting; zeta is 3 and kepler
  8 points below). On Earth, orogeny and continental
  growth keep freeboard roughly constant; the model's freeboard balance is worth a look once
  R23 (crust recycling) lands.
- **Supercontinent cadence (§10).** Initial breakups are now 110–240 Myr. Assembly is still
  rarer than Earth's (1.1 vs 1.5–1.7 per Gyr) and the share assembled 0.18 (Earth 0.25–0.4);
  some supercontinents re-gather within 100 Myr of breaking up, giving long episodes (delta
  740 Myr). What gathers continents after dispersal (slab pull toward the old girdle, closure
  of the interior or exterior ocean) is the next missing process.
- p99 age at 2000 Myr reaches 271–551 Myr. Some old floor survives in enclosed basins with
  no subduction. A follow-up could revisit passive-margin subduction initiation (≥ 90 Myr
  margins) or add an age-dependent subduction probability (Coltice et al. 2012); this PR
  changes neither.
- R10 (PR #12) re-tunes plate speeds and initial ages. Its √age slab pull now sees true
  ridge-flank ages. Re-measure after both land.
- R13 (PR #2) `*_REF` constants read ridge production. Recalibrate after this lands, since
  production halves.
