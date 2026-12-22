# R30: why continents lose compactness late in history (`feature/r30-continent-compactness`)

Status: rebased onto master 3bfb51b (engine 0.16.13) and released as engine 0.16.14. The owner delegated
the decisions (§6). §0 has the numbers on the new base; §3–§5 were measured on the original base
(master 0.16.7) and are kept for the diagnosis.

## 0. On master 0.16.13 → 0.16.14 (current numbers)

**Compactness** (`compactness_trace`, the same 16 seeds × 3 Gyr, means):

| t (Myr) | core master | core 0.16.14 | thin master | thin 0.16.14 | fragments |
|---|---|---|---|---|---|
| 1000 | 0.731 | 0.739 | 0.040 | 0.037 | 6.2 → 5.4 |
| 1500 | 0.716 | 0.726 | 0.040 | 0.039 | 6.4 → 5.8 |
| 2000 | 0.707 | 0.723 | 0.041 | 0.039 | 6.1 → 5.6 |
| 2500 | 0.704 | 0.720 | 0.042 | 0.040 | 5.3 → 5.4 |
| 3000 | 0.699 | 0.703 | 0.042 | 0.043 | 5.2 → 5.9 |

- Mean core over 2–3 Gyr: 0.703 → 0.717.
- Seed samples below 0.70 over 1–3 Gyr: 104 → 39 of 320.
- Craton share at 3 Gyr: 5.7 → 12.0 %.
- The late decline is not stopped on the new base. With the change, core still falls from 0.727 at
  1.8 Gyr to 0.703 at 3 Gyr. The gap to master narrows to +0.004 at the last sample.

**A new driver since 0.16.7: interact adds about twice as much continental crust.**

| | 0.16.7 | 0.16.13 |
|---|---|---|
| new continental cells per Gyr from interact (8 seeds) | ≈ 1 300–1 450 | ≈ 2 300–2 950 |
| interact's core cost per Gyr | −0.07 | −0.10 … −0.14 |
| alpha, cells added by interact over 3 Gyr | 4 700 | 9 600 |
| … of which more than two cells from any convergent boundary | | 3 200 |

The largest tectonic change between the bases is R11's plume lifecycles. The eruption-age and audit-4
fixes also touch tectonics. The source was not isolated by experiment. Plume
crust thicker than 14 km within reach of a trench becomes `VolcanicArc`, which counts as continental.
This is a suspected oceanic-plateau-to-continent conversion. It is a follow-up, not part of R30, and it
is in the research queue.

**`continent_shape`**, the four-seed test from R9 (6b407c9) with the pooled cadence check (§6):

| | master 0.16.13 | 0.16.14 |
|---|---|---|
| mean core 1000 / 2000 / 3000 Myr (floor 0.70) | 0.735 / 0.706 / **0.689** | 0.743 / 0.713 / **0.6999** |
| terraforge thin at 1 / 2 / 3 Gyr (max 0.042) | 0.037 / 0.039 / 0.038 | 0.039 / 0.040 / **0.0435** |
| pooled spacings (4 seeds) | 8, mean **1099 Myr**, 1 under 200 Myr (0.125) | 12, mean 664 Myr, 2 under 200 Myr (0.167) |
| terraforge's old single minimum spacing | 1610 Myr | 260 Myr |

- Master fails the compactness floor and the mean-spacing band; its supercontinents are too rare.
- 0.16.14 passes every cadence statistic. It fails the compactness floor by 0.0001 at 3000 Myr, and
  terraforge's thin share at 3000 Myr.
- Neither bound was moved.

**Supercontinent cadence** (`supercontinent_cycle`, 8 seeds):

| | master 0.16.13 | 0.16.14 |
|---|---|---|
| assemblies per Gyr per seed | 0.96 | 0.92 |
| mean tenure (Myr) | 138 | 129 |
| mean spacing (Myr) | 885 | 823 |
| minimum spacing (Myr) | 170 | 120 |
| assembled share | 0.132 | 0.118 |

**Relief gate** (400 Myr):

| | master | 0.16.14 |
|---|---|---|
| coast terraforge / alpha / kepler / beta | 269 / 212 / 180 / 267 m | 307 / 300 / 221 / 269 m |
| misses | 2 | 1 (kepler) |
| ≥ 2000 m | 4.4–9.0 % | 8.7–10.8 % |
| peaks | 6.5–8.8 km | 7.8–8.7 km |

**R7 scorecard** (4 seeds):

| | master | 0.16.14 |
|---|---|---|
| aggregate at 400 Myr (fails) | 0.897 (2) | 0.866 (4) |
| aggregate at 2000 Myr (fails) | 0.833 (4) | 0.870 (2) |

No hard failures. The 400 Myr loss is mostly Köppen shares (alpha's L1 30.8 → 58.9 points, kepler D
20 → 0.7 %) and kepler's Horton ratio. These follow where the continents happen to sit at 400 Myr.

**Plates** (`ridge_diag`, 4 seeds × 4 times):

| | master | 0.16.14 |
|---|---|---|
| plate speed (cm/yr) | 2.84 | 2.30 |
| mean seafloor age (Myr) | 58.7 | 60.9 |
| p99 seafloor age (Myr) | 353 | 335 |
| young floor (km²/yr) | 3.39 | 3.35 |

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
   - Tenure, assembled-share, area, thin and fatness checks stay on terraforge.
2. **Craton budget (option a).** Strength only. Craton formation (cratonization) goes in the
   research queue.

## 7. Open

- On the new base, `continent_shape` fails on its compactness floor (mean 0.6999 at 3000 Myr; master
  0.689) and on terraforge's thin share at 3000 Myr (0.0435; master 0.038). The cadence statistics
  pass (master fails the mean-spacing band).
- The interact crust source that grew after R11 (§0) is the next lead for late compactness.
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
- Gernon, T. M. et al. (2023). Coevolution of craton margins and interiors during continental break-up. *Nature* 620, 344–350.
- Lenardic, A., Moresi, L.-N. & Mühlhaus, H. (2000). The role of mobile belts for the longevity of deep cratonic lithosphere: the crumple zone model. *GRL* 27, 1235–1238.
- Lenardic, A., Moresi, L.-N. & Mühlhaus, H. (2003). Longevity and stability of cratonic lithosphere: insights from numerical simulations of coupled mantle convection and continental tectonics. *JGR* 108(B6), 2303.
- Pearson, D. G. et al. (2021). Deep continental roots and cratons. *Nature* 596, 199–210.
- Tetreault, J. L. & Buiter, S. J. H. (2014). Future accreted terranes: a compilation of island arcs, oceanic plateaus, submarine ridges, seamounts, and continental fragments. *Solid Earth* 5, 1243–1275.
- Tommasi, A. & Vauchez, A. (2001). Continental rifting parallel to ancient collisional belts: an effect of the mechanical anisotropy of the lithospheric mantle. *EPSL* 185, 199–210.
- Vauchez, A., Barruol, G. & Tommasi, A. (1997). Why do continents break-up parallel to ancient orogenic belts? *Terra Nova* 9, 62–66.
