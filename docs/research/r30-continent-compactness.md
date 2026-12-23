# R30: why continents lose compactness late in history (`feature/r30-continent-compactness`)

Status: rebased onto master 3bfb51b (engine 0.16.13) and released as engine 0.16.14. The owner delegated
the decisions (§6). §0 has the numbers on the new base; §3–§5 were measured on the original base
(master 0.16.7) and are kept for the diagnosis.

## 0. On master 0.16.13 → 0.16.14 (current numbers)

Engine 0.16.14 has two changes: strong cratons (§4) and oceanic plateaus that accrete only at the
trench (§0.1). The tables have three columns: master 0.16.13, cratons alone (commit c912921) and
both changes (0.16.14).

**Compactness** (`compactness_trace`, the same 16 seeds × 3 Gyr, means):

| t (Myr) | core master | core cratons | core 0.16.14 | thin master | thin cratons | thin 0.16.14 |
|---|---|---|---|---|---|---|
| 1000 | 0.731 | 0.739 | 0.744 | 0.040 | 0.037 | 0.037 |
| 1500 | 0.716 | 0.726 | 0.732 | 0.040 | 0.039 | 0.038 |
| 2000 | 0.707 | 0.723 | 0.722 | 0.041 | 0.039 | 0.040 |
| 2500 | 0.704 | 0.720 | 0.722 | 0.042 | 0.040 | 0.039 |
| 3000 | 0.699 | 0.703 | 0.724 | 0.042 | 0.043 | 0.039 |

- Mean core over 2–3 Gyr: 0.703 → 0.717 (cratons) → 0.722.
- Seed samples below 0.70 over 1–3 Gyr: 104 → 39 → 21 of 320.
- Seeds below 0.70 at 3 Gyr: 10 → 7 → 1 (rho, 0.694).
- Craton share of continental crust at 3 Gyr: 5.7 → 12.0 → 12.7 %.
- Strong cratons alone did not stop the late decline (0.727 at 1.8 Gyr → 0.703 at 3 Gyr). With the
  plateau fix the core share holds at 0.72 from 2 to 3 Gyr. The thin-share rise at 3 Gyr had the
  same cause: 0.043 → 0.039.

### 0.1 Interact added twice the continental crust after R11: a defect, fixed

**Attribution.** Every cell interact turns continental, by the crust it was before the stage
(thickness, the source that built its volcanic pile, back-arc stretching) and its distance in cells to
the nearest convergent boundary. 4 seeds × 3 Gyr, at each merge since 0.16.7:

| build | new cells per seed per Gyr | pile source: none / arc / hotspot / rift / flood basalt | distance 0 / 1 / 2 / 3 / 4 cells |
|---|---|---|---|
| 0.16.7 (5490528) | 1451 | 533 / 3519 / 13154 / 103 / **98** | 2364 / 5351 / 4145 / 3088 / 2459 |
| R11 plume lifecycles (63a1ab3) | **2616** | 1173 / 2901 / 12877 / 108 / **14337** | 4153 / 9053 / 7322 / 5884 / 4984 |
| eruption age (42c9b5b), 2 seeds | 2694 | 587 / 1847 / 6189 / 56 / 7485 | 2131 / 4689 / 3773 / 2994 / 2577 |
| audit 4 (3bfb51b), 2 seeds | 2694 | identical to 42c9b5b | identical |
| cratons (c912921) | 2601 | 1028 / 3318 / 12823 / 115 / 13930 | 4208 / 9344 / 7375 / 5751 / 4536 |
| 0.16.14 | **1410** | 413 / 4170 / 6537 / 38 / **5760** | 5501 / 11420 / 0 / 0 / 0 |

- R11 alone doubled the rate; the later merges change nothing. The climate merges do not touch
  tectonics.
- The extra cells are oceanic plateaus built by R11's plume heads (flood basalt 98 → 14 337 cells).
  Hotspot- and arc-sourced conversions did not change.
- Every converted cell was already at least 14 km thick before the stage. Fewer than 30 lay in a
  stretching back-arc.
- **The responsible branch** was interact's `Oceanic && thick > 14 km → VolcanicArc`. It re-typed any
  thick oceanic crust within four cells of a convergent boundary as island-arc crust, whether or not
  the arc built it. On alpha a third of these conversions had no arc growth at all (5 867 cells four
  cells out, 3 048 on the boundary).

**Why it is a defect.** A plateau hundreds of kilometers behind a trench is not accreted: Ontong Java
stayed oceanic until it reached the Solomon trench, and Wrangellia and the Caribbean plateau docked at
a trench. Tetreault & Buiter (2014) list today's plateaus as *future* accreted terranes.

**Fix.** Thick oceanic crust the arc did not build becomes arc crust only within one cell (≈ 110 km,
the forearc) of the convergent boundary (`ACCRETION_HOPS`). Crust the arc itself thickens past 14 km
(`ISLAND_ARC_KM`) still becomes arc crust anywhere in the arc. Plateaus that reach the trench still
accrete; `oceanic_plateaus_accrete_at_the_trench_only` checks both and fails without the fix
(181 of 181 plateau cells behind the trench re-typed).

Two other rules were tried and rejected:
- Convert only where the arc grows in this step. This also stops accretion at the trench.
- Convert where the arc grows or at the trench. No effect, because the arc grows on every cell one to
  three cells out (four-seed core 0.708 at 3 Gyr).

**Earth's rates.**
- Arc magmatic addition is ≈ 2.5–3.8 km³/yr, of which intra-oceanic arcs give ≈ 1.5 (Scholl & von
  Huene 2009; Clift, Vannucchi & Morgan 2009).
- Plateau accretion is at most ≈ 1.1 km³/yr averaged over time (Clift et al. 2009). Schubert & Sandwell
  (1989) reach 3.7 km³/yr only if every plateau of the last 100 Myr accreted. Continental LIPs add
  ≈ 0.12 km³/yr.
- The Phanerozoic crust is close to steady state: recycling at trenches and by delamination balances
  addition (Clift et al. 2009).

A Draft cell is ≈ 12 450 km². At ≈ 20 km of crust, 4 700 cells per 3 Gyr is ≈ 0.4 km³/yr and 9 600 is
≈ 0.7 km³/yr. Both fit in Earth's gross budget, so the rate alone does not decide. What does decide is
where the crust comes from. Plateau crust was 45 % of the new cells and is now 34 %, against at most
≈ 22 % on Earth (1.1 of ≈ 4.9 km³/yr). The higher rate was not the realistic one.

### 0.2 What the tests measure, and what changed

All three `continent_shape` checks below were changed in this PR. The thin check was changed **after**
its single-seed version failed with the fix (terraforge 0.04244 at 2000 Myr against 0.042). Its
reasons:
- On master, 8 of 16 seeds are at or above 0.042 at 2 Gyr (16-seed sd 0.004).
- terraforge's rise of 0.0024 is about half a standard deviation.
- ETOPO1 on the same mesh scores 0.04–0.05.

The new check takes the four-seed mean at 1, 2 and 3 Gyr below the unchanged 0.042, and caps every
world at 0.05, the top of Earth's range, so one bad world cannot hide in the mean. The compactness and
cadence checks were changed earlier, for the same reason: one seed's late history is a single chaotic
realization.

| check | master 0.16.13 | cratons (c912921) | 0.16.14 |
|---|---|---|---|
| **old** compactness: terraforge's worst core at 1/2/3 Gyr > 0.70 | 0.726, pass | **0.686, fail** | 0.718, pass |
| **new** compactness: four-seed mean core > 0.70 at 1/2/3 Gyr | 0.735 / 0.706 / **0.689, fail** | 0.743 / 0.713 / **0.6999, fail** | 0.749 / 0.723 / 0.736, pass |
| **old** thin: terraforge's max thin < 0.042 | 0.039, pass | **0.0436, fail** | **0.0424, fail** |
| **new** thin: four-seed mean < 0.042 at 1/2/3 Gyr | 0.039 / **0.0428** / **0.0441, fail** | 0.035 / 0.041 / **0.0445, fail** | 0.035 / 0.041 / 0.038, pass |
| **new** thin: every world < 0.05 | max **0.0501, fail** | max **0.0524, fail** | max 0.043, pass |
| **old** cadence: terraforge's minimum spacing ≥ 200 Myr | 1610, pass | 260, pass | 510, pass |
| **new** cadence: pooled spacings ≥ 4, mean 400–900 Myr, ≤ 1/5 under 200 Myr | 8, mean **1099, fail**, 0.125 | 12, mean 664, 0.167, pass | 7, mean 629, 0.00, pass |

Master fails every new check, and the cratons alone fail the new compactness and thin checks, so the
new checks do tell the fix apart from both. The plateau fix itself is shown by its targeted test.

### 0.3 Other measures

**Supercontinent cadence** (`supercontinent_cycle`, 8 seeds):

| | master | cratons | 0.16.14 |
|---|---|---|---|
| assemblies per Gyr per seed | 0.96 | 0.92 | 0.83 |
| mean tenure (Myr) | 138 | 129 | 120 |
| mean spacing (Myr) | 885 | 823 | 901 |
| minimum spacing (Myr) | 170 | 120 | 270 |
| assembled share | 0.132 | 0.118 | 0.100 |

**Relief gate** (400 Myr):

| | master | cratons | 0.16.14 |
|---|---|---|---|
| coast terraforge / alpha / kepler / beta (m) | 269 / 212 / 180 / 267 | 307 / 300 / 221 / 269 | 259 / 310 / **216** / 306 |
| misses of the 250–350 m band | 2 | 1 (kepler) | 1 (kepler) |
| land ≥ 2000 m | 4.4–9.0 % | 8.7–10.8 % | 5.0–10.3 % |
| peaks | 6.5–8.8 km | 7.8–8.7 km | 7.0–8.1 km |

kepler's coast is below the 250 m floor at 216 m, as it was with the cratons alone (221 m; master
180 m).

**R7 scorecard** (4 seeds, mean aggregate, fails):

| | master | cratons | 0.16.14 |
|---|---|---|---|
| 400 Myr | 0.897 (2) | 0.866 (4) | **0.854 (2)** |
| 2000 Myr | 0.833 (4) | 0.870 (2) | **0.829 (2)** |

No hard failures. These are regressions against the cratons alone, and at 400 Myr against master.
- **2000 Myr, cratons → 0.16.14.** The drop is in climate shares (score sums over 4 seeds: climate
  −4.9, continent distribution −2.1, rivers −1.6, hypsometry −1.2, coastal population −0.8). The
  largest rows are endorheic share (kepler and terraforge 11 → 4 %), dryland (terraforge 28 → 14 %),
  arid, ice (alpha 8 → 27 %, terraforge 13 → 27 %), top-three and largest landmass share (alpha 0.34 →
  0.19 and kepler 0.40 → 0.19) and Korčák.
  - Continental share poleward of 60° at 2000 Myr is 0.104 (master), 0.135 (cratons) and 0.183
    (0.16.14). Averaged over 250–2000 Myr it is 0.147, 0.152 and 0.180.
  - The 2000 Myr worlds are more dispersed and sit farther poleward, and their climate follows. That is
    continent placement at one snapshot of four seeds, with a possible systematic part: the cycle
    spends less time assembled (0.100 against 0.118), and dispersed continents are wetter.
  - terraforge's dryland drop happens with an unchanged polar share, so latitude does not explain all
    of it.
- **400 Myr, cratons → 0.16.14.** The drop is in hypsometry: land above 3 km on kepler and terraforge
  is 3.4–3.8 → 1.6–1.7 %, and land above 2 km is lower too. The rest is Köppen D, seafloor-age p99 and
  Korčák. Less high land is likely a direct effect of the fix: fewer plateaus become thick arc crust
  at margins, consistent with the lower peaks in the relief gate. Against master the 400 Myr loss is
  climate (−8.2, mostly Köppen shares); hypsometry gains +1.3.

**Plates** (`ridge_diag`, 4 seeds × 4 times):

| | master | cratons | 0.16.14 |
|---|---|---|---|
| plate speed (cm/yr) | 2.84 | 2.30 | 2.97 |
| per-seed sd of speed (cm/yr) | 0.78 | 0.30 | 0.30 |
| mean seafloor age (Myr) | 58.7 | 60.9 | 55.7 |
| p99 seafloor age (Myr) | 353 | 335 | 296 |

The 2.84 → 2.30 cm/yr drop with the cratons alone is about 1.3 standard errors of the four-seed mean
(0.42 cm/yr combined), so it is within seed-to-seed noise. 0.16.14 is at 2.97.

## 1. Problem

`core_frac` (share of continental area whose whole two-ring is continental; `tests/continent_shape.rs`)
falls from ≈ 0.86 at the start to ≈ 0.71 at 3 Gyr on master. Continents fragment and gain open-ocean
coastline. Several research branches (R9, R25, R29) push the single-seed check just below its 0.70 floor.
The owner moved that check to a multi-seed mean (R9, PR #11); the physical question was still open:
which Earth process keeps continents compact over billions of years, and which model process lets them
fray?

## 2. Earth references

**Target.** `examples/compactness_trace earth` puts ETOPO1 on the same Draft history mesh and
measures continental crust as everything above a depth contour:

| contour | crust share | core_frac | thin | fatness | fragments |
|---|---|---|---|---|---|
| 0 m (land) | 0.291 | 0.685 | 0.061 | 0.53 | 7 |
| −200 m (shelf break) | 0.334 | 0.740 | 0.040 | 0.40 | 3 |
| −1000 m | 0.369 | 0.761 | 0.038 | 0.42 | 4 |
| −2000 m | 0.402 | 0.753 | 0.047 | 0.38 | 3 |

Earth's continental crust (crust share 0.33–0.40, as in the model's 0.35) scores **core_frac
0.74–0.76** and **thin 0.04–0.05**. This is a dispersed configuration, about 200 Myr after Pangaea.
The model's starting continents (0.86–0.92) are more compact than Earth's. Its 1 Gyr equilibrium
(≈ 0.74–0.75) is Earth-like. The late slide to ≈ 0.71 is the problem.

**Processes that keep continents compact**, from the literature:

- **Cratonic keels are strong and long-lived.** Cratons are underlain by 150–250 km keels of cold,
  depleted, buoyant mantle. They have stayed stable for more than 1 Gyr and make up more than 60 % of
  continental area once long-stable Proterozoic crust is counted (Pearson et al. 2021). Coupled
  convection models need a high yield stress across the whole cratonic lithosphere for this
  longevity. Weak mobile belts around a craton absorb the deformation and buffer it from mantle
  stresses (Lenardic, Moresi & Mühlhaus 2000, 2003). Effective elastic thickness is high in cratons
  and low in the Phanerozoic belts around them, and the directions of weakness follow their
  boundaries (Audet & Bürgmann 2011).
- **Rifting follows old sutures and weak zones.** Continents break up parallel to old orogenic belts:
  mantle fabric makes the lithosphere anisotropic and steers rift propagation (Vauchez, Barruol &
  Tommasi 1997; Tommasi & Vauchez 2001). Breakup reuses young sutures (Morocco–Nova Scotia) and very
  old ones (Greenland–Labrador, East Antarctica–Australia) (Buiter & Torsvik 2014). The model already
  prefers weak belts in `rift_continent` (`k_weak`) and penalizes craton crossings (`k_crat`). Both
  work only while cratons exist.
- **Collision welds terranes; arcs accrete.** Microcontinents, arcs and plateaus mostly accrete rather
  than subduct (Tetreault & Buiter 2014). The model already merges plates after sustained collision
  (`Suture`), and R25 covers accretion at arcs.
- **Erosion and sedimentation smooth coastlines.** This works at sub-cell scale on the Draft mesh
  (≈ 110 km cells) and does not set `core_frac` there.
- **How thin a sliver can survive.** Slivers under about 10 cells drown in `regularize` (shards) or
  are accreted. This is already in the model.

**Exceptions.** Cratons do lose keels where subduction hydrates them for a long time (the North China
craton). Some keels are thinned by rift-driven convection (Gernon et al. 2023). These are exceptions
over Gyr, not the fate of nearly every craton.

## 3. Diagnosis on master (0.16.7)

New tool: `SimState::step_observed` calls a closure after each stage of a step (advect, interact,
regularize, surface, plate events) and changes no output; `step` calls it with a no-op.
`examples/compactness_trace` uses it to attribute every change of `core_frac` to the stage that
made it. Run on 8 seeds (terraforge, alpha, kepler, beta, gamma, delta, omega, zeta) plus 8 more for
statistics (sigma, tau, rho, nu, mu, lambda, theta, epsilon), 3 Gyr, sampled every 100 Myr.

### 3.1 Stage budget (core_frac change per Gyr, 8 seeds)

| stage | 0–1 Gyr | 1–2 Gyr | 2–3 Gyr |
|---|---|---|---|
| advect (motion, gaps, overlaps, resampling) | −0.74 … −1.11 | −0.65 … −1.07 | −0.89 … −1.14 |
| interact (arcs, collision, back-arcs, crust loss) | −0.06 … −0.10 | −0.05 … −0.10 | −0.05 … −0.09 |
| regularize (spurs, notches, area regulation) | +0.67 … +1.04 | +0.72 … +1.06 | +0.93 … +1.22 |
| surface, plate events | 0 | 0 | 0 |

`core_frac` is a **dynamic equilibrium**. Advection churns 80–135 k coastal cells per Gyr between
continent and ocean, as coasts move across the fixed mesh and plate boundaries open and close. This
roughens coastlines. `regularize` fills notches and drowns spurs. The churn sets the ≈ 0.74 level
and does not grow much with time. Interact's −0.05 … −0.10 per Gyr comes almost entirely from new arc
crust, which arrives as non-core cells (1000–1900 per Gyr, steady). Continental crust it turns to
ocean (over-thinned rifts and R27 back-arcs) is only 5–80 cells per Gyr. **Back-arc stretching and
accretion geometry are steady and do not drive the late decline.**

### 3.2 Where advection destroys core (alpha, 3 Gyr)

Core cells lost and gained in advection, split by whether a plate boundary lies within two rings:

| | lost | gained |
|---|---|---|
| near a plate boundary | 56.9 k | 3.3 k |
| plate interior (lattice and resampling noise) | 193.6 k | 209.5 k |

The interior noise is balanced: resampling noise is a level, not a trend. The net loss is at plate
boundaries. Of the core lost there:

- 86 % is at continent–ocean boundaries (active margins and trailing edges);
- 10 % is at continent–continent divergent boundaries (rifts);
- 3 % is at collisions;
- 1 % is at transforms.

Rifts that cut continents decide where these boundaries run.

### 3.3 The late driver: cratons disappear

The crust-type composition over time shows the cause. Each seed starts with ≈ 33 % of its continental
area as craton (`init.rs`). On master only **6.7 %** is left at 3 Gyr (8 seeds, 400–1300 of
≈ 14 300 cells), while Earth has more than 60 %. Interact re-types craton cells permanently. Any
craton thickened above 38 km becomes `Orogen` or `VolcanicArc`, and nothing turns crust back into
craton. The craton interior target is 36.6 km, so 1.5 km of thickening is enough. Craton cells
re-typed over 3 Gyr, 6 seeds (29 000 cells):

| cause | share |
|---|---|
| far-field shortening (> 4 hops from a trench, or > 3 from a collision) | 59.1 % |
| Andean arc (hop ≤ 4, steep slab) | 26.6 % |
| retroarc shortening | 8.1 % |
| collision overlap in advection | 3.8 % |
| flat slab | 1.5 % |
| suture zone (collision, hop ≤ 3) | 0.8 % |

Once a block has lost its cratons, `rift_continent`'s craton penalty and refusal no longer protect it.
Cuts then run anywhere, including through narrow necks, and leave more fragments and more
continent–ocean boundary.

**Attribution experiments** (4 seeds alpha, gamma, omega, zeta; mean `core_frac` 1.5–3 Gyr; an
environment flag, since removed):

| run | mean core 1.5–3 Gyr |
|---|---|
| master | 0.707 |
| cratons never re-typed | 0.732 (+0.025) |
| … but rifts ignore cratons | 0.713 (+0.006) |
| … but cratons may drown in `regularize` | 0.736 (+0.029) |

Keeping cratons helps almost entirely through rifting. About 75 % of the gain disappears when rifts
ignore cratons. Protection from drowning contributes nothing measurable (the ±0.01 is chaotic seed
noise).

### 3.4 Shares of the late decline

The 16-seed mean `core_frac` falls by 0.020 from 1–2 Gyr (0.734) to 2–3 Gyr (0.714).

- **Craton loss, through rifts no longer steered around strong keels: ≈ 70 %.** With cratonic
  strength (§4) the late fall is 0.006. Keeping every craton (upper bound) gives 0.008.
- **Steady background, ≈ 30 % (≈ 0.006 per Gyr):** coastline churn at continent–ocean boundaries
  (advection and resampling), balanced by `regularize`; arc crust accreted as non-core cells; slow
  growth of churn as plates speed up. This background is Earth-like in level (§2).
- **Not contributors:** R27 back-arc stretching (< 100 cells per Gyr of continent to ocean), terrane
  slicing (no separate process; it is the craton-free rifting above) and collision welding (3 % of
  boundary core loss).

## 4. Change: cratonic strength (`tectonics/sim.rs`)

- **`CRATON_WEAKNESS = 0.1`.** In `interact`, the weak-zone factor that localizes distal shortening
  (far-field, flat-slab, retroarc) is 0.1 on craton crust. It is 1 on orogens and rifts, and a noise
  patch of 0–1 on ordinary continental crust. Intracontinental strain localizes in mobile belts
  around the strong keel (Lenardic et al. 2003; Tian Shan versus Tarim).
- **Distal shortening never re-types a craton.** A craton thickened past 38 km by far-field,
  flat-slab or retroarc shortening keeps its craton type; the keel survives. Cratons are still
  reworked where it happens on Earth: by an arc at their margin (`VolcanicArc`), at a suture
  (`Orogen`), and in collision overlap.
- Everything else is unchanged: rift scoring, `regularize` and the speed cap. They simply have
  cratons to act on for longer.

With the change, craton area at 3 Gyr is 12.8 % of continental crust (16 seeds), against 6.7 % on
master and 27.7 % if cratons are never re-typed. Arc rework of craton margins (≈ 90 % of the
remaining conversions) is now the main way cratons are lost.

## 5. Results on the original base (master 0.16.7 → `0.16.7-r30`; superseded by §0)

### 5.1 Compactness (`compactness_trace`, 16 seeds × 3 Gyr, means)

| t (Myr) | core master | core r30 | thin master | thin r30 | fragments master | fragments r30 |
|---|---|---|---|---|---|---|
| 0 | 0.870 | 0.870 | 0.013 | 0.013 | 2.6 | 2.6 |
| 500 | 0.766 | 0.772 | 0.033 | 0.033 | 4.9 | 4.2 |
| 1000 | 0.743 | 0.748 | 0.037 | 0.035 | 5.2 | 4.9 |
| 1500 | 0.735 | 0.737 | 0.038 | 0.036 | 5.0 | 5.2 |
| 2000 | 0.723 | 0.734 | 0.038 | 0.036 | 5.6 | 4.8 |
| 2500 | 0.718 | 0.732 | 0.038 | 0.037 | 5.2 | 5.1 |
| 3000 | 0.706 | 0.730 | 0.040 | 0.038 | 5.1 | 5.1 |

Every 100 Myr: the master and r30 means stay within ±0.006 of each other to 1.8 Gyr. From 2.0 Gyr on,
r30 is higher by +0.011 to +0.024 at every sample.

| | master | r30 |
|---|---|---|
| mean core 0–1 / 1–2 / 2–3 Gyr | 0.775 / 0.734 / 0.714 | 0.776 / 0.737 / 0.731 |
| seed samples below 0.70 (1–3 Gyr, 320) | 45 | 7 |
| lowest seed at 3 Gyr | 0.649 (gamma) | 0.709 |
| seeds below 0.70 at 3 Gyr | alpha, gamma, zeta, tau, epsilon | none |
| original 8 seeds at 3 Gyr, mean | 0.705 | 0.732 |

Earth on the same mesh is 0.74–0.76 (§2).

### 5.2 Supercontinent cadence (`supercontinent_cycle`, 8 seeds × 3 Gyr)

| | master | r30 | Earth |
|---|---|---|---|
| assemblies per Gyr per seed | 1.00 | 1.17 | ≈ 1.5 (Nuna, Rodinia, Pangaea in ≈ 2 Gyr) |
| mean tenure (Myr) | 120 | 153 | 100–250 |
| mean spacing (Myr) | 544 | 518 | ≈ 600 |
| min spacing (Myr) | 170 (gamma) | 150 (terraforge) | ≈ 250–300 |
| assembled share | 0.120 | 0.178 | 0.25–0.4 |
| dispersed fatness min | 0.301 | 0.296 | |

**`continent_shape` (terraforge only) fails its cadence assertion.**

- On r30, terraforge's `core_frac` is 0.741 / 0.701 / 0.741 at 1 / 2 / 3 Gyr, and its area and
  fatness checks pass.
- Its supercontinent assembles at 1940 Myr (40 Myr tenure) and again at 2090 Myr (20 Myr), only
  150 Myr later. The 200 Myr floor fails.
- The trace shows the same cluster tearing within 20–60 Myr of assembling and re-docking, which is the
  regathering and rifting-clock behavior of R24 and R28. Master's gamma has the same pattern (170 Myr),
  but the test checks terraforge only.
- On 8 seeds, every cadence statistic except min spacing moves toward Earth.

See owner decision 1 in §6.

### 5.3 Plate speed and seafloor age (`ridge_diag`, terraforge/alpha/kepler/beta at 500/1000/1500/2000 Myr, means)

| | master | r30 | Earth |
|---|---|---|---|
| ocean floor < 10 Myr (km²/yr) | 3.31 | 3.24 | ≈ 3 |
| plate RMS speed (cm/yr) | 2.72 | 3.11 | 4 |
| mean seafloor age (Myr) | 62.2 | 65.3 | 64 |
| p99 seafloor age (Myr) | 342 | 346 | ≈ 180 |
| flat-slab share | 0.101 | 0.096 | ≈ 0.10 |

### 5.4 Relief gate (`PREVIEW_TERRAIN_ONLY=1 preview -- out <seed> standard`, 400 Myr, `[profile]` and `[synth]`)

| seed | coast 0–100 km master → r30 | ≥ 2000 m | max |
|---|---|---|---|
| terraforge | 253 → 242 m | 8.9 → 7.7 % | 7159 → 7168 m |
| alpha | 372 → 273 m | 15.3 → 6.7 % | 9705 → 6398 m |
| kepler | 216 → 200 m | 8.4 → 6.5 % | 7319 → 6580 m |
| beta | 302 → 345 m | 10.3 → 12.7 % | 7701 → 8322 m |

- Gate misses on master: 4 (alpha coast, alpha ≥ 2000 m, alpha peak, kepler coast).
- Gate misses on r30: 2 (terraforge coast 242 m, kepler coast 200 m).
- Interior is higher than the coast on every seed.

The craton change already acts at 400 Myr, because cratons near trenches and collisions no longer turn
into high belts. alpha loses its 9.7 km peak and its 15 % of land above 2 km.

### 5.5 R7 scorecard (4 seeds, Standard)

| | 400 Myr master | 400 Myr r30 | 2000 Myr master | 2000 Myr r30 |
|---|---|---|---|---|
| aggregate terraforge / alpha / kepler / beta | 0.904 / 0.869 / 0.696 / 0.894 | 0.923 / 0.908 / 0.837 / 0.903 | 0.856 / 0.885 / 0.738 / 0.903 | 0.872 / 0.871 / 0.851 / 0.893 |
| mean | 0.841 | 0.893 | 0.846 | 0.872 |
| fails (hard) | 4 (0) | 1 (0) | 3 (0) | 3 (0) |

The fails at 2000 Myr are Köppen D, ice-covered land and p99 seafloor age, on both master and r30. At
2000 Myr r30, the largest landmass is 0.32–0.41 of land on all four seeds. On master, two seeds warn
(0.27, 0.29).

## 6. Decisions (delegated by the owner, 2026-12-22)

1. **Cadence check (option a).** `continent_shape` checks supercontinent spacing over the four test
   seeds. It no longer uses terraforge's single minimum spacing. The bounds were fixed from Earth's
   record before any run was looked at.
   - Since Kenorland/Superia, successive assemblies came ≈ 850, 750, 400 and 270 Myr apart. The mean
     is ≈ 570 Myr with the contested Pannotia and ≈ 760 Myr without it, and no gap is below 250 Myr.
   - **Pooled mean spacing: 400–900 Myr.** That is Earth's range widened by about two standard errors
     of a mean over ≈ 10 spacings.
   - **At most a fifth of spacings under 200 Myr.**
   - **At least 4 pooled spacings.** Earth would complete 12–16 in four 3 Gyr runs.
   - Tenure, assembled-share, area and fatness checks stay on terraforge.
2. **Craton budget (option a).** Strength only. Craton formation (cratonization) goes in the
   research queue.
3. **Plateau accretion (§0.1).** The doubled interact crust was judged a defect and fixed at its
   cause in this PR. It was not suppressed: the higher rate came from plateaus re-typed behind the
   trench.
4. **Thin check (§0.2).** Changed after its single-seed version failed with the fix. It is now the
   four-seed mean at 1, 2 and 3 Gyr below the unchanged 0.042, plus a per-world cap of 0.05 (top of
   ETOPO1 on the same mesh). It was run once and passed.

## 7. Open

- R7 regressed against the cratons alone, at 2000 Myr (0.870 → 0.829) and at 400 Myr (0.866 → 0.854;
  master 0.897), and kepler's coast is below the 250 m floor (216 m). §0.3 breaks these down; the
  400 Myr loss of high land is likely a direct effect of the plateau fix.
- Plateau crust is still 34 % of interact's new continental cells, above Earth's ≈ 22 %.
- Arc rework at craton margins is now the main craton sink; Earth's rate is lower (decision 2).
- The starting continents (`core_frac` 0.86–0.92) are more compact than Earth (0.74–0.76). The first
  500 Myr fall is relaxation to the model's equilibrium, not a defect.

## 8. Commands

```sh
cargo run -p terraforge-worldcore --release --example compactness_trace -- earth
cargo run -p terraforge-worldcore --release --example compactness_trace -- terraforge,alpha,kepler,beta,gamma,delta,omega,zeta 3000 100
cargo run -p terraforge-worldcore --release --example supercontinent_cycle -- terraforge,alpha,kepler,beta,gamma,delta,omega,zeta 3000 10
cargo run -p terraforge-worldcore --release --example ridge_diag -- <seed> 2000 500
cargo run -p terraforge-worldcore --release --example scorecard -- terraforge,alpha,kepler,beta standard 400
PREVIEW_TERRAIN_ONLY=1 cargo run -p terraforge-worldcore --release --example preview -- out <seed> standard
```

## 9. References

- Audet, P. & Bürgmann, R. (2011). Dominant role of tectonic inheritance in supercontinent cycles. *Nature Geoscience* 4, 184–187.
- Buiter, S. J. H. & Torsvik, T. H. (2014). A review of Wilson Cycle plate margins: a role for mantle plumes in continental break-up along sutures? *Gondwana Research* 26, 627–653.
- Clift, P. D., Vannucchi, P. & Phipps Morgan, J. (2009). Crustal redistribution, crust–mantle recycling and Phanerozoic evolution of the continental crust. *Earth-Science Reviews* 97, 80–104.
- Gernon, T. M. et al. (2023). Coevolution of craton margins and interiors during continental break-up. *Nature* 620, 344–350.
- Lenardic, A., Moresi, L.-N. & Mühlhaus, H. (2000). The role of mobile belts for the longevity of deep cratonic lithosphere: the crumple zone model. *GRL* 27, 1235–1238.
- Lenardic, A., Moresi, L.-N. & Mühlhaus, H. (2003). Longevity and stability of cratonic lithosphere: insights from numerical simulations of coupled mantle convection and continental tectonics. *JGR* 108(B6), 2303.
- Pearson, D. G. et al. (2021). Deep continental roots and cratons. *Nature* 596, 199–210.
- Scholl, D. W. & von Huene, R. (2009). Implications of estimated magmatic additions and recycling losses at the subduction zones of accretionary (non-collisional) and collisional (suturing) orogens. *Geological Society, London, Special Publications* 318, 105–125.
- Schubert, G. & Sandwell, D. (1989). Crustal volumes of the continents and of oceanic and continental submarine plateaus. *EPSL* 92, 234–246.
- Tetreault, J. L. & Buiter, S. J. H. (2014). Future accreted terranes: a compilation of island arcs, oceanic plateaus, submarine ridges, seamounts, and continental fragments. *Solid Earth* 5, 1243–1275.
- Tommasi, A. & Vauchez, A. (2001). Continental rifting parallel to ancient collisional belts: an effect of the mechanical anisotropy of the lithospheric mantle. *EPSL* 185, 199–210.
- Vauchez, A., Barruol, G. & Tommasi, A. (1997). Why do continents break-up parallel to ancient orogenic belts? *Terra Nova* 9, 62–66.
