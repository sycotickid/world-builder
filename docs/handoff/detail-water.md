# Handoff: water in the detail (`feature/detail-water`)

## Status

PR against `master` 3ed5785 (0.16.28), engine 0.16.28-water1, SPEC v0.4.42, design in `docs/design/detail-erosion.md`.
Only the detail and the river tiles change. Golden hashes stay, so no world needs to be simulated again.

## Faults and causes

| Fault | Cause | Fix |
|---|---|---|
| Lakes end in cliffs | a cell was pinned to the lake level where its mesh triangle touched a lake and the coarse bed was lower, which is also true of slopes that fall away outside | the lake ends halfway between its mesh cells and the others, as on the maps; the shore has a least height (`lake_level`, `lake_rims`) |
| Looped channels | where trunks cross, cells were claimed in turn and could point back at each other; the solver skips a loop with all land upstream | the larger river owns a crossing, and a loop opens at its lowest cell with a way out (`open_loops`) |
| Rivers counted twice | pieces were lengthened past their joints, so two of them crossed the rim; trunks starting just inside also got the water of the level above | only a piece that itself crosses the rim brings water (`s <= 1`) |
| Rivers in the sea | trunks ran to the middle of the mesh cell they end in, and land beside the sea drained to the depth of the sea floor | trunks end at the coast (`coast_between`), and the base level is the sea level |
| Dashes | fixed with the river lines of 0.16.28 | tiles now also show their rivers before the patches beside them are solved |
| River walls | 1. a river head had no planned area and so the steepest slope allowed (fixed in 0.16.28). 2. in plains the mean constraint steepened the river while the land beside it could not follow | a river with lower land on all sides flattens until it lies in a valley (`above_its_banks`) |

## Measured

Base is 90d408c (0.16.26-ice6), whose detail code is that of 0.16.28. The same seven worlds made on 0.16.28 differ only in the
version they record. Seeds delta1 to delta4 (Standard, default
settings) and rime1 (ice on 29 % of the land), not used for the design. All land at 4 km, one world per column:

| | Base | Now |
|---|---|---|
| Lake edge more than 1 m above the land beside it (%) | 21 / 23 / 37 / 26 / 22 | 0 |
| Largest such drop (m) | 3,432 / 3,114 / 3,321 / 2,874 / 2,822 | 1 (outlet) |
| Lake area, share of the coarse lakes | 0.75 / 0.70 / 0.80 / 0.74 / 0.65 | 0.96 / 0.94 / 0.94 / 0.95 / 0.91 |
| Lakes missing | 8 / 11 / 9 / 1 / 9 | 0 |
| Patches with a loop (%) | 12 / 20 / 17 / 17 / 14 | 0 |
| Largest climb along a channel (m) | 397 / 445 / 377 / 379 / 289 | 0 |
| Cells of rivers over 5,000 m³/s with 1.8 to 2.3 times their water (%) | 1.2 / 2.8 / 2.2 / 5.1 / 0.4 | 0.03 / 0 / 0.03 / 0 / 0.01 |
| Trunk length drawn in the sea (%) | 1.8 / 1.9 / 2.1 / 1.9 / 2.6 | 0.10 / 0.09 / 0.07 / 0.10 / 0.10 |
| Trunks that end on land beside water | 185 / 150 / 167 / 159 / 119 | 9 / 1 / 7 / 5 / 3 |
| River cells over 100 m above the land around them | 878 / 1,295 / 935 / 527 / 926 | 26 / 2 / 13 / 13 / 9 |
| Mean step where two patches meet (m) | 64 / 52 / 48 / 42 / 52 | 57 / 48 / 44 / 37 / 48 |
| Solve time (s) | 760 / 730 / 532 / 350 / 719 | 716 / 666 / 520 / 308 / 699 |

Around the eight highest places of a world (1 km / 250 m), the highest river wall falls from 148 to 0 m (poppy2), 162 to 1 m
(poppy3) and 101 to 3 m (delta1). Highest peaks: poppy2 8.95 / 9.50 to 8.45 / 8.71 km, delta1 9.01 / 9.03 to 8.86 / 8.98 km, rime1
9.22 / 9.31 to 9.02 / 9.23 km. No highest point is a river.

## Missed and open

- Five river cells on all worlds at 4 km still count as more than 300 m above their surroundings (delta1 3, delta4 1, rime1 1). The four on
  delta1 and delta4 are mouths 1 to 10 m above the sea beside a steep sea floor, which the measure takes for land; rime1 was not looked at.
- Small lines that end at nothing: 0 to 0.4 % on four worlds, 4.6 % on delta2 (9 of 196; the limit was 2 %). Their channels lie in
  different places in two patches and do not meet within 64 cells. Twice the way leaves 2.5 % but asks for 23 % more patches.
- At the 1 km and 250 m sites, single worlds miss the seam limit (5 %) or the drainage limit (0.1 points), others improve by as
  much. Over all five worlds the mean step between patches goes from 19.2 to 19.4 m at 1 km and from 29.0 to 27.2 m at 250 m.
- Land at 4 km is 1.1 to 1.7 % lower on average (1 % was expected).
- More shores stand under steep land: 2.4 to 5.3 % of the lake edge has land over 300 m higher in the next 4 km cell (base 0.3 to 1.4 %).
  Ordinary land cells have such steps at 4.3 to 6.7 %.
- Lakes keep the straight outline of the map polygons.
- The water of two rivers that come over a border close together can be drawn twice for a short stretch, and a few lines end in open
  ground at zoom 5 to 7.
- **Steep ground beyond the walls (not changed here).** The solver bounds the slope only along the way of the water. In mountains at
  250 m (poppy3), steps over 300 m between neighbors are 1.4 % of all pairs, and none of them lies along a flow path. The higher cell drains
  by 11 m on average to its own neighbor, while the cell on its other side, which drains elsewhere, is over 300 m lower. Routes come
  from the surface of the previous step and the heights are then built anew along them, so this never settles: 15, 40 and 120
  steps give 1.5, 1.4 and 1.4 %. Bounding the final surface to a slope of 0.85 in all eight directions removes them all, lowers 10 % of the
  cells (11 m averaged over all) and the highest peak by 22 m. That could be a last step of the solver; it changes the look of all
  mountains.
