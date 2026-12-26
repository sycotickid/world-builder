# Handoff: R28 continents that gather again (`feature/r28-continent-regathering`, PR #24)

Status: on master with the extreme settings (engine 0.16.18), version tag **0.16.18-r28**, goldens re-blessed. Design, sources, criteria and
numbers: `docs/research/r28-continent-regathering.md`.

## What
- `tectonics/sim.rs`: `slab_dipole` (on which side more floor sank), `overturn` and `update_overturn` (a one-sided mantle flow toward
  it, 5 cm/yr, growing over 100 Myr, dying down under a supercontinent). They replace the flow toward the slab pattern.
- `track_supercontinent`: a supercontinent must also be closely gathered (`SUPERCONTINENT_CLUSTERING` 0.55).
- `track_collisions`: plates weld after 70 Myr of contact (`COLLISION_MYR`) at any step length. `Contact` now holds that time, no area. The
  resistance is 2.75 cm/yr (`K_COLLISION_CM_YR`), from India and Tibet; it was 20.
- `tectonics/shape.rs`: `gathering` (body share and clustering) and `GatheringCycle`, printed by `examples/supercontinent_cycle.rs`.

## Result
32 worlds used for nothing before (ochre101–132), 2 Gyr, against the first model of this branch: 29 gather again (0 before), 14 % of the time gathered,
core share 0.737 → 0.802, 99th-percentile floor age 239 → 223 Myr, median plate speed 3.18 → 3.69 cm/yr (+16 %, limit 20 %). Every criterion set
before the runs is met. ochre133–164 are untouched, for reviewers.

**Two tests fail, and neither was changed:**
- `continent_shape`: on terraforge the largest landmass holds 75 % of the crust for 47.5 % of the time, limit 45 %. With the new measure it is 14 %. Moving the
  test's cadence to `GatheringCycle`, with every limit kept, makes it pass (note §7). The owner decides.
- `extreme_settings::the_smallest_planet_takes_the_longest_steps`: 48 km of sediment on one cell, limit 40 km. This is the known sediment-heap fault: master
  breaks the limit on 12 of 12 seeds within 200 Myr. The change to `tectonics/surface.rs` is meant to fix it.

`seafloor_age` passes (99th percentile 220.5 Myr, limit 245).

**One landform test is changed:** `sediment_in_a_flood_channel_is_cut_down_to_the_scoured_ground`. When it was changed, its
world (ridge-9, Draft) had only four flood-cut cells, all at sea level, so the case it needs did not occur. It raises each cell
and its old bed by 20 m. Its check of each cell, its limits and its seed are unchanged.

**The earlier supercontinent figures were measured wrongly**, here and in R24, R25 and R30: they counted continents strung together by
narrow necks (note §1).

## Weak points
- The overturn's speed and the clustering limit are tuned.
- At 1 Myr steps the clustering is a little lower (0.030 ± 0.013 over 16 worlds; the eight test worlds alone missed the limit set before).
- Trenches still ring half of every coast (R25 follow-up).
- Land share varies more between finished worlds: 19–30 % against 22–29 %, same mean (note §6).

## Tests
- `a_full_overturn_carries_plates_at_five_cm_per_yr`, `the_overturn_grows_toward_the_side_where_more_slabs_sank`,
  `the_overturn_drags_continents_harder_than_ocean_floor`, `trenches_and_a_small_base_slow_the_overturns_drift`
- `the_slab_record_and_the_overturn_survive_a_full_step`, `slabs_fade_faster_in_a_hotter_mantle`,
  `the_slab_record_does_not_depend_on_the_step_or_a_change_of_step`
- `only_closely_gathered_continents_turn_the_mantle_over`
- `a_collision_welds_after_the_same_time_at_any_step`, `a_collision_that_stops_runs_its_clock_back`,
  `a_collision_goes_on_when_one_of_its_plates_joins_a_third`, `a_collision_resists_with_under_twice_the_push_of_a_ridge`
- `only_ocean_floor_pushes_away_from_a_ridge`
- In `shape.rs`: `one_round_continent_is_fully_gathered_and_two_opposite_ones_are_not`, `a_narrow_neck_joins_a_landmass_but_not_a_body`,
  `gatherings_need_both_measures_and_join_across_short_gaps`

18 deliberate changes to the code were tried. 15 were caught at once, the other three (collision resistance, ridge push on continents, width of the stripped rim)
after adding or sharpening a test.

## Order
R28, then the points "To resolve after R28" in the R25 handoff, then R9.
