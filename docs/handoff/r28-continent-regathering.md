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
700 Myr, limit 600. That bridges three breaks under 100 Myr; the longest unbroken stretch is 350 Myr. `seafloor_age` passes. No test was changed (note §7).

At 11 cm/yr on 32 new seeds (dolomite1–32), 3 Gyr: assemblies per Gyr 0.74 → 1.55, time assembled 15 → 31 %, mean first
breakup 198 → 160 Myr, latest 260. `continent_shape` was one of the written criteria, and it fails; the others are met, at 10 as
well as at 11. First breakup means the first
time the largest landmass holds under 65 % of the continents (raw); figures that bridge short breaks are in note §6.

**The start** holds the slabs of a steady subduction at Earth's rate of floor renewal, because the first step it was
sized from before does not represent the world: 0.71 of the later mean instead of 0.24–0.57. It has no measurable
effect on first breakups. On the same 35 worlds, flow under the continents at 400 Myr falls from 2.66 to 2.25 cm/yr, and
does not change clearly from 600 Myr on. It stays well above the later ≈ 0.7, which comes from the starting layout.

**Starting supercontinents come back too soon.** On the second review's 32 seeds, worlds that start assembled are
assembled again for 54 % of 600–900 Myr (9 % on master), and the median gap after the first breakup falls from 650 to
290 Myr (Earth ≈ 430). Two of 64 worlds hold one supercontinent for 1420 and 1830 Myr.
Cause: the first slabs all lie opposite the only landmass, and the model weighs that one-sided part too heavily. A
physical fix on the local branch `feature/r28-slab-weight-flow` removes this but misses one criterion: its median gap is 645 Myr, limit 600
(note §6).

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

Each fails when its rule is broken: 19 deliberate changes tried earlier and 15 more after the reviews, all caught.

## To reassess later
- The worlds that stay assembled for long.
- The strong flow of the first 600 Myr and the regathering it causes (note §6).
- The start's scaling with planet radius and mantle heat: it is 0.5 to 2.6 times the later mean
  over radius 0.3–2 and heat 0.5–4.
- `continent_shape` rests on eight worlds, and some of its checks on terraforge alone, so passing is partly chance
  (note §7).
- A slab still hanging from its plate counts in both the slab pull and the flow (about 5 % of the record).

Peaks were checked and are not on the list: on average they do not grow (note §6).

## Order
R28, then the points "To resolve after R28" in the R25 handoff, then R9.
