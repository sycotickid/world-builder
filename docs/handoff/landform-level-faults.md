# Handoff: filled pits and river sediment that fit the ground (`feature/landform-level-faults`)

## Status

PR against `master` 10f7769, tag `0.16.19-levels` (SPEC changelog, §6.8b). Also tried on a local merge
with R28 (dd9e2cb), which is not pushed.

- **Fills.** `basins::resolve` leaves hollows alone that are older than the stage, but filled a cell
  beside one to the hollow's spill level. The cell then stood up to 3.8 m above its way out. Each
  cell is now raised just above the cell it drains into.
- **Walls of sediment.** `rivers::sediment` put 15,000 years of load down in one step. It now takes
  `DEP_STEPS` = 15. In a trial before the last change, 60 steps gave at most 2 % more sediment.
- **No sediment under today's ice sheets.** With deposits there, 5 steps of 38-73 m stay on 34 Draft
  and 5 Standard worlds: the river cannot cut them, because its ice-free time is zero.
- **Sediment is cut like a dam** (`cut_dams`), but only to the slope that carries the load
  (`Trace::graded_slope`).

## Measured, before and after

Fill: highest filled cell above its way out. Steps: drops of 30 m or more between river cells, both
now and compared with the same two cells before the stage.

| Worlds | Worlds with a fill over 1 m | Steps |
|---|---|---|
| master, 34 Draft | 1 (3.8 m) -> 0 | 7 -> 0 |
| R28, 34 Draft | 2 (3.7 and 2.9 m) -> 0 | 16 -> 1 |
| master, 12 unused seeds | 1 (1.1 m) -> 0 | 4 -> 0 |
| R28, the same 12 seeds | 2 (1.1 and 2.3 m) -> 0 | 3 -> 0 |
| master, 5 Standard | 2 (3.0 and 1.5 m) -> 0 | 7 -> 0 |

The step left on R28 (saffron, 59 m) is not steeper than the slope the river needs for its load (60 m).

## Still open

- `no_sediment_is_left_behind_a_dam_the_river_cut` compares today's drop with the difference between
  the same two cells before the stage. Where sea floor became land, two cells that are level today
  count as a steep drop. On R28 thistle this gives 68.6 m (limit 65) for a drop of 0 m. Master has the
  same in worlds the test does not use (kepler 107.2 m, drop 0). The test should take the smaller of
  the two.
- Rivers hold about a third less sediment on land, so there are fewer alluvial fans and meander belts.
  `K_C` and the thresholds in `detect.rs` were not adjusted.
