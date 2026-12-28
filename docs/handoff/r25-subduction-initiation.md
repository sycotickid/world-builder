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

## To resolve after R28

**What R28 changed here** (32 seeds, 2 Gyr, against its first model): plates 22.8 → 20.8, core share 0.737 → 0.802, trenches 109 → 93 thousand km
(Earth 63). Trenches still ring 48 % of the coasts (Earth 14–19 %). Fewer plates and trenches alone did not make continents gather.
The figures for time assembled below count continents joined by narrow necks; use `shape::gathering` for new ones. The table is to be
measured again on R28.

Before → after on the 32 seeds unless stated; the note has the full tables.

| Point | Now | Target |
|---|---|---|
| Plate count and sizes | 13.4 → 24.7 plates; those of 0.5–5 % of the globe 5.2 → 15.4; the seven largest hold 83 → 63 % | seven largest ≈ 94 % on Earth |
| Raggedness | core share 0.728 → 0.712 at 2 Gyr and 0.720 → 0.706 at 3 Gyr; 3 of 32 worlds past the limits `continent_shape` sets for terraforge only (1 on master) | no worse than before R25 |
| Mean against oldest seafloor age | mean 61 → 54 Myr, 99th percentile 343 → 238 Myr; both rise and fall together with the start rate | 64 and ≈ 180 Myr |
| Age limit in `tests/seafloor_age.rs` | 245 Myr; the test gave 235 before R28 and 233 with it (engine 0.16.19). On 24 seeds over 2 Gyr R28 gives 220 Myr | back to 220 Myr or lower |
| Missing retroarc shortening | replaces ≈ 30 % of the thickening taken out of the arcs; land above 2 km 14.1 → 10.1 % of land | the shortening of an Andean margin |
| Step length | a test holds the chance of a start equal at 1, 2 and 5 Myr steps; all results above are at 2 Myr steps. On 8 seeds over 1.5 Gyr, 1 Myr steps change mean age by −3.9 ± 1.5 Myr, the 99th percentile by −0.1 ± 4.7 Myr and core share by −0.019 ± 0.013; 4 Myr steps by +4.1 ± 1.1 Myr, +6.6 ± 2.4 Myr and −0.004 ± 0.009 | same results at other steps |
| High land in finished worlds | four relief-gate seeds at 400 Myr, before PR #34: land above 2 km 8.5 → 4.9 % of land, coast height 239 → 184 m, highest peak 7.8 → 6.7 km | no loss against before R25 |
| Reversals | a start on a plate boundary whose opposite trench is running reverses that whole trench. 304 of 322 boundary starts did (94 %, 6 seeds). In 273 of those at least 3 cells of the trench were sinking just before; the median trench of these 273 had 31 sinking cells and converged at 5.8 cm/yr | see below |
| Which rate a site gets | `initiation_sites` takes the first neighbor that passes `is_weaker`, so mesh neighbor order decides whether a site counts as on a boundary or inside a plate, and can drop a site whose first such neighbor lies over a trench already sinking that way. About 45 % of the boundary sites' weight is counted at 1/50 (6 seeds, 2 Gyr). Preferring the neighbor across the boundary gives 125 → 166 boundary starts per 3 Gyr and no other change beyond noise (16 seeds). For the same reason some starts at passive margins get no timeline marker: 9 in the 12 default worlds of the last review, against 15 marked | the neighbor order has no say; until then the rates in the SPEC are not exactly what runs |
| Plate cap | the highest count seen was 39 on 16 seeds over 3 Gyr, just under `MAX_PLATES` = 40; the mean maximum is 33 (18 on master). At the cap, starts and rifts stop | counts that stay well clear of the cap |
| Arc growth at slow margins | the square root of the convergence rate is multiplied by an older fade-out from 5 down to 1.5 cm/yr: 2, 19, 44, 61 and 86 km³/km/Myr at 2, 3, 4, 5 and 10 cm/yr | 30–90 over Earth's 2–10 cm/yr |
| Untested behavior | changes to the code that no unit test notices, listed below | a direct test for each |

**Untested behavior.** The last review made 20 deliberate changes to the code, and 16 of them passed every
`tectonics::` unit test. Six of those now fail a test. These ten still pass (the integration tests were not
run against them):

- `TRENCH_MEMORY_MYR` 10 → 2 Myr. The change to 11.9 Myr also passes, but does nothing at 2 Myr steps.
- Eruptions, or island arcs, that ignore how mature the arc is.
- A plate that starts sinking keeps the leftover rift push of its parent.
- A sinking plate without a continent keeps its parent's rifting clock.
- A slab passes to a new overriding plate next to any subducting plate, not only its own.
- `RETROARC_PROFILE` back at its values before this branch.
- Arc growth without the square root of the convergence rate.
- No smallest area for either side of a new trench (`MIN_FOUNDER_AREA` = 0).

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
