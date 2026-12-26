# Handoff: R28 re-gathering of dispersed continents (`feature/r28-continent-regathering`, PR #24)

Status: on master with the landform outlets (engine 0.16.17), prepared as **engine 0.16.18**, SPEC v0.4.29, goldens
re-blessed. That merge did not change the plate history. Design, criteria and numbers:
`docs/research/r28-continent-regathering.md`.

## What
- `tectonics/sim.rs::SlabRecord` and `SimState::slabs`: how much floor sank and where, fading over 300 Myr / mantle heat.
  A timeline starts with an empty record.
- `update_kinematics` fills the record (`convergence_across`) and drags each plate with the flow toward the
  recorded slabs, continents 2.5 times harder. The flow grows with the amount of slab. `MANTLE_FLOW_CM_PER_YR` = 6.
- `DEGREE_2_RESPONSE` = 3.2, the weight of the two-sided part of the slab pattern, from Stokes flow in a spherical shell. Other
  viscosity profiles give 2.7–4.4.

## Result
On 32 unused seeds (travertine1–32), 3 Gyr: assemblies per Gyr 0.90 → 1.25, time assembled 14 → 26 %, mean first breakup
182 → 187 Myr. `continent_shape` and `seafloor_age` pass, unchanged.

**One landform test is changed:** `sediment_in_a_flood_channel_is_cut_down_to_the_scoured_ground`. With the new plate history its
world (ridge-9, Draft) has only four flood-cut cells, all at sea level, so the case it needs no longer occurred. It now raises each cell
and its old bed by 20 m. Its check of each cell, its limits and its seed are unchanged, and it still fails when the rule is broken.

**One criterion is missed.** The median gap from the first breakup to the next assembly is 645 Myr, limit 300–600 (20 worlds, 95 % range
465–860). The limit stays, and the strength was not chosen again.

**Weak points:**
- Episodes of 1240 and 1100 Myr, and two worlds assembled 63 and 64 % of the time.
- The strength window is narrow: of 5, 6, 7, 8 and 9 cm/yr only 6 passed the tuning.
- A lone slab weakly pushes the surface away beyond about 108°, because only two orders of the pattern are kept.
- `continent_shape` passes partly by luck: random sets of eight worlds pass 47 % of the time, against 70 % on master. The 64
  worlds they come from include the 24 tuning seeds.
- The oldest seafloor (99th percentile) goes from 238.7 to 242.3 Myr, limit 245. Dispersed continents are less rounded, 0.517 → 0.495.
- R7 at 2000 Myr goes from 0.877 to 0.840 on 12 worlds (−0.036 ± 0.025), mostly climate shares and high land. The polar share
  now ranges from 4 to 33 %, which follows from where the land lies (note §6).

**The earlier models at 10 and 11 cm/yr were replaced.** Their flow ignored how much slab had sunk and weighed the one-sided part
of the pattern too heavily, so most starting supercontinents came back by about 600 Myr (note §8).

## Tests
- `mantle_flow_converges_on_the_recorded_slabs`
- `sinking_floor_is_recorded_where_it_sinks_in_proportion_to_its_flux`
- `the_slab_record_gains_the_area_of_floor_that_sinks`
- `trenches_and_a_small_base_slow_the_drift_toward_the_graveyard`
- `convergence_at_a_triple_junction_averages_the_plates_across_it`
- `the_slab_record_does_not_depend_on_the_step_or_a_change_of_step`
- `slabs_fade_faster_in_a_hotter_mantle`
- `plates_drift_toward_the_slab_graveyard_at_the_speed_of_the_flow` (mantle heat 0.5, 1 and 3, three planet radii)
- `mantle_flow_drags_continents_harder_than_ocean_floor`
- For R25: `a_start_beside_a_continent_is_recorded_as_a_margin_start`, and `start.kind` in
  `a_boundary_start_pushes_the_old_plate_once_and_splits_nothing`

Each fails when its rule is broken: 14 deliberate changes to the present model were tried, all caught.

## To reassess later
- The gap after the first breakup, and the worlds that stay assembled for long.
- The strength, if later work changes plate speeds or subduction.
- `continent_shape` rests on eight worlds, and some of its checks on terraforge alone (note §7).
- A slab still hanging from its plate counts in both the slab pull and the flow (about 5 % of the record).
- The effect of the step length and of the dispersal flow was measured only with an earlier model (note §4).

## Order
R28, then the points "To resolve after R28" in the R25 handoff, then R9.
