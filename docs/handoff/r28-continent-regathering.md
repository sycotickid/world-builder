# Handoff: R28 continents that gather again (`feature/r28-continent-regathering`, PR #24)

Status: on master with the extreme settings (engine 0.16.18), version tag **0.16.18-r28**, goldens re-blessed. Design, sources, criteria and
numbers: `docs/research/r28-continent-regathering.md`.

## What
- `tectonics/sim.rs`: `overturn` and `update_overturn`, an imposed one-sided mantle flow (5 cm/yr, tuned, growing over 100 Myr, dying down under a
  supercontinent). **It is what gathers the continents.** `slab_dipole` (on which side more floor sank) only chooses its direction; a random direction works
  as well (note §5.1). They replace the flow toward the slab pattern.
- `track_supercontinent`: a supercontinent must also be closely gathered (`SUPERCONTINENT_CLUSTERING` 0.55).
- `track_collisions`: plates weld after 70 Myr of contact (`COLLISION_MYR`) at any step length. `Contact` now holds that time, no area. The
  resistance is nominally 2.75 cm/yr (`K_COLLISION_CM_YR`), from India and Tibet; it was 20.
- Resampling and the check for small shards run every 10 Myr, or at the first step after that (`RESAMPLE_MYR`, `SHARD_CHECK_MYR`) instead of every 5 steps. The same thing at the default step.
- `tectonics/shape.rs`: `gathering` (body share and clustering), `enclosed_sea` and `GatheringCycle`, printed by `examples/supercontinent_cycle.rs`.

## Result
32 worlds used for nothing before (ochre101–132), 2 Gyr, against the first model of this branch: 27 have a gathering that follows an earlier one (0 before), 14 % of the time gathered,
core share 0.737 → 0.802, 99th-percentile floor age 239 → 223 Myr, median plate speed 3.18 → 3.69 cm/yr (+16 %, limit 20 %). Every criterion set
before the runs is met.

The first cold review ran ochre133–164 against master: 30 of 32 have a gathering that follows an earlier one (0 on master), 14.4 % of the time gathered, core share 0.733 → 0.797, floor age 235 → 222 Myr,
speed 3.19 → 3.67 cm/yr. Trapped seas do not get fewer (1.1 → 1.5 million km²). Unused seeds for the next review: ochre165 and up.

**One test fails, and it was not changed:**
- `continent_shape`: on terraforge the largest landmass holds 75 % of the crust for 47.5 % of the time, limit 45 %. With the new measure it is 14 %. Moving the
  test's cadence to `GatheringCycle`, with every limit kept, makes it pass (note §7). The owner decides.

`extreme_settings::the_smallest_planet_takes_the_longest_steps` failed before the crust was resampled every 10 Myr (48 km of sediment on one cell, limit 40 km) and passes now.
The sediment-heap fault behind it remains and has its own change to `tectonics/surface.rs`.

`seafloor_age` passes (99th percentile 220.5 Myr, limit 245).

**The earlier supercontinent figures were measured wrongly**, here and in R24, R25 and R30: they counted continents strung together by
narrow necks (note §1).

## Weak points
- The flow is imposed, not a result of the simulated slabs. Its speed and the clustering limit are tuned; repulsion weight 2, growth 100 Myr, fading 300 Myr and
  welding after 70 Myr are modeling choices.
- The simulation's supercontinent state holds 51 % of the time, the measure 14 % (note §5.2). A clustering limit of 0.70 instead of 0.55 gathers
  them for 37 % of the time and nearer to Earth in clustering, but twice as often. 0.55 stays, because the owner wants supercontinents not too often. The cost: time gathered and clustering are below Earth's.
- Few gatherings in a cool mantle (heat 0.5: 1 of 4 worlds, 0.3 % of the time) and on a large planet (1.5 Earth radii: 1 of 4, 1.9 %).
- Every resampling rounds motion to whole cells, also the ones forced by plate events. Plates under about 1 cm/yr still lose motion (note §8).
- Results at 1 Myr steps match the default step within the errors, with a slight lean toward more gathering (note §6). At 5 and 10 Myr steps gathering matches too, but the mean floor
  age is 3.5 and 9 Myr higher; on master it is 8 and 22 Myr higher.
- Long steps build towers on default planets, taller with R28: tallest cell at 10 Myr steps 41 km against 24 on master (medians), at 5 Myr 14.1 against 9.8.
- Trenches still ring half of every coast (R25 follow-up).
- Land share varies more between finished worlds: 19–30 % against 22–29 %, same mean (note §6).

## Tests
- `a_full_overturn_carries_plates_at_five_cm_per_yr`, `the_overturn_grows_toward_the_side_where_more_slabs_sank`,
  `the_overturn_drags_continents_harder_than_ocean_floor`, `trenches_and_a_small_base_slow_the_overturns_drift`
- `the_slab_record_and_the_overturn_survive_a_full_step`, `slabs_fade_faster_in_a_hotter_mantle`,
  `the_slab_record_does_not_depend_on_the_step_or_a_change_of_step`
- `only_closely_gathered_continents_turn_the_mantle_over`
- `a_collision_welds_after_the_same_time_at_any_step`, `a_collision_that_stops_runs_its_clock_back`,
  `a_collision_goes_on_when_one_of_its_plates_joins_a_third`, `a_collision_resists_alike_in_a_hot_and_a_cool_mantle`,
  `plates_that_still_spread_along_more_of_their_boundary_do_not_weld`, `the_mantle_warms_under_joined_continents_from_their_first_contact`,
  `a_new_plate_does_not_inherit_the_collisions_of_the_one_whose_id_it_takes`
- `slow_crust_moves_as_far_as_its_plate_at_any_step`, `small_continental_pieces_drown_every_ten_myr_at_any_step`
- `only_ocean_floor_pushes_away_from_a_ridge`
- In `shape.rs`: `one_round_continent_is_fully_gathered_and_two_opposite_ones_are_not`, `a_narrow_neck_joins_a_landmass_but_not_a_body`,
  `gatherings_need_both_measures_and_join_across_short_gaps`, `a_gathering_starts_at_three_quarters_and_ends_under_two_thirds`,
  `a_broad_ring_counts_as_gathered_but_shows_the_sea_it_encloses`

Of the author's 18 deliberate changes to the code, three passed at first; of the reviewer's ten, seven. Tests now catch all of them.

## Order
R28, then the points "To resolve after R28" in the R25 handoff, then R9.
