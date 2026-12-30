# Handoff: true crust positions (feature/true-crust-positions)

Status: engine 0.16.26-pos2, SPEC v0.4.40 (provisional). Measurements: `docs/research/true-crust-positions.md`.

## What
- `tectonics/sim.rs`: `CrustRef::position`, `nearest_parcel`, `Lodgers` (which parcels lie in a cell),
  `Passing` and `show_hidden_parcels` (room for hidden parcels), `gap_cell`, `parcel_positions`, `overrides`,
  `shows_its_own_ground`.
- `SimState` is not saved, so saved histories need no change; they replay to the new result.
- Tests: shape of a drifting continent, area of a continent beside a boundary at 0.4–5 cm/yr, opening of slow
  ridges, age of floor in an open gap, passing on of hidden parcels, tips and notches of coasts. Taking out any
  one of the rules makes a test fail.

## Open
- History takes about 37 % more processor time. `make_room` (sequential) and `Lodgers::of` are the largest parts.
- At 10 Myr steps, mantle heat 0.3 and radius 2, more continental crust is lost by advection than on 0.16.26.
- Twice as many single cells of sea in the land, and a quarter less volcanic arc.
- `rivers_cut_glacial_dams_they_had_time_for` now tests only rivers at or above the water they flow into. Its search
  had landed on a river cell 2.7 m below the cell it flows into, where no river could cut a dam all the way.
  Master has such cells too. The limits are unchanged.
