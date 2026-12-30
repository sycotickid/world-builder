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
- The timeline marks a subduction start only at a passive margin (`EventKind::SubductionStart { at_margin }`);
  all starts stay in the event list.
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
- `a_continent_across_a_new_trench_line_goes_whole_with_the_side_holding_most_of_it`
- `a_continent_that_overrides_a_new_trench_stays_even_if_most_of_it_lies_behind`
- `plates_split_off_by_a_rift_keep_the_slabs_of_their_parent`
- `the_push_on_a_new_trench_scales_with_mantle_heat`
- `history.rs`: `the_timeline_marks_subduction_starts_at_continental_margins_only`
- `tests/seafloor_age.rs`: oldest (150–245 Myr) and mean (> 50 Myr) seafloor age over eight seeds

## Result
On 32 unused seeds the 99th-percentile seafloor age goes from 343 to 238 Myr. Core share at 2 Gyr is
0.0163 ± 0.0042 below master, against a limit of 0.015 set before the run. The owner accepted this on
condition that the points below are resolved right after R28.

All figures were measured before merging the lake routing of PR #34. The simulated history is the same
after it (3 seeds rerun over 3 Gyr); the relief gate and R7 of finished worlds may shift.

## Resolved after R28, and still open

`feature/r25-trench-direction` (engine 0.16.23, SPEC v0.4.35) is the first of two follow-ups. Figures are for 32 seeds not used for tuning this change,
2 Gyr, R28 → now; details in §8 of the note.

| Point | Now | Earth | Status |
|---|---|---|---|
| Ragged plate outlines | compactness 0.223 → 0.258 | 0.33 (0.30–0.37) | about a third of the gap closed. Overlapping ocean floor was consumed by age, not by the trench's direction |
| Seven largest plates | 64 % → 64 % | 79 % (64–94) | open; the old target of 94 % could not be confirmed. Better sizes cost 133 Myr of floor age, so this needs trenches that grow from a point |
| Trenches on coasts | 47.8 → 43.8 % | 25 % (21–32) | open; the old target of 14–19 % was too narrow. Next: continents that jam a trench and flip it |
| Mean against 99th percentile of floor age | 59.5 → 62.9 and 222 → 222 Myr; the oldest single cell, in a tiny patch that has escaped sinking so far, reaches about 596 Myr on average (530 before) | 64 and ≈ 180 Myr | mean resolved, 99th percentile open |
| Age limit in `tests/seafloor_age.rs` | the test gives 220.6 Myr (232.8 before); limit still 245 | | the limit can come down in a change of its own |
| Missing retroarc shortening | land above 2 km 9.4 → 7.7 % of land | 10.7 % | open and larger. Next: shortening from the trench's own rate |
| Step length | several trenches can start in one step, so the chance at a given set of sites is the same at any step. Whole histories still differ: 167, 203 and 235 starts per Gyr at 2, 5 and 10 Myr (54, 63 and 74 before; 4 worlds), and 5 Myr steps raise the 99th percentile of floor age by 9 ± 2 Myr on 6 worlds and 1.5 ± 3.7 on 8 others | | partly resolved |
| Which rate a site gets | the weakest neighbor, whatever the mesh order | | resolved |
| Plate cap | highest count 35 of 40 at Earth's settings; reached at 2 Earth radii and in a cold mantle | | resolved for Earth only |
| Arc growth at slow margins | fades out below 5 cm/yr as before | 30–90 km³/km/Myr | open, next |
| Reversals | 25 → 119 per Gyr; a trench that has just reversed keeps its direction for 10 Myr, and 2.9 % of reversals still follow another one of the same two plates within that time | no figure found | kept: old floor founders beneath floor 184 Myr younger (median). On Earth a jammed trench is the usual cause; next |
| Existing tests | all pass with their limits unchanged, on master with the lake fix (engine 0.16.22); three now build the megaflood and the lake they need | | resolved |
| Untested behavior | nine older rules that had no test, and the rules of this change, now each have one that fails without them | | resolved |

Found in the second review and left for later:

- Reversals stop at the plate cap (`MAX_PLATES`), although they create no plate.
- Planets of 2 Earth radii reach 48 plates, above the cap of 40, before this change too.

Tuned, not sourced: `INITIATION_RATE` 0.072, `MIN_OLD_FLOOR_AREA` 0.4 % of the globe, `OLD_FLOOR_MYR` 150. The 10 Myr before a trench can turn
back reuse `TRENCH_MEMORY_MYR`, but using it there is a modeling choice.

### Second follow-up: mountains and blocked trenches

`feature/r25-continent-jam` (engine 0.16.26, SPEC v0.4.38). 32 seeds not used for tuning (obsidian1–32), engine 0.16.24 → now; details in §9 of the note. Finished worlds are at Standard quality (163,842 cells, about 56 km apart), and "cells above 7 km" counts cells of that mesh. Histories always run on the Draft mesh (40,962 cells, about 112 km apart). **Two limits are missed on these seeds: landmasses at 2 Gyr and the highest cell at 400 Myr.** Together with R9, on 16 other seeds (schorl1–16, §9.9 of the note), the highest cell meets its limit (6.58 / 6.71 km), but landmasses miss it at both ages (+11.7 ± 3.2 / +8.2 ± 2.8 against 0.16.25), compactness misses it just (−0.0066 ± 0.0033), and speed misses it (1.23 against 1.20; 0.16.25 has 1.22).

| Point | Now | Earth | Status |
|---|---|---|---|
| Missing retroarc shortening | land above 2 km 6.8 → 10.6 % of land at 400 Myr, 7.6 → 10.3 % at 2 Gyr | 10.4 % on the same meshes | resolved |
| Very high ground | above 5 km 0.47 / 0.42 % of land; highest cell 7.01 ± 0.15 / 6.88 ± 0.15 km at 400 Myr / 2 Gyr, above 7 km in 15 of 32 and 10 of 24 worlds; pooled with dolerite 6.90 ± 0.10 / 6.89 ± 0.10 | 0.4 %, 5.6 km | area resolved; **criterion missed at 400 Myr** (≤ 7.0) |
| Trenches on coasts | 44.6 → 41.2 % | 25 % (21–32) | open; the jam closes less of the gap than expected |
| Reversals | 115 → 94 per Gyr; 1.0 % follow another one of the same two plates within 10 Myr (3.3 before) | no figure found | the first continent to arrive now blocks a trench for 4 Myr (rounded up to whole steps) and turns it if continents then hold most of it, and only the older plate can founder. A continent that arrives after the clock of that pair of plates has run out does neither (26 % of arrivals) |
| Cool planets lose land | At a mantle heat of 0.5, land falls from 25.2 to 23.3 % of the globe at 400–800 Myr (−1.85 ± 0.26 points, 8 seeds) and from 20.7 to 18.3 % at 1–2 Gyr (−2.43 ± 0.08, 4 seeds). The cause is stretching behind trenches, which acts on 32 % of trenches there (14 % on 0.16.25) | | open |
| Long histories | Over 4 Gyr (4 seeds, average of 2.6–4 Gyr) land is 1.0 ± 0.4 points of the globe lower than on 0.16.25 and the core share of continents 0.021 ± 0.006 lower. Both are at their limits (1.0 and 0.02) | | at the limits |
| Landmasses | 27.8 → 30.8 at 400 Myr (+3.0 ± 2.3), 26.8 → 33.8 at 2 Gyr (+7.0 ± 1.9) | 41.3 | **criterion missed at 2 Gyr** (no more than 2 standard errors above the previous engine); systematic: 72.0 → 85.1 per history frame (+13.1 ± 2.8, 12 other seeds). About three quarters comes from more stretching behind trenches (§9.7), which is closer to Earth than before |
| Gatherings per Gyr | 1.16 → 1.48 ± 0.12 by the recorded count; 1.66 ± 0.14 counted from 400 Myr on, above the limit of 1.6 | 0.8–1.6 | met by the recorded count |
| Arc growth at slow margins | unchanged. Without the fade, arcs grew by 105 km³/km/Myr | 30–90 | dropped by the rule set beforehand |
| Step length | starts per Gyr at 2, 5 and 10 Myr steps 157, 169 and 189 (164, 186 and 218 before; 8 worlds, on commit 9674de7). New: 10 Myr steps shorten the crust behind trenches by 17 % less than 2 Myr steps, because plates move several cells between two rounds of shortening; to be fixed for all time steps together | | open |
| Existing tests | one limit replaced (retroarc shortening, 65–95 km³ per km per Myr (scaled to 5 cm/yr of convergence) became 0.75–1.25 times the rate of the trench; the new rule gives 376 in the old units. The setup is extreme: floor closes at 6 cm/yr and the plate advances at 6 cm/yr, which asks for 2.85 cm/yr of shortening beyond the 0.5 cm/yr yield where the plates meet head-on. The Andes shorten at about 0.5–1.5 cm/yr. At Andes-like speeds (4.5 and 3.5 cm/yr) the rule asks for 1.23 cm/yr beyond the yield and gives 196 in the old units), approved by the owner. One test has a smaller continent. `the_smallest_ocean_stays_a_sea_and_does_not_flood_the_land` finds 1.47 % of the planet under lakes (0.95 % on 0.16.25); the owner raised its limit from 1 to 2 % and approved a new test with the same limit for a planet without an ocean at normal sunlight (1.02 and 1.40 %). One test narrowed: `rivers_cut_dams_that_emerge_from_an_emptied_lake` checks an upper dam only where its river still flows over it | | |

Next:
1. **The height at which thick crust stands**, planned right after #43, together with the gravity change (crust counted in true kilometers). It is the probable cause of the high peaks: 64 km of crust stands at about 6.5 km, while Tibet, with about 70 km, stands at about 5 km. **This is not proven yet.**
2. Shorter steps for motion and shortening together, with the change for all time steps.
3. Make the current crust the new reference when a trench turns, so that floor hidden beneath the other plate does not surface again.
4. Cool planets lose land, because their trenches stretch the plate above too often.

The figures below are from before R28 and before these changes.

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
