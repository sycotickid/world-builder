# Handoff: R30 late-history continent compactness (`feature/r30-continent-compactness`)

Status: rebased onto master f661cfb (engine 0.16.13) and released as **engine 0.16.14**, SPEC v0.4.25,
at commit 1c20e12 (03a109b after the rebase onto f661cfb) plus docs. The PR has had cold review 1, warm review 1 and cycle 2 cold review and is not merged. The owner delegated the
decisions; they are in `decisions.md` and in §6 of the note. Design note:
`docs/research/r30-continent-compactness.md`. §0 has the numbers on the new base; the "Numbers" section
below was measured on the old 0.16.7 base. The numbers first reported for this PR (commit 66e3ba2, now bdb4a17) came
from a build in which island arcs had stopped maturing; note §0 replaces them.

## What
- **Diagnosis tool.** `SimState::step_observed(mesh, params, key, observe)` calls `observe(StepStage, &SimState)`
  after each stage (advect, interact, regularize, surface, plate events). `step` calls it with a no-op,
  so output is unchanged.
- **New example `examples/compactness_trace`.**
  - Per seed, every N Myr: `core_frac`, thin share, fatness, fragments, and plate count.
  - Continental cells on plate boundaries.
  - Per-stage change of `core_frac`, with continental cells added and removed and core cells lost or
    gained near plate boundaries and in plate interiors. Boundary core loss is split by kind:
    collision, rift, transform, or continent–ocean.
  - Edge and total area by crust type, and by fragment size.
  - `compactness_trace earth` prints the same shape metrics for ETOPO1 on the history mesh.
- **Plateaus and island arcs (`tectonics/sim.rs`).**
  - Thick oceanic crust on the overriding plate that the arc did not build (a plume plateau or hotspot
    ridge) becomes `VolcanicArc` only within `ACCRETION_HOPS` = 1 cell of the convergent boundary (the
    forearc). Before, R11's plume plateaus up to four cells behind any trench were re-typed, which
    doubled interact's new continental crust (note §0.1).
  - Crust the arc thickens past `ISLAND_ARC_KM` = 14 km converts anywhere in the arc, and island-arc
    crust drowns only below 14 km (other crust below `OVER_THINNED_KM` = 18 km).
  - Plateaus on the downgoing plate are subducted whole; docking is a research item.
  - Tests: `island_arcs_behind_the_trench_become_and_stay_continental_at_any_step`,
    `oceanic_plateaus_join_the_arc_only_in_the_forearc_at_any_step`.
- **Cratonic strength (`tectonics/sim.rs`).**
  - Craton crust takes `CRATON_WEAKNESS` = 0.1 of distal shortening (far-field, flat-slab, retroarc)
    through the existing weak-zone factor.
  - Neither distal shortening nor the distal reach of a collision re-types craton as orogen. Arcs and
    sutures at a craton's margin, and collision overlap, still rework it.
  - Tests: `cratons_take_a_small_share_of_distal_shortening`,
    `distal_shortening_builds_belts_but_keeps_cratons`.
- **Craton formation (`tectonics/sim.rs`).** `SimState.stable_myr` (advected with the crust) counts Myr
  since the last tectonothermal event: not continental or craton crust at the start or end of a step,
  in the hop zone, on a plate boundary, or erupting. Ordinary continental crust ≥ `CRATON_MIN_KM` = 30 km
  becomes craton at `CRATON_STABLE_MYR` = 1400. Tests: `quiet_thick_crust_becomes_craton_on_time_at_any_step`,
  `disturbed_or_thin_crust_does_not_become_craton`, `eruptions_and_margins_are_tectonothermal_events`.

## Cause (measured)
`core_frac` is an equilibrium between advection churn at coasts and `regularize` repair, at ≈ 0.74 after
1 Gyr. Earth's continental crust on the same mesh scores 0.74–0.76.

The late slide to 0.71 is ≈ 70 % craton loss:
- Interact re-typed cratons permanently once they were thickened above 38 km: far-field 59 %, arc 27 %,
  retroarc 8 %, overlap 4 %, flat slab 1.5 %, suture 1 %.
- Craton fell from 33 % to 6.7 % of continental crust by 3 Gyr.
- `rift_continent`'s craton penalty and refusal then had nothing to steer around, so rifts cut
  anywhere.
- Experiments: keeping cratons gives +0.025; keeping them while rifts ignore them gives only +0.006;
  allowing them to drown changes nothing.

Back-arc stretching (R27), accretion geometry and collision welding are steady and small.

## Numbers on the old base (master 0.16.7 → 0.16.7-r30; see note §0 for 0.16.13 → 0.16.14)
- **Compactness, 16 seeds:**
  - mean `core_frac` at 2–3 Gyr 0.714 → 0.731; at 3 Gyr 0.706 → 0.730;
  - samples below 0.70 at 1–3 Gyr 45 → 7 of 320; seeds below 0.70 at 3 Gyr 5 → 0;
  - thin share 0.040 → 0.038; fragments unchanged.
- **Craton share at 3 Gyr:** 6.7 → 12.8 %.
- **Supercontinent cadence, 8 seeds:**
  - assembled share 0.12 → 0.18;
  - tenure 120 → 153 Myr;
  - spacing 544 → 518 Myr;
  - min spacing 170 → 150 Myr.
- **`ridge_diag`, 4 seeds × 4 times:**
  - speed 2.72 → 3.11 cm/yr;
  - mean seafloor age 62.2 → 65.3 Myr;
  - p99 342 → 346 Myr.
- **Relief gate (400 Myr):**
  - coast 253 / 372 / 216 / 302 → 242 / 273 / 200 / 345 m;
  - misses 4 → 2 (terraforge coast 242 m, kepler 200 m);
  - peaks ≤ 8.3 km.
- **R7 aggregate:** 0.841 → 0.893 at 400 Myr and 0.846 → 0.872 at 2000 Myr; no hard failures.

## Test (`tests/continent_shape.rs`)
- Over the eight seeds terraforge, alpha, kepler, beta, gamma, delta, omega and zeta:
  - compactness: mean core share at 1, 2 and 3 Gyr above 0.70 (R9), and every world at least 0.65;
  - thin strips: mean thin share below 0.042, and every world below 0.05 (top of ETOPO1 on the same
    mesh);
  - area drift below 0.02 on every world;
  - cadence: 0.59–2.19 assemblies per Gyr per seed (excluding the starting one; Earth's 1.0–1.67
    widened by two Poisson standard errors over 24 seed-Gyr), at least four spacings, at most a fifth
    under 200 Myr.
- Tenure, assembled-share and fatness checks stay on terraforge.
- History: the four-seed form (bounds logged first) failed on dbc28e0 (mean core 0.696 at 3 Gyr), so
  craton formation was brought forward; it passed on 1c20e12. Warm review 1 corrected the cadence band
  (0.80–1.95 was one standard error) and moved the shape checks to all eight seeds; the four-seed form
  had passed on 1c20e12 too, and in the eight-seed form dbc28e0 would pass as well. Note §0.3 has
  every form and its readings.
- Unit tests for the clock: `the_quiet_clock_travels_with_the_crust_and_restarts_in_new_crust`; the
  island-arc test also runs at 8 cm/yr.

## Left (reassessment list)
- Theta breaks both per-world bounds at 3 Gyr (core 0.640, thin 0.052); not a shape-checked seed.
- Relief gate: three coast-band misses at 400 Myr (master two). R7 at 400 Myr 0.867 with 4 fails
  (master 0.897 with 2), mostly kepler's climate. Both come from the review-1 fixes; craton formation
  is inert before 1400 Myr.
- Full histories still depend on the step length (island-arc conversions beyond one cell grow with
  longer steps; note §7). Island arcs mature only from ≈ 6 cm/yr of convergence.
- Craton share 15 % at 3 Gyr; every clock starts at zero, so a third of new craton appears just after
  1400 Myr. Starting the clock from the initial craton ages is a candidate.
- Plateau and terrane docking from the downgoing plate: research item F11.
- Assembled share: −0.076 ± 0.024 on the cycle 2 reviewer's 24 unused seeds, up on this PR's 16;
  pooled −0.032 ± 0.020. Re-measure with R28.
- `RESAMPLE_EVERY`, the shard check and notch filling count steps, not Myr; 5–10 Myr steps give
  unrealistic peaks (≈ 40 km) on master too. The default 2 Myr step is unaffected.
- On rebase after R9, R25 or R29: re-run `compactness_trace` (16 seeds) and `supercontinent_cycle`
  (8 seeds).
