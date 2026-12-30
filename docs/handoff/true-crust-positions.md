# Handoff: true crust positions (feature/true-crust-positions)

Status: engine 0.16.25-pos1, SPEC v0.4.40 (provisional). Measurements: `docs/research/true-crust-positions.md`.

## What
- `tectonics/sim.rs`: `CrustRef::position`, `nearest_parcel`, `parcel_positions`, `show_hidden_parcels`.
  Only `advect`, `resample_when_due` and the end of the substep loop call them.
- `SimState` is not saved, so saved histories need no change; they replay to the new result.
- Tests: `a_drifting_continent_keeps_its_shape_through_repeated_resampling` (2, 5 and 10 Myr steps; fails with
  the old scheme), `resampling_neither_loses_nor_doubles_the_parcels_of_a_plate`,
  `a_step_shows_nearly_every_parcel_of_a_plate` (through `step`),
  `parcels_beside_a_plate_boundary_start_again_at_cell_centers` and
  `a_parcel_too_far_from_its_cell_starts_again_at_the_center`.

## Open
- The actual land gains little: +0.010 ± 0.003 from the same start, nothing measurable in whole histories.
- Coastal plains keep more single-cell shallows (45 → 64 per Draft state, including cells with one sea
  neighbor; fully enclosed 2.9 → 6.2). 88 % are shallower than 100 m.
- `rivers_cut_glacial_dams_they_had_time_for` now tests only rivers at or above the water they flow into. Its search
  had landed on a river cell 2.7 m below the cell it flows into, where no river could cut a dam all the way.
  Master has such cells too. The limits are unchanged.
- `the_smallest_ocean_stays_a_sea_and_does_not_flood_the_land`: 1.19 % of the planet under lakes, limit 1 %.
- Merging with PR #43 conflicts in the version, the golden hashes and the SPEC, not in `sim.rs`.
