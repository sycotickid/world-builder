# R24: ocean-floor production and seafloor age — diagnosis and fix

Status: implemented on `feature/r24-ridge-production` (Dec 2026), `ENGINE_VERSION` 0.15.26,
SPEC v0.4.26. Research PR: never merged by an agent; the owner reviews.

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

## 6. Open
- **Continent compactness.** `tests/continent_shape.rs` fails: terraforge's crust fatness at
  2000 / 3000 Myr is 0.28 / 0.31, below the 0.42 minimum. `longrun` fatness at 1000 / 2000 /
  3000 Myr is terraforge 0.63 / 0.29 / 0.31, alpha 0.34 / 0.63 / 0.62, kepler
  0.52 / 0.52 / 0.54 and beta 0.44 / 0.65 / 0.61; the continent fix gave 0.45–0.70. The low
  values are supercontinent episodes: one block, largest share 0.99, IPQ ≈ 0.03. Without the
  boundary churn, which used to re-create ocean floor at trenches, oceans between converging
  continents close and continents assemble more often. The owner must decide between
  re-baselining the test for a supercontinent cycle (R19) and making assemblies compact.
- Merge order with R8 (PR #6): depth needs GDH1 once floor ages are right.
- p99 age at 2000 Myr reaches 271–551 Myr. Some old floor survives in enclosed basins with
  no subduction. A follow-up could revisit passive-margin subduction initiation (≥ 90 Myr
  margins) or add an age-dependent subduction probability (Coltice et al. 2012); this PR
  changes neither.
- R10 (PR #12) re-tunes plate speeds and initial ages. Its √age slab pull now sees true
  ridge-flank ages. Re-measure after both land.
- R13 (PR #2) `*_REF` constants read ridge production. Recalibrate after this lands, since
  production halves.
