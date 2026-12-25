# Handoff: R28 re-gathering of dispersed continents (`feature/r28-continent-regathering`, PR #24)

Status: on master with R25 (engine 0.16.16), prepared as **engine 0.16.18**, SPEC v0.4.29, goldens re-blessed.
0.16.17 and v0.4.28 are held by PR #35; the numbers are settled at merge. Design, criteria and numbers:
`docs/research/r28-continent-regathering.md`.

**Not ready to merge: `continent_shape` fails.** Kepler's core share at 2000 Myr is 0.6499 against a floor of 0.65
(note §7). The strength is to be decided; no test was changed.

## What
- `tectonics/sim.rs::SlabRecord` and `SimState::slabs`: where slabs sank, fading over 300 Myr, spread evenly
  at the start.
- `update_kinematics` fills the record (`convergence_across`) and drags each plate with the flow toward the
  recorded slabs, continents 2.5 times harder. `MANTLE_FLOW_CM_PER_YR` = 10.

## Result
On 32 seeds not used in tuning, 3 Gyr: assemblies per Gyr 0.93 → 1.34, time assembled 17 → 25 %, mean first
breakup 193 → 153 Myr. All criteria set before the runs are met on these seeds, except that `continent_shape`,
which runs its own eight worlds, fails. Mean core share does not fall.

## Tests
- `mantle_flow_converges_on_the_recorded_slabs`
- `sinking_floor_is_recorded_where_it_sinks_in_proportion_to_its_flux`
- `convergence_at_a_triple_junction_averages_the_plates_across_it`
- `the_slab_record_does_not_depend_on_the_step_or_a_change_of_step`
- `the_first_trenches_do_not_set_the_mantle_flow_and_old_slabs_fade`
- `plates_drift_toward_the_slab_graveyard_at_the_speed_of_the_flow`
- `mantle_flow_drags_continents_harder_than_ocean_floor`
- For R25: `a_start_beside_a_continent_is_recorded_as_a_margin_start`, and `start.kind` in
  `a_boundary_start_pushes_the_old_plate_once_and_splits_nothing`

Each fails when its rule is broken: 19 deliberate changes tried, all caught.

## Open
- Time assembled is at the low edge of Earth's 25–40 %. A pull of 12 cm/yr gives 40 % but gathers continents too
  often and holds some together too long.
- Peaks above 9 km on two of eight finished worlds at 400 Myr (none before).
- A slab still hanging from its plate counts in both the slab pull and the flow (about 5 % of the record).
- The checks of `continent_shape` on terraforge alone are partly luck: about 1 world in 6 to 8 would miss one,
  with or without the pull (note §7).

## Order
R28, then the points "To resolve after R28" in the R25 handoff, then R9.
