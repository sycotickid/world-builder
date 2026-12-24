# Handoff: R25 age-dependent subduction initiation (`feature/r25-subduction-initiation`, PR #21)

Status: rebased onto master (engine 0.16.14) and released as **engine 0.16.15**, SPEC v0.4.27, goldens
re-blessed. Design note, overlap list and numbers: `docs/research/r25-subduction-initiation.md`.

## What
- `tectonics/sim.rs::initiation_sites` and `plate_events` replace the old passive-margin rule: old ocean
  floor founders at weak zones, on plate boundaries and inside plates, at a rate that follows its extent and
  the cube of its excess age.
- `sinking_side` splits the plate along the new trench; continents behind it sink with the plate.
- `SimState::subduction_zones` records slab length per (overriding, subducting) plate pair. It sets arc
  maturity (`advance_subduction_zones`), slab pull (`hanging_slab`) and which side sinks
  (`sinks_under`, `start_trench`).
- `separate_severed_plates`: a plate cut in two becomes two plates.
- `ARC_PROFILE` and `RETROARC_PROFILE`: continental arcs at Earth's rate, shortening in R27's process.
- `ridge_diag` with `OLD_FLOOR=1` shows where floor older than 180 Myr sits.

## Tests
- `old_floor_at_weak_zones_founders_in_proportion_to_its_age`
- `a_new_arc_matures_as_its_slab_reaches_depth`
- `a_continent_behind_a_new_trench_rides_with_the_sinking_plate`
- `a_slab_pulls_in_proportion_to_its_length`
- `an_old_basin_gets_a_trench_and_a_young_one_does_not`
- `the_chance_of_a_new_trench_over_a_fixed_time_does_not_depend_on_the_step`
- `a_new_trench_is_pushed_shut_and_keeps_the_slabs_and_rifting_clock_of_its_plate`
- `a_new_slab_pulls_its_plate_less_than_a_mature_one`
- `a_mature_continental_arc_adds_the_magma_earths_arcs_do_and_a_new_one_none`
- `a_trench_sinks_one_way_along_its_length_whatever_the_floor_ages`
- `a_slab_stays_down_when_another_plate_takes_over_its_trench`
- `a_severed_plate_becomes_two_and_its_crumbs_join_a_neighbor`
- `tests/seafloor_age.rs`: oldest and mean seafloor age over eight seeds

## Open
- Mean seafloor age is 52 Myr against Earth's 64 (63 before).
- Land above 2 km is 4.8 % against 8.5 % before.
- Supercontinents assemble 1.1 times per Gyr and hold 19 % of the time (Earth 25–40 %); measure R28
  again on this base.
- 4 of 24 fresh worlds would fail the single-seed limits of `continent_shape` (master 0).
- Merge order: R25, R28, R9.
