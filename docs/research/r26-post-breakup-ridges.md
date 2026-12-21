# R26: ocean-floor production after a supercontinent breakup (`feature/r26-post-breakup-ridges`)

Follow-up 1 of 4 to R24 (PR #16), stacked on `feature/r24-ridge-production`. Engine tag
0.16.3 (branch tag 0.16.0-r26 until merge; the comparisons below are against the pre-R23 base, which called the girdle-pull release 0.16.5).

## 1. Problem

At engine 0.16.5 kepler's starting supercontinent breaks up at ≈ 240 Myr. Its mean ocean-floor
age falls from ≈ 67 to ≈ 32 Myr. Under the water-volume sea level (R24 §8) the sea then stands
805 m above the configured-fraction level, and kepler has 15.8 % land at 400 Myr. That is a hard
R7 failure: the fail edge is 17.1 %. The collapse also happens with the dispersal flow off and
with the supercontinent clock off (R24 §10.4).

Earth's mean ocean-floor age stayed ≈ 50–60 Myr through Pangaea's breakup (Müller et al. 2008,
2016; Seton et al. 2012; Coltice et al. 2012, 2013). New ridges open slowly, at 1–3 cm/yr. The
present production is ≈ 3 km²/yr (Becker et al. 2009), and the median plate speed is ≈ 4 cm/yr
(Zahirovic et al. 2015).

## 2. Measurements (0.16.1-r24, girdle breakup iteration)

`examples/ridge_diag` now also prints:
- `made`: new floor per Myr (cells aged ≤ one step);
- `cons`: consumption (`made` minus the change in ocean area);
- `ocean`: ocean share of the surface;
- `sea`: sea level on the isostasy datum;
- `sc`: whether a supercontinent is assembled.

Areas are scaled to Earth's radius, as means over each interval.

### 2.1 Kepler through the breakup (0.16.1-r24, girdle breakup iteration)

Means over 10-Myr intervals ending at t:

| t (Myr) | young C₀ (km²/yr) | net opening | median speed (cm/yr) | mean age | p99 | sea (m) | assembled |
|---|---|---|---|---|---|---|---|
| 20 | 1.81 | 2.82 | 2.91 | 65.6 | 177 | 351 | yes |
| 100 | 2.86 | 3.92 | 4.04 | 61.1 | 232 | 604 | yes |
| 160 | 3.52 | 4.19 | 7.82 | 47.8 | 259 | 756 | yes |
| 200 | 4.65 | 4.87 | 6.79 | 42.6 | 244 | 845 | yes |
| 230 | 5.78 | 4.07 | 5.28 | 35.4 | 215 | 941 | yes |
| 250 | 4.63 | 3.73 | 4.58 | 32.6 | 176 | 904 | no (broke up at 240) |
| 300 | 3.44 | 3.68 | 2.61 | 45.2 | 188 | 707 | no |
| 400 | 5.02 | 4.80 | 3.73 | 44.1 | 278 | 873 | no |

Terraforge, alpha and beta show the same trend over the same period. Their mean age falls from
≈ 65 to 34–45 Myr by 150–250 Myr, and terraforge has no supercontinent at the time. At 400 Myr
the scorecard's history means are:
- production 3.4–4.1 km²/yr;
- mean age 39–47 Myr;
- median plate speed 3.9–6.1 cm/yr.

### 2.2 What was ruled out

- **Gap accounting.** A synthetic test splits an all-oceanic world at the equator and rotates one
  half about poles at 0–60° latitude. It measures new floor against the plates' opening flux.
  The ratio is 0.97–1.00 at every obliquity up to 60° (new unit test). Oblique and transform
  boundaries do not over-produce.
  - The scheme under-produces at a migrating ridge: when both plates move the same way, the
    gap cells stay fixed until the next resample and the trailing plate overruns them. When
    the ridge migrates at the half rate, 0.46 of the opening survives. This is a known
    numerical bias, not the cause; it is listed as open.
  - Sending gaps on transform-classified boundaries, or a share of the gaps, to `fill_source`
    lowered C₀. But it also cut oblique ridges to 0–66 % of their opening in the synthetic test,
    so it was rejected.
- **Rifts, accretion and drowning.** Over-thinned rift floor becomes new ocean at 0.0–0.4 km²/yr.
  Accreted ocean is 0.03–0.1 km²/yr and drowned crust 0.1–0.3 km²/yr. All are small against
  the 7–10 km²/yr of gap floor.
- **Continental breakup ridges.** New floor beside a plate that is more than 25 % continental
  stays at 0.9–2.2 km²/yr through 0–240 Myr. That is Earth-like: new ridges between continents
  are slow. The rise is between purely oceanic plates, from 1.5 to 6–8 km²/yr.
- **Sea-level bookkeeping.** The mean surface of oceanic crust rises 690 m between 40 and
  240 Myr. Of that, 635 m comes from the GDH1 age-depth relation alone, so the high stand is
  the young ocean floor.

### 2.3 Cause

Production rises as kepler's exterior ocean fills with slab-attached oceanic plates. The
supercontinent's subduction girdle forms (trench cells under continents go from 103 to 376
between 50 and 150 Myr). Nine purely oceanic plates of 2–11 % of the sphere then all move at
7–11 cm/yr, many at the 11 cm/yr angular cap. The ridges between them carry most of the new
floor.

The kinematics divide each plate's force by basal drag only (area + 1.5 × continental area).
A plate's slab pull grows with its trench length and its drag with its area, so the smaller the
slab-attached plate, the faster it moves. Only the cap stops it.

On Earth the speed of slab-attached plates does not depend on their size (Forsyth & Uyeda
1975). Slab pull is balanced largely where it acts: by plate bending at the trench and by the
slab's viscous coupling to the upper mantle (Conrad & Hager 1999). Because the model lacks this
edge resistance, its oceanic plates run at the cap. Production is then ≈ 1.4× Earth's, and
every seed's ocean floor rejuvenates from the steady-state start (mean 60 Myr) toward a mean of
≈ 40–45 Myr. Kepler's girdle phase is the most extreme case, so its sea level rises furthest.
The breakup only coincides with it.

A second, smaller piece: ridge push was a force at divergent boundary cells, the same for a
ridge 1 Myr old as for a mature one. Ridge push is the gravitational sliding of the cooling
lithosphere. It grows linearly with lithospheric age (Turcotte & Schubert 2014 §6.20; Parsons &
Richter 1980) and levels off once the plate is mature, so a young ocean basin barely pushes.
The old rule tripled the global ridge-push term in kepler between 0 and 240 Myr as boundaries
multiplied.

## 3. Changes (`tectonics/sim.rs::update_kinematics`)

1. **Trench resistance.** Each plate's drag adds `400 km / R × Σ trench length`. The trench
   length is the subducting-side boundary cells, √area each. The 400 km is the width of plate
   base whose drag equals the resistance per unit trench. It is the one tuned parameter: the
   smallest width of those tried (§3.1) that cleared kepler's failure. It leaves the median
   plate speed at 3.0–3.9 cm/yr at 400 Myr and 2.8–3.3 at 2000 Myr, below Earth's ≈ 4. Before
   the change the speeds were 3.9–6.1 and 3.6–4.5. Production per unit of plate speed is still
   ≈ 1.3× Earth's (§5), so with this lever alone Earth's production costs some speed.
2. **Ridge push as a body force.** Every oceanic cell pulls its plate down-slope toward older
   floor on the same plate. The force is the gradient of `min(age, 80 Myr) / 80 Myr` times the
   cell area, with the gradient estimated from same-plate oceanic neighbours. Summed across a
   flank it gives the old boundary-length push for a mature ridge, and less while the flank is
   young (new unit test). The constant `k_ridge` is unchanged.

No caps, age resets or timers were added. The 11 cm/yr angular bound is still there.

### 3.1 Variants (Standard, 400 Myr scorecard, terraforge / alpha / kepler / beta)

| Trench resistance width | aggregate | kepler land | kepler anomaly (m) | mean age (Myr) | production (km²/yr) | median speed (cm/yr) |
|---|---|---|---|---|---|---|
| none (0.16.5) | 0.879 / 0.827 / 0.705 / 0.892 | **15.8 %** | 805 | 44 / 39 / 47 / 47 | 4.1 / 4.1 / 4.1 / 3.4 | 6.1 / 4.7 / 4.7 / 3.9 |
| **400 km (chosen)** | 0.782 / 0.881 / 0.803 / 0.763 | 24.7 % | 316 | 49 / 50 / 51 / 60 | 3.4 / 3.7 / 3.7 / 3.0 | 3.9 / 3.9 / 3.6 / 3.0 |
| 800 km | 0.770 / 0.813 / 0.665 / 0.779 | 20.0 % | 932 | 54 / 54 / 48 / 59 | 3.2 / 3.1 / 4.0 / 2.8 | 3.2 / 3.5 / 3.2 / 2.9 |
| 1520 km (both slab faces through the upper mantle) | 0.762 / 0.799 / 0.731 / 0.787 | 23.9 % | 511 | 61 / 62 / 63 / 75 | 2.9 / 2.5 / 2.9 / 2.7 | 2.9 / 3.0 / 2.9 / 2.8 |

- The 1520 km variant gave Earth's production and mean age, but its plates were slower than
  Earth's. It lost most land above 2 km (0.8–3.2 %), and ice cover reached 38–49 % on two seeds.
- At 800 km kepler realized a different history with a 932 m high stand. The runs are chaotic,
  so a single 4-seed scorecard is noisy.
- Two variants without trench resistance changed little (kepler, 400 Myr):
  - slab pull ∝ √(age/80) (R10's weighting): mean age at the breakup 35 instead of 32 Myr;
  - not adding the rift boost to the mantle drive: 38 instead of 32 Myr.

## 4. Results (0.16.1-r24 girdle breakup iteration → 0.16.0-r26)

### 4.1 Kepler through the breakup (`ridge_diag kepler 400 20`)

| t (Myr) | young C₀ | median speed | mean age | p99 | sea (m) |
|---|---|---|---|---|---|
| 20 | 1.81 → 2.22 | 2.91 → 2.91 | 65.6 → 65.8 | 177 → 177 | 351 → 337 |
| 100 | 2.86 → 2.64 | 4.04 → 2.73 | 61.1 → 67.4 | 232 → 237 | 604 → 520 |
| 160 | 3.52 → 3.57 | 7.82 → 5.46 | 47.8 → 44.3 | 259 → 239 | 756 → 732 |
| 200 | 4.65 → 3.78 | 6.79 → 5.17 | 42.6 → 43.7 | 244 → 186 | 845 → 718 |
| 240 | 4.99 → 3.65 | 3.71 → 3.52 | 34.3 → 46.1 | 206 → 196 | 906 → 680 |
| 300 | 3.44 → 4.10 | 2.61 → 2.93 | 45.2 → 47.9 | 188 → 246 | 707 → 727 |
| 400 | 5.02 → 3.75 | 3.73 → 2.26 | 44.1 → 62.0 | 278 → 284 | 873 → 625 |

- The supercontinent breaks up at ≈ 200 Myr instead of 240.
- The sea rises 395 m above its starting level instead of 555 m, and the mean age bottoms out
  at 44 Myr instead of 33.
- Kepler is still the seed with the largest swing: its exterior ocean still spreads at
  3.5–4 km²/yr during the girdle phase.

### 4.2 Scorecard, mean and p99 seafloor age, production

History means from 100 Myr on, terraforge / alpha / kepler / beta:

| Metric | 400 Myr 0.16.5 | 400 Myr r26 | 2000 Myr 0.16.5 | 2000 Myr r26 | Earth |
|---|---|---|---|---|---|
| Aggregate | 0.879 / 0.827 / 0.705 / 0.892 | 0.782 / 0.881 / 0.803 / 0.763 | 0.940 / 0.861 / 0.863 / 0.908 | 0.851 / 0.872 / 0.865 / 0.793 | – |
| Land (%, hard) | 26.5 / 26.0 / **15.8** / 27.2 | 26.7 / 25.3 / 24.7 / 26.7 | 28.6 / 27.9 / 22.1 / 26.2 | 27.1 / 25.6 / 26.2 / 23.2 | 29.1 |
| Largest eustatic anomaly (m) | 141 / 124 / 805 / 103 | 108 / 178 / 316 / 130 | 127 / 140 / 805 / 140 | 176 / 178 / 648 / 190 | ≈ 250 |
| Mean seafloor age (Myr) | 43.8 / 39.1 / 46.5 / 47.1 | 49.3 / 49.6 / 51.2 / 59.8 | 45.3 / 42.3 / 45.9 / 46.3 | 57.3 / 53.8 / 54.2 / 62.5 | 64 |
| p99 seafloor age (Myr) | 219 / 168 / 227 / 235 | 238 / 222 / 239 / 331 | 220 / 223 / 267 / 236 | 324 / 277 / 298 / 317 | 180 |
| Production (km²/yr) | 4.12 / 4.13 / 4.13 / 3.36 | 3.44 / 3.68 / 3.70 / 2.98 | 3.79 / 4.31 / 4.26 / 3.88 | 3.20 / 3.52 / 3.62 / 3.22 | 3.0 |
| Median plate speed (cm/yr) | 6.05 / 4.72 / 4.71 / 3.90 | 3.85 / 3.91 / 3.60 / 3.00 | 3.92 / 4.46 / 3.60 / 3.74 | 3.02 / 3.09 / 3.25 / 2.75 | 4.0 |
| Land ≥ 2 km (%) | 8.73 / 4.21 / 12.2 / 6.44 | 2.58 / 6.80 / 4.02 / 2.93 | 11.6 / 9.67 / 10.3 / 8.65 | 6.00 / 6.40 / 7.54 / 4.42 | 10.4 |
| Mean land elevation (m) | 743 / 591 / 807 / 755 | 555 / 640 / 499 / 634 | 911 / 843 / 787 / 715 | 637 / 716 / 695 / 545 | 790 |

- Means: aggregate 0.826 → 0.807 at 400 Myr and 0.893 → 0.845 at 2000 Myr.
- Kepler's hard failure is gone; there are no hard failures at either time.
- Seafloor ages, production and the triangular age–area fit move toward Earth. Kepler's
  2000 Myr history still has a 648 m stand, during a later assembly.
- What is lost is relief. Land ≥ 2 km, mean land elevation and relief > 1 km fall on most seeds,
  because uplift (crustal thickening, arcs, flat slabs) scales with convergence rate, and the
  median plate now moves at 3.0–3.9 cm/yr instead of 3.9–6.1 (400 Myr) and 2.8–3.3
  instead of 3.6–4.5 (2000 Myr).
- The p99 age rises (old floor in basins without subduction survives longer at lower
  speeds). That is the p99 follow-up the owner already approved.

### 4.3 Relief gate (`PREVIEW_TERRAIN_ONLY=1`, first `[profile]` line)

| Seed | coast 0–100 km 0.16.5 → r26 | land ≥ 2000 m | peak |
|---|---|---|---|
| terraforge | 275 → 185 m | 10.3 → 3.4 % | 8.10 → 7.58 km |
| alpha | 196 → 237 m | 5.5 → 8.1 % | 7.03 → 8.58 km |
| kepler | 291 → 201 m | 15.3 → 5.0 % | 7.68 → 7.74 km |
| beta | 302 → 218 m | 8.2 → 3.9 % | 8.51 → 7.31 km |

- All four seeds now miss the 250–350 m coast band, low. At 0.16.5 only alpha missed.
- Mean coast over 8 seeds (adding gamma / delta / omega / zeta: 295 / 263 / 313 / 236 →
  288 / 227 / 230 / 245 m): 271 → 229 m.
- Peaks pass. The interior stands above the coast on all seeds.

### 4.4 Supercontinent cadence (`examples/supercontinent_cycle`, 8 seeds × 3 Gyr)

| | 0.16.5 | r26 | Earth |
|---|---|---|---|
| initial tenure α / κ / β / γ / ζ | 110 / 240 / 200 / 180 / 120 Myr | 250 / 200 / 210 / 180 / 330 Myr | 100–250 Myr |
| assemblies per Gyr per seed | 1.08 | 0.92 | ≈ 1.5–1.7 |
| mean tenure (max) | 165 (740) Myr | 135 (400) Myr | 100–250 Myr |
| mean spacing (min) | 804 (170) Myr | 713 (170) Myr | ≈ 600–650 Myr |
| share assembled | 0.178 | 0.123 | ≈ 0.25–0.4 |
| dispersed fatness, min | 0.296 | 0.339 | – |

Slower plates gather continents less often. R28 (re-gathering of dispersed continents) is the
approved follow-up for assembly frequency. Zeta's initial supercontinent now lasts 330 Myr.
`tests/continent_shape.rs` passes.

## 5. Open

- **Relief at slower plate speeds (owner decision).** The relief engine was calibrated with
  the 0.16.5 speeds. At 3–3.9 cm/yr the coast band and land above 2 km fall short. The missing piece is probably how uplift and erosion scale with
  convergence rate: Earth builds the Himalaya at 4–5 cm/yr. This needs its own calibration pass.
- **Kepler's girdle phase.** The sea still rises ≈ 400 m during kepler's assembled phase. The
  exterior ocean spreads more slowly now, but the girdle geometry makes every plate
  converge on the supercontinent. R27 (trench rollback, back-arc basins) and R25 (subduction
  initiation) change that geometry; re-measure after them.
- **Migrating ridges** keep only part of their opening between resamples (0.46 of it when the
  ridge moves at the half rate; §2.2). Fixing the bias would raise production, so it should be
  done together with any recalibration.
- **R10 (PR #12)** re-weights slab pull by √age and caps RMS speeds. Its slab weighting stacks
  with the trench resistance here (both slow plates), so re-measure the median speed when both
  land.
- **Production per unit of plate speed.** At 2000 Myr 0.16.5 had Earth's median speed
  (3.6–4.5 cm/yr) but 1.3–1.4× Earth's production. The model's plates open more ridge per cm/yr
  of motion than Earth's. One candidate is the per-plate random mantle drive: an independent
  random walk on every plate (≈ 2 cm/yr) opens ridges between neighbors that slab pull alone
  would move together. Earth's basal tractions are coherent at large scales. See §5.1.
- **R13** `*_REF` constants read ridge production. Production drops another ≈ 15 %; recalibrate
  after the open PRs merge (owner decision already taken).

### 5.1 Exploratory: a weaker random drive (not adopted)

One run per seed (`ridge_diag … 400 40`). The trench resistance is off, and the drive's
random-walk step and its reorganization redraws are halved (the initial drive is unchanged):

| Seed | mean age, minimum → at 400 Myr | young C₀ at 160–400 Myr | median speed at 160–400 Myr |
|---|---|---|---|
| kepler | 45 → 66 Myr (0.16.5: 33 → 44) | 3.0–4.1 km²/yr | 0.7–4.8 cm/yr |
| terraforge | 50 → 50 Myr (0.16.5: 40 → 42) | 3.1–3.7 km²/yr | 2.5–5.9 cm/yr |

For seafloor age this does about as much as the trench resistance, and the plates may keep more
speed. The physical version would replace independent random drives with a large-scale,
coherent basal traction from the mantle flow. That is a bigger change to the kinematics, and the
owner should decide on it before it is built and gated.
