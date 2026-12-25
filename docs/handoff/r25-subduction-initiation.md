# Handoff: R25 age-dependent subduction initiation (`feature/r25-subduction-initiation`, PR #21)

Status: on master with the lake routing of PR #34 (engine 0.16.15), released as **engine 0.16.16**, SPEC v0.4.27, goldens
re-blessed. Design note, overlap list and numbers: `docs/research/r25-subduction-initiation.md`.

## What
- `tectonics/sim.rs::initiation_sites` and `plate_events` replace the old passive-margin rule: old ocean
  floor founders at weak zones, on plate boundaries and inside plates, at a rate that follows its extent and
  the cube of its excess age. Nearly all starts on plate boundaries reverse a running trench, so new
  trenches form almost only inside plates.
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
- `old_floor_starts_a_trench_more_easily_on_a_plate_boundary_than_inside_a_plate`
- `a_boundary_start_pushes_the_old_plate_once_and_splits_nothing`
- `old_floor_on_the_overriding_side_reverses_a_running_trench`
- `a_continental_margin_keeps_its_trench_where_the_ocean_floor_sinks_the_other_way`
- `merging_plates_leave_one_sinking_direction_that_of_the_longer_slab`
- `a_margin_trench_left_alone_on_its_boundary_sets_the_direction`
- `severed_pieces_the_size_of_nazca_become_plates_and_their_crumbs_follow`
- `tests/seafloor_age.rs`: oldest (150–245 Myr) and mean (> 50 Myr) seafloor age over eight seeds

## Result
On 32 unused seeds the 99th-percentile seafloor age goes from 343 to 238 Myr. Core share at 2 Gyr is
0.0163 ± 0.0042 below master, against a limit of 0.015 set before the run. The owner accepted this on
condition that the points below are resolved right after R28.

All figures were measured before merging the lake routing of PR #34. The simulated history is the same
after it (3 seeds rerun over 3 Gyr); the relief gate and R7 of finished worlds may shift.

## To resolve after R28
Before → after on the 32 seeds unless stated; the note has the full tables.

| Point | Now | Target |
|---|---|---|
| Plate count and sizes | 13.4 → 24.7 plates; those of 0.5–5 % of the globe 5.2 → 15.4; the seven largest hold 83 → 63 % | seven largest ≈ 94 % on Earth |
| Raggedness | core share 0.728 → 0.712 at 2 Gyr and 0.720 → 0.706 at 3 Gyr; 3 of 32 worlds past the limits `continent_shape` sets for terraforge only (1 on master) | no worse than before R25 |
| Mean against oldest seafloor age | mean 61 → 54 Myr, 99th percentile 343 → 238 Myr; both rise and fall together with the start rate | 64 and ≈ 180 Myr |
| Age limit in `tests/seafloor_age.rs` | 245 Myr; the test gives 235 | back to 220 Myr or lower |
| Missing retroarc shortening | replaces ≈ 30 % of the thickening taken out of the arcs; land above 2 km 14.1 → 10.1 % of land | the shortening of an Andean margin |
| Step length | a test holds the chance of a start equal at 1, 2 and 5 Myr steps; all results above are at 2 Myr steps. On 8 seeds over 1.5 Gyr, 1 Myr steps change mean age by −3.9 ± 1.5 Myr, the 99th percentile by −0.1 ± 4.7 Myr and core share by −0.019 ± 0.013; 4 Myr steps by +4.1 ± 1.1 Myr, +6.6 ± 2.4 Myr and −0.004 ± 0.009 | same results at other steps |
| High land in finished worlds | four relief-gate seeds at 400 Myr, before PR #34: land above 2 km 8.5 → 4.9 % of land, coast height 239 → 184 m, highest peak 7.8 → 6.7 km | no loss against before R25 |
| Reversals | a start on a plate boundary whose opposite trench is running reverses that whole trench. 304 of 322 boundary starts did (94 %, 6 seeds); median reversed trench 31 cells, 5.8 cm/yr | see below |

**Reversals.** Without them (16 paired seeds, 3 Gyr) the 99th-percentile age changes by +0.2 ± 2.8 Myr, core
share by −0.019 ± 0.005 at 2 Gyr and −0.011 ± 0.008 at 3 Gyr, the share of time assembled goes from 0.198 to
0.122, starts per 3 Gyr from 255 to 153, and random 8-seed sets passing the core and thin bounds from 99 to
37 % (rough, 16 worlds). So they do nothing for the oldest floor and hide part of what splitting plates
costs in compactness; removing them alone would make the shape worse. On Earth a reversal is usually
explained by buoyant crust jamming a trench (note §5.10). That old floor at one point is not an
equivalent trigger is the reviewer's judgment.

Already ruled out (24 calibration seeds unless stated; core at 1 / 2 / 3 Gyr; master 0.743 / 0.733 / 0.720,
99th percentile 344 Myr):

- **Capture of small plates by a neighbor.** At rate 0.042, 26.6 plates exist at a time (8 seeds). 0.9 have
  had no slab for 10 Myr, and 0.06 have also moved within 1 cm/yr of a neighbor that long. About 7 plate
  pairs per Gyr come to qualify, against 87 new plates per Gyr. Not built.
- **Other start rates.** 0.042 gives 216 Myr but core 0.730 / 0.699 / 0.691. 0.014 gives 246 Myr and core
  0.722 / 0.715 / 0.707. No rate from 0.014 to 0.028 meets both 220 Myr and `continent_shape`.
- **Trench only where the floor is old**, with side boundaries free to act as transforms: no change beyond the
  noise (8 seeds: core 0.715 → 0.722, 99th percentile 243 → 250 Myr, 25 plates both ways).
- **A cap on the plate count for starts inside plates.** At 18 plates: core 0.739 / 0.739 / 0.736, but
  99th percentile 319 Myr (16 seeds).
- **No starts inside plates.** Core 0.765 / 0.757 / 0.749 and 13.5 plates, but 99th percentile 510 Myr.
- **No inside starts at passive margins.** Core 0.729 / 0.714 / 0.699, 99th percentile 220 Myr (16 seeds).
- **Back-arc extension or subduction erosion off, or arc growth halved:** at most 0.008 more core share
  (16 seeds, rate 0.042).

The cause, as far as measured: every start inside a plate splits it, those starts also recycle the oldest
floor, and core share falls as the number of plates rises. The missing process has to sink old floor
without leaving a lasting plate each time.

## Order
R25, then R28 (measured again on this base), then the points above. R9 follows.
