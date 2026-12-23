# Handoff: R25 age-dependent subduction initiation (`feature/r25-subduction-initiation`, PR #21)

Status: rebased onto master (engine 0.16.14) and released as **engine 0.16.15**, SPEC v0.4.27, goldens
re-blessed. Design note, overlap list and numbers: `docs/research/r25-subduction-initiation.md`.

## What
- `tectonics/sim.rs::initiation_sites` and `plate_events` replace the old passive-margin rule: old ocean
  floor founders at weak zones at a rate that follows its extent and excess age.
- `sinking_side` splits the plate along the new trench; continents behind it sink with the plate.
- `SimState::subduction_zones` records slab length per (overriding, subducting) plate pair. It sets arc
  maturity (`advance_subduction_zones`) and slab pull (`hanging_slab`).
- `ARC_PROFILE` and `RETROARC_PROFILE`: continental arcs at Earth's rate, shortening in R27's process.
- `ridge_diag` with `OLD_FLOOR=1` shows where floor older than 180 Myr sits.

## Tests
- `old_floor_at_weak_zones_founders_in_proportion_to_its_age`
- `a_new_arc_matures_as_its_slab_reaches_depth`
- `a_continent_behind_a_new_trench_rides_with_the_sinking_plate`
- `a_slab_pulls_in_proportion_to_its_length`

## Open
- Mean seafloor age is 46 Myr against Earth's 64 (61 before): too much young floor subducts.
- Supercontinents are assembled 15 % of the time against ≈ 25–40 % on Earth; R28 is next.
- Merge order: R25, R28, R9.
