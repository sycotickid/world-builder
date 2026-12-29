# Handoff: filled pits and river sediment that fit the ground (`feature/landform-level-faults`)

## Status

PR against `master` 10f7769, engine 0.16.20, SPEC v0.4.32 (§6.8b). Also tried on a local merge with R28
(3bc82ae; 8b36f44 after it changes only a test and docs), which is not pushed.

- **Fills.** `basins::resolve` leaves hollows alone that are older than the stage, but filled a cell
  beside one to the hollow's spill level. The cell then stood up to 3.8 m above its way out. Each
  cell is now raised just above the cell it drains into.
- **No sediment under today's ice sheets**, because the river cannot cut it there: its ice-free time is
  zero. Without this rule 5 steps of 38-73 m stay on 34 Draft and 5 Standard worlds.
- **Sediment is cut like a dam** (`cut_dams`), but only to the slope that carries the load
  (`Trace::graded_slope`). These two rules remove the steps in the table below. With them, a single
  step of deposition leaves none either (24 Draft worlds of the review).
- **15 steps of 1,000 years** (`DEP_STEPS`) stop the overshoot. The single step piled up to 60 m on one
  cell. With it, rivers would have to cut 7 (master) to 13 times (R28) as much sediment again, and cut
  sediment leaves the model.
- **Time step.** 60 steps lay 0.3-2.6 % less than 15 on Draft and up to 6 % less on Standard; on High 240
  steps lay 5 % less (review's worlds). An earlier version of this note said "at most 2 % more". That trial
  also capped each step at the graded slope. With the cap, 15 steps lay too little, so finer steps add
  sediment; without it they lay too much, so finer steps take some away. The cap was dropped.
- **Fans and meander belts** are found from the sediment that still lies there. `cut_dams` takes river
  sediment off `Trace::fluvial_dep` first; `Trace::cut_dam` holds only the cut in glacial deposits.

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

## Sediment, fans and meander belts, before and after

"Before, new count" is master with the fans and belts found from the sediment that still lies there.

| Worlds | Laid by rivers (km³) | Fans: before / before, new count / now | Belts |
|---|---|---|---|
| master, 5 Standard | 113,996 -> 72,879 (-36 %) | 141 / 111 / 64 | 27 / 22 / 14 |
| master, 34 Draft | 472,159 -> 332,172 (-30 %) | 251 / 165 / 89 | 205 / 172 / 126 |
| master, 3 Standard of the review | 42,463 -> 19,329 (-54 %) | 48 / 36 / 13 | 16 / 15 / 6 |
| R28, the same 3 | 40,760 -> 27,131 (-33 %) | 39 / 24 / 14 | 20 / 20 / 16 |

The drop therefore varies a lot between worlds. So does the share of it that lay under today's ice
sheets: 38 % on the 5 Standard worlds, 13 to 60 % on the review's sets of worlds.

## Still open

- Alluvial fans are too few. `K_C` and the thresholds in `detect.rs` were not adjusted. Earth has 415
  fan-like river systems longer than 30 km (Hartley et al. 2010, figure from a search summary, source not
  opened). A Standard world records about 13.
- River sediment on a cut dam goes down with the dam to the water below, not to the graded slope, as
  before. All sediment that rivers cut leaves the model: 20,148 km³ on the 5 Standard worlds, 3.7 % of the
  load (31,597 before). 1,880 km³ of it lay on cells without glacial deposits.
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

## The test that was measured wrongly

`no_sediment_is_left_behind_a_dam_the_river_cut` compared today's drop with the difference between the
same two cells before the stage. On R28 thistle it reported 68.6 m for two cells that both stand at
0.5 m, because the sea floor there had filled in. It now takes the smaller of today's drop and its
increase. Without the dam cuts it still fails on thistle (66.6 m on master, 96.6 m on R28, limit 65).
Without the sediment cuts the constructed case beside it fails.
