# Handoff: filled pits and river sediment that fit the ground (`feature/landform-level-faults`)

## Status

PR against `master` 10f7769, tag `0.16.19-levels` (SPEC changelog, §6.8b). Also tried on a local merge
with R28 (3bc82ae; 8b36f44 after it changes only a test and docs), which is not pushed.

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
| R28, 34 Draft | 1 (3.7 m) -> 0 | 14 -> 0 |
| master, 12 unused seeds | 1 (1.1 m) -> 0 | 4 -> 0 |
| R28, the same 12 seeds | 2 (1.1 and 2.3 m) -> 0 | 3 -> 0 |
| master, 5 Standard | 2 (3.0 and 1.5 m) -> 0 | 7 -> 0 |

## Still open

- Rivers hold 36 % less sediment on land at Standard, so there are fewer alluvial fans (141 -> 82 on
  5 worlds) and meander belts. `K_C` and the thresholds in `detect.rs` were not adjusted. Earth has 415
  fan-like river systems longer than 30 km (Hartley et al. 2010, figure from a search summary, source not
  opened). A world now records about 16 fans, before 28, so it had too few before and has fewer now.
- Sediment cut from river beds leaves the model, as the cut dams do: 1,880 km³ on 5 Standard worlds,
  0.3 % of the load.
- Overbank deposits are not taken from the load of the river: 513 km³ from nothing on these worlds
  (1,711 before), 0.1 % of the load.

## Where the sediment goes (5 Standard worlds, km³ over 15,000 years)

| | before | after |
|---|---|---|
| Supply | 544,710 | 544,710 |
| Laid in river cells | 112,284 | 72,365 |
| Into lakes | 36,642 | 38,616 |
| Into basins without an outlet | 16,809 | 19,389 |
| To the sea | 378,975 | 414,339 |

The last four add up to the supply, within rounding. Lakes, basins and the sea floor do not get
shallower by what arrives, before or after. Only deltas and the littoral drift use the sea share.
38 % of the drop in deposits lay under today's ice sheets.

## The test that was measured wrongly

`no_sediment_is_left_behind_a_dam_the_river_cut` compared today's drop with the difference between the
same two cells before the stage. On R28 thistle it reported 68.6 m for two cells that both stand at
0.5 m, because the sea floor there had filled in. It now takes the smaller of today's drop and its
increase. Without the dam cuts it still fails on thistle (66.6 m on master, 96.6 m on R28, limit 65).
Without the sediment cuts the constructed case beside it fails.
