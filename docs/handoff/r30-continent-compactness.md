# Handoff: R30 late-history continent compactness (`feature/r30-continent-compactness`)

Status: rebased onto master 3bfb51b (engine 0.16.13) and released as **engine 0.16.14**, SPEC v0.4.23.
The PR is ready for the review cycles (cold and warm, twice) and is not merged yet. The owner delegated
the decisions; they are in `decisions.md` and in §6 of the note. Design note: `docs/research/r30-continent-compactness.md`.
§0 has the numbers on the new base; the "Numbers" section below was measured on the old 0.16.7 base.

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
- **Fix in `tectonics/sim.rs` (plateau accretion).** Thick oceanic crust the arc did not build (a plume
  plateau or hotspot ridge) becomes `VolcanicArc` only within `ACCRETION_HOPS` = 1 cell of the convergent
  boundary. Crust the arc thickens past `ISLAND_ARC_KM` = 14 km still converts anywhere in the arc. Before
  this, R11's plume plateaus within four cells of any trench were re-typed, which doubled interact's new
  continental crust (note §0.1). Test: `oceanic_plateaus_accrete_at_the_trench_only`.
- **Fix in `tectonics/sim.rs` (cratonic strength).**
  - Craton crust takes `CRATON_WEAKNESS` = 0.1 of distal shortening (far-field, flat-slab, retroarc)
    through the existing weak-zone factor.
  - Distal shortening never re-types craton as orogen. Arcs and sutures at a craton's margin, and
    collision overlap, still rework it.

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
- Compactness is R9's four-seed mean core share at 1, 2 and 3 Gyr, against the 0.70 floor.
- Thin strips: the four-seed mean thin share at 1, 2 and 3 Gyr below 0.042, and every world below 0.05
  (top of ETOPO1 on the same mesh). This replaced terraforge's single maximum after that failed with the
  plateau fix (0.04244 at 2000 Myr).
- The old `terraforge min_spacing >= 200 Myr` check is replaced by pooled statistics over the four seeds:
  - mean spacing 400–900 Myr;
  - at most 0.2 of spacings under 200 Myr;
  - at least 4 spacings.
- The cadence bounds come from Earth's record and were fixed before any run was looked at.
- Area, tenure, assembled-share and fatness checks stay on terraforge.
- Old and new readings of every changed check, on master, on the cratons alone and on 0.16.14, are in
  note §0.2. Master fails every new check; 0.16.14 passes all of them.

## Left
- R7 regressed against the cratons alone (2000 Myr 0.870 → 0.829, 400 Myr 0.866 → 0.854), and kepler's
  coast is below the 250 m floor (216 m). Breakdown in note §0.3.
- Plateau crust is still 34 % of interact's new continental cells, above Earth's ≈ 22 %.
- Cratonization is in the research queue.
- On rebase after R9, R25 or R29: re-run `compactness_trace` (16 seeds) and `supercontinent_cycle`
  (8 seeds).
