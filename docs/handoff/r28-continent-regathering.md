# Handoff: R28 continents that gather again (`feature/r28-continent-regathering`, PR #24)

Status: engine **0.16.21**, SPEC v0.4.33, on master with the landforms change (#39, engine 0.16.20), goldens blessed. All tests pass. Design, sources, criteria and
numbers: `docs/research/r28-continent-regathering.md`.

## What
- `tectonics/sim.rs`: `overturn` and `update_overturn`, an imposed one-sided mantle flow (5 cm/yr, tuned, growing over 100 Myr, dying down under a
  supercontinent). **It is what gathers the continents.** `slab_dipole` (on which side more floor sank) only chooses its direction; a random direction works
  as well (note §5.1). They replace the flow toward the slab pattern.
- `track_supercontinent`: a supercontinent must also be closely gathered (`SUPERCONTINENT_CLUSTERING` 0.55).
- `track_collisions`: plates weld after 70 Myr of contact (`COLLISION_MYR`) at any step length, sooner in a hotter mantle and on a smaller planet (`collision_time`). `Contact` holds that time, at most 70 Myr, and no area. The
  resistance is nominally 2.75 cm/yr (`K_COLLISION_CM_YR`) × mantle heat, from India and Tibet; it was 20.
- `interact`: shortening thickens crust with the convergence rate, no longer also with mantle heat (note §5.4). Arc magma keeps the factor.
- Resampling and the check for small shards run every 10 Myr, or at the first step after that (`RESAMPLE_MYR`, `SHARD_CHECK_MYR`) instead of every 5 steps. The same thing at the default step.
- `tectonics/shape.rs`: `gathering` (body share and clustering), `enclosed_sea` and `GatheringCycle`, printed by `examples/supercontinent_cycle.rs`.

## Result
Against master 0.16.19 on 24 worlds used for nothing before (ochre181–204), 2 Gyr: 21 have a gathering that follows an earlier one (1 on master), 17 % of the time gathered, 1.55 new gatherings per Gyr,
core share 0.731 → 0.798, 99th-percentile floor age 237 → 220 Myr, median plate speed 3.19 → 3.72 cm/yr (+17 %, limit 20 %). Land after 400 Myr 24.5 → 26.6 % of the globe.
Shelf sea in finished worlds at 2 Gyr 4.5 → 3.3 % (Earth 4.7). On 32 other seeds the second reviewer found 31, 18.8 ± 1.4 % of the time, 1.50 ± 0.10 per Gyr, speed +19 %; building to 400 Myr takes as long as on master.

Before the merge: 27 of 32 (ochre101–132) and 30 of 32 (ochre133–164, first cold review), 14 % of the time. Trapped seas did not get fewer (1.1 → 1.5 million km²).
Unused seeds for the next review: ochre205 and up, jade21 and up.

**`continent_shape` passes with a change the owner approved.** Its supercontinent part uses `GatheringCycle`, and the limit on terraforge's share of time assembled went from 45 to 30 %. Every other
limit and the seeds stayed. The old measure counted loosely joined continents as assembled: 2.42 assemblies per Gyr (limit 2.19) and 48.5 % of the time. The new one gives 1.21 and 15.3 %.
With the overturn off the test fails, at 0.04 assemblies per Gyr (limit 0.59). `SupercontinentCycle` stays: the test's fatness check and `examples/supercontinent_cycle.rs` use it.

Four `landforms` tests failed on engine 0.16.19. Engine 0.16.20 fixed the two faults behind them and gave two tests another world; all pass now.

`extreme_settings` passes. `seafloor_age` passes (99th percentile 232.8 Myr, limit 245).

**The earlier supercontinent figures were measured wrongly**, here and in R24, R25 and R30: they counted continents strung together by
narrow necks (note §1).

## Weak points
- The flow is imposed, not a result of the simulated slabs. Its speed and the clustering limit are tuned; repulsion weight 2, growth 100 Myr, fading 300 Myr and
  welding after 70 Myr are modeling choices.
- The simulation's supercontinent state holds 48 % of the time, the measure 17 % (note §5.2). A clustering limit of 0.70 instead of 0.55 gathered
  them for 37 % of the time (16 worlds, engine before 0.16.19) and nearer to Earth in clustering, but twice as often. 0.55 stays, because the owner wants supercontinents not too often. The cost: time gathered and clustering are below Earth's.
- Large planets gather rarely (2 Earth radii: 1 of 4 worlds, 2 % of the time), hot mantles and small planets more often than Earth (1.9 per Gyr at heat 2, 2.6 at 0.5 Earth radii). A cool mantle (0.5) gathers in 5 of 6.
- At 0.5 Earth radii land above 2 km covers 5.6 % of the globe against 3.9 on master (5.5 against 2.8 on the reviewer's worlds). The gathering causes it: 3.2 with the overturn off. At 1.5 and 2 radii it is 2.8 against 1.9 and 1.8 against 1.0
  (Earth 3.1), and plates at 2 radii move at 4.9 instead of 3.0 cm/yr; the cause is open (note §5.4).
- At 10 Myr steps land above 2 km covers 0.6 ± 0.2 points more than at 2 Myr steps (master 0.2 ± 0.2), and land stands 117 ± 35 m higher (master 147 ± 23).
- Every resampling rounds motion to whole cells, also the ones forced by plate events. Plates under about 1 cm/yr still lose motion (note §8).
- Results at 1 Myr steps match the default step within the errors, with a slight lean toward more gathering (note §6, engine before 0.16.19). At 5 and 10 Myr steps gathering matches too, but the mean floor
  age is 1.3 and 9.8 Myr higher; on master it is 7 and 22 Myr higher.
- Shelf seas are smaller than Earth's (3.3 against 4.7 % of the globe in finished worlds at 2 Gyr), and gatherings are short: half last 100 Myr or less.
- That a collision is shorter on a smaller planet is a scaling argument, not an observation (note §5.4).
- New gatherings per Gyr depend on the set of seeds: 1.0 to 1.6. The highest is as often as the published figure for Earth.
- One of ten worlds at ocean 0.2 froze over completely (basalt3, −55 °C); none of the ten did on master.
- The 8 and 4 °C of warming reported on 12 small-ocean worlds at ocean 0.2 and 0.3 were not reproduced on fresh worlds. Pooled: +0.7 ± 1.5 °C at 0.2 (44 worlds) and
  +0.5 ± 1.4 °C at 0.3 (36 worlds; ± is one standard error). With the climate of 0.16.22-ocean4 the same seeds are colder with R28's terrain, by 2.4 ± 0.9 and 3.8 ± 0.9 °C
  (`small-ocean-climate.md`).
- Trenches still ring half of every coast (R25 follow-up).
- Land share varies more between finished worlds: 19–30 % against 22–29 %, same mean (note §6).

## Tests
- `a_full_overturn_carries_plates_at_five_cm_per_yr`, `the_overturn_grows_toward_the_side_where_more_slabs_sank`,
  `the_overturn_drags_continents_harder_than_ocean_floor`, `trenches_and_a_small_base_slow_the_overturns_drift`
- `the_slab_record_and_the_overturn_survive_a_full_step`, `slabs_fade_faster_in_a_hotter_mantle`,
  `the_slab_record_does_not_depend_on_the_step_or_a_change_of_step`
- `only_closely_gathered_continents_turn_the_mantle_over`
- `a_collision_welds_after_the_same_time_at_any_step`, `a_collision_that_stops_runs_its_clock_back`,
  `a_collision_goes_on_when_one_of_its_plates_joins_a_third`, `a_collision_resists_in_proportion_to_mantle_heat`,
  `a_collision_is_shorter_in_a_hotter_mantle_and_on_a_smaller_planet`, `mantle_heat_adds_magma_but_no_shortening_when_the_plates_close_alike`,
  `continents_that_meet_again_after_a_long_collision_part_first`, `ocean_floor_sinking_under_a_continent_is_no_collision`,
  `plates_that_still_spread_along_more_of_their_boundary_do_not_weld`, `the_mantle_warms_under_joined_continents_from_their_first_contact`,
  `a_new_plate_does_not_inherit_the_collisions_of_the_one_whose_id_it_takes`
- `slow_crust_moves_as_far_as_its_plate_at_any_step`, `small_continental_pieces_drown_every_ten_myr_at_any_step`
- `only_ocean_floor_pushes_away_from_a_ridge`, `plate_events_make_the_moved_crust_the_new_reference_at_once`, `the_upwelling_follows_the_supercontinent_that_stands`
- In `shape.rs`: `one_round_continent_is_fully_gathered_and_two_opposite_ones_are_not`, `a_narrow_neck_joins_a_landmass_but_not_a_body`,
  `gatherings_need_both_measures_and_join_across_short_gaps`, `a_gathering_starts_at_three_quarters_and_ends_under_two_thirds`,
  `a_broad_ring_counts_as_gathered_but_shows_the_sea_it_encloses`

Of the author's 18 deliberate changes to the code, three passed at first; of the reviewer's ten, seven. Tests now catch all of them.

## Order
R28, then the points "To resolve after R28" in the R25 handoff, then R9.
