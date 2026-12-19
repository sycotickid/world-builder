# R10: plate speed limits, √age slab pull and seafloor-age diagnostics — design note

Status: implementation-ready design (Dec 2026). Branch `feature/r10-plate-speeds`,
`ENGINE_VERSION` 0.15.10. Effort S. Base it on master after the continent fix merges. Never
merge; the owner reviews.

## 1. Problem
`tectonics/sim.rs::update_kinematics`:
- clamps every plate's **angular** speed to `vmax = cm(11 · mantle_heat)`, whatever its
  continental fraction;
- weights slab pull linearly with age: `0.5 + 0.5 · min(age, 120)/120`;
- has no seafloor-age or plate-speed diagnostics.

Also:
- `tectonics/init.rs` (≈ l. 380) gives the initial ocean floor a **uniform** age of 10–160 Myr, a
  rectangular age–area distribution. Earth's is triangular. A 400 Myr default history may still
  remember it, and older floor is deeper (R8).
- SPEC §6.2 step 7 says "crust older than ≈ 180 Myr is preferentially subducted". The code has no
  hard 180 Myr rule. Subduction polarity takes the older side (`classify_boundaries`), and
  subduction starts at passive margins older than 90 Myr (`plate_events`). The maximum age is
  already emergent but unmeasured. Fix the SPEC wording.

## 2. Physics
- **Speed limits.** Zahirovic, Müller, Seton & Flament 2015, *EPSL* 418:40,
  [doi:10.1016/j.epsl.2015.02.037](https://doi.org/10.1016/j.epsl.2015.02.037), use RMS speeds
  over 200 Myr:
  - median 4 cm/yr; global RMS 5–10 cm/yr; continental plates ≈ 3 cm/yr;
  - plates < 50 % continental reach ≈ 20 cm/yr (India 15–19 cm/yr in pulses);
  - plates > 50 % continental do not exceed ≈ 10 cm/yr;
  - plates with > 25 % craton have a median of 2.8 cm/yr;
  - oceanic plates move 2–3× faster than continental ones.
- **Driving forces.**
  - Slab pull dominates (Forsyth & Uyeda 1975, *GJRAS* 43:163; Conrad & Lithgow-Bertelloni 2002,
    *Science* 298:207).
  - Slab negative buoyancy scales with lithosphere thickness ∝ √age, flattening near 80 Myr like
    the depth–age curve (Parsons & Sclater 1977). It is not linear in age.
  - Fast plates have a large subducting share of their perimeter.
- **Seafloor age structure.**
  - Area per unit age dA/dt = C₀(1 − t/t_m), a triangle (Parsons 1982, *JGR* 87:289,
    [doi:10.1029/JB087iB01p00289](https://doi.org/10.1029/JB087iB01p00289)).
  - C₀ ≈ 3 km²/yr and t_m ≈ 180 Myr (Becker et al. 2009, *EPSL* 278:233, from the Müller et al.
    2008 age grid *(DOI to verify)*).
  - The mean age is 64.2 Myr (Seton et al. 2020, *G³*).
  - In convection models with plates the distribution swings between triangular and rectangular,
    and production varies up to 2× (Coltice et al. 2012, *Science* 336:335).

## 3. Design

### 3.1 Diagnostics first (no output change; commit 1)
Add to the R7 `HistoryTrace` (`scorecard.rs`), computed per sampled frame on the history mesh:
- `SeafloorAge`:
  - area-weighted histogram of oceanic crust age (10 Myr bins, integer bins, fixed-order sums);
  - mean and 99th-percentile age;
  - triangle fit (OLS of bin area against bin age → C₀, t_m, R²).
- `production_km2_per_yr`: oceanic area whose age is < dt at the frame, ÷ dt, scaled by
  (R⊕/r)² for other radii.
- `PlateSpeeds`: per alive plate, the RMS surface speed (below), its continental fraction, and the
  area-weighted median.
Report the means over frames ≥ 100 Myr (skip `SETTLE_MYR`) as metrics:

| Metric id | Earth | Good band | Fail edge |
|---|---|---|---|
| `seafloor_age_mean_myr` | 64 (Seton 2020) | 50–75 | 30 / 110 |
| `seafloor_age_p99_myr` | ≈ 180 | 150–220 | 90 / 350 |
| `seafloor_triangle_r2` | > 0.8 | ≥ 0.7 | ≤ 0.3 |
| `ocean_production_km2_yr` | 3 (×(r/R⊕)²) | 2–6 | 0.8 / 12 |
| `plate_speed_median_cm_yr` | 4 | 3–6 | 1.5 / 12 |
| `plate_speed_cont_max_cm_yr` (plates > 50 % continental) | ≤ 10 | ≤ 10 | ≥ 16 |

Commit 1 lands the numbers for master behaviour in the PR body, so the kinematics changes can be
judged against them.

### 3.2 RMS speed and a continental-fraction cap (`update_kinematics`)
- A plate rotating at ω about its pole has surface speed |ω|·R·sin θ at angular distance θ from
  the pole. Its RMS speed is `v_rms = |ω| · R · sqrt(1 − ŵᵀ M ŵ / A)`, where `M = Σ a_c p_c p_cᵀ`
  is the plate's area-weighted second moment (a 3×3 sum accumulated in the existing per-cell loop,
  cell order) and A its area.
- Cap: `v_cap = mantle_heat · (20 − 10 · smoothstep(0.25, 0.5, cf))` cm/yr, applied to v_rms by
  scaling ω: `|ω| ≤ v_cap / (R · rms_sin)`, with `rms_sin` floored at 0.3 so a tiny plate around
  its own pole is not unbounded.
- Keep `vmin = 0.3 cm/yr`.
- Optional (behind a constant, default on): plates whose craton share exceeds 25 % get
  `v_cap · 0.8`.

### 3.3 Slab pull ∝ √age
- Replace `slab_age = 0.5 + 0.5·min(age,120)/120` with
  `slab_w = sqrt(min(age, 80)/80)` (`math::sqrt`).
- Young slabs pull less than today (0 at the ridge, against 0.5 today) and old slabs about the
  same. To hold the global median speed, re-tune `k_slab` (`cm(4.5)·mh`) using commit 1's
  `plate_speed_median_cm_yr`. Expect ≈ cm(5.0).
- Optional: scale slab torque by the plate's subducting-perimeter fraction^0.5 (Forsyth–Uyeda
  correlation). Only if the speed–trench correlation in the diagnostics is flat.

### 3.4 Triangular initial ages (`init.rs`)
- Replace `age = 10 + 150·v` with the inverse CDF of the triangle on [0, t_m], t_m = 180:
  `age = t_m · (1 − sqrt(1 − v))`. Keep the same counter-hash draw `v`, so nothing else moves.
  Mean 60 Myr instead of 85.
- Measured effect on R8's depth: mean age 85 → 60 Myr shallows the abyss by ≈ 100–200 m before
  the history even starts.

### 3.5 SPEC
Change §6.2 step 7 to describe the emergent ageing (older side subducts; initiation at old passive
margins) and the new diagnostics.

## 4. Determinism
- The cap and slab weight are pure arithmetic. The second moment is summed in cell order in the
  existing sequential loop.
- The histogram uses integer bins and sequential f64 sums.
- No new random draws. `init.rs` reuses the existing draw. Output changes: `ENGINE_VERSION`
  0.15.10, re-bless goldens.

## 5. Expected scorecard movement
- New metrics above hit their bands on ≥ 3 of 4 seeds.
- `mean_ocean_depth_m` falls 50–200 m (younger floor; stacks with R8).
- Continent-health metrics unchanged within noise (`crust_drift`, `crust_median_km`). Slower
  continental plates should if anything reduce shearing of continents.

## 6. Tests
- Unit: `v_rms` of a synthetic cap plate around its pole versus an equatorial band matches the
  analytic rms sin θ (±2 %).
- Unit: the cap holds — a plate with cf = 0.8 and huge forces ends at ≤ 10 cm/yr RMS × mh.
- Unit: triangular init has a mean of 60 ± 2 Myr over 40 k draws.
- History (Draft, 1000 Myr, 2 seeds, ignored): `seafloor_age_mean_myr` 50–75, `p99` 150–220, no
  plate > 50 % continental above 10 cm/yr in any frame.
- Goldens, `continent_shape`, relief gate.

## 7. Risks
- **Continental collisions get slower,** so supercontinent assembly may take longer. Watch
  `crust_largest_share` and R19's assembly count. The continent fix's shape regulators are tuned
  to today's speeds.
- **Faster oceanic plates** need more substeps (`nsub` in `step` uses `max_w`), so the history
  stage gets slower. Measure the Draft history time (budget +10 %).
- **The R13 carbon cycle (PR #2)** reads ridge production. Production changes with speeds, so
  recalibrate `*_REF`.
