# Handoff: R28 re-gathering of dispersed continents (`feature/r28-continent-regathering`, PR #24)

Status: on master with R25 (engine 0.16.16), prepared as **engine 0.16.18**, SPEC v0.4.29, goldens re-blessed.
0.16.17 and v0.4.28 are held by PR #35; the numbers are settled at merge. Design, criteria and numbers:
`docs/research/r28-continent-regathering.md`.

## What
- `tectonics/sim.rs::SlabRecord` and `SimState::slabs`: where slabs sank, fading over 300 Myr, spread evenly
  at the start and sized by `steady_slab_mass`.
- `update_kinematics` fills the record (`convergence_across`) and drags each plate with the flow toward the
  recorded slabs, continents 2.5 times harder. `MANTLE_FLOW_CM_PER_YR` = 11.

## Result
**Not ready to merge: `continent_shape` fails** on one check. Terraforge's supercontinent from 2000 to 2700 Myr lasts
700 Myr, limit 600. `seafloor_age` passes. No test was changed (note §7).

At 11 cm/yr on 32 new seeds (dolomite1–32), 3 Gyr: assemblies per Gyr 0.74 → 1.55, time assembled 15 → 31 %, mean first
breakup 198 → 160 Myr, latest 260. All written criteria are met, at 10 as well as at 11, including "no first breakup
over 600 Myr", which 11 failed on the review's seeds before the start was corrected (1040 and 800 Myr).

**The start** holds the slabs of a steady subduction at Earth's rate of floor renewal instead of the slow first step's
flux: 0.71 of the later mean instead of 0.24–0.57. The flow under continents at 400 Myr is 1.7 cm/yr instead of 2.7,
against 0.7 at 1000 Myr. What remains comes mostly from trenches ringing the one starting landmass.

**What got worse:** the oldest seafloor (99th percentile +6.2 ± 1.6 Myr on 48 seeds, +1.7 ± 2.2 on 32 others, limit 245,
now 240.5), roundness of dispersed continents (0.524 → 0.500), and 7 of 32 worlds are assembled for at least 45 % of the
time (none before), one of them for more than half.

## Tests
- `mantle_flow_converges_on_the_recorded_slabs`
- `sinking_floor_is_recorded_where_it_sinks_in_proportion_to_its_flux`
- `the_slab_record_gains_the_area_of_floor_that_sinks`
- `a_timeline_starts_with_the_slabs_of_a_steady_earth`
- `the_first_slab_record_is_near_its_later_mean`
- `trenches_and_a_small_base_slow_the_drift_toward_the_graveyard`
- `convergence_at_a_triple_junction_averages_the_plates_across_it`
- `the_slab_record_does_not_depend_on_the_step_or_a_change_of_step`
- `the_first_trenches_do_not_set_the_mantle_flow_and_old_slabs_fade`
- `plates_drift_toward_the_slab_graveyard_at_the_speed_of_the_flow`
- `mantle_flow_drags_continents_harder_than_ocean_floor`
- For R25: `a_start_beside_a_continent_is_recorded_as_a_margin_start`, and `start.kind` in
  `a_boundary_start_pushes_the_old_plate_once_and_splits_nothing`

Each fails when its rule is broken: 19 deliberate changes tried earlier and 12 more after the review, all caught.

## To reassess later
- The worlds that stay assembled for long, and the strong flow of the first 600 Myr.
- `continent_shape` rests on eight worlds, and some of its checks on terraforge alone, so passing is partly chance
  (note §7).
- A slab still hanging from its plate counts in both the slab pull and the flow (about 5 % of the record).

Peaks were checked and are not on the list: on average they do not grow (note §6).

## Order
R28, then the points "To resolve after R28" in the R25 handoff, then R9.
