# Handoff: water in the detail (`feature/detail-water`)

## Status

PR against `master` 20f1463 (0.16.29), engine 0.16.29-water1, SPEC v0.4.42, design in `docs/design/detail-erosion.md`.
Only the detail and the river tiles change. Golden hashes stay, so no world needs to be simulated again.

## Faults and causes

| Fault | Cause | Fix |
|---|---|---|
| Lakes end in cliffs | a cell was pinned to the lake level where its mesh triangle touched a lake and the coarse bed was lower, which is also true of slopes that fall away outside | the lake ends halfway between its mesh cells and the others, as on the maps; the shore has a least height (`lake_level`, `lake_rims`) |
| Looped channels | where trunks cross, cells were claimed in turn and could point back at each other; the solver skips a loop with all land upstream | the larger river owns a crossing, and a loop opens at its lowest cell with a way out (`open_loops`) |
| Rivers counted twice | pieces were lengthened past their joints, so two of them crossed the rim; trunks starting just inside also got the water of the level above | only a piece that itself crosses the rim brings water, and only its own (`Trunks::carried`, `Trunks::added`) |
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
| Largest climb along a fixed trunk channel (m) | 397 / 445 / 377 / 379 / 289 | 0 |
| Cells of rivers over 5,000 m³/s with 1.8 to 2.3 times their water (%) | 1.2 / 2.8 / 2.2 / 5.1 / 0.4 | 0.03 / 0 / 0.03 / 0 / 0.01 |
| Trunk length drawn in the sea (%) | 1.8 / 1.9 / 2.1 / 1.9 / 2.6 | 0.10 / 0.09 / 0.07 / 0.10 / 0.10 |
| Trunks that end on land beside water | 185 / 150 / 167 / 159 / 119 | 9 / 1 / 7 / 5 / 3 |
| River cells over 100 m above the land around them | 878 / 1,295 / 935 / 527 / 926 | 26 / 2 / 13 / 13 / 9 |
| Mean step where two patches meet (m) | 64 / 52 / 48 / 42 / 52 | 57 / 48 / 44 / 37 / 48 |
| Solve time (s) | 760 / 730 / 532 / 350 / 719 | 716 / 666 / 520 / 308 / 699 |

Around the eight highest places of a world (1 km / 250 m), the highest river wall falls from 148 to 0 m (poppy2), 162 to 1 m
(poppy3) and 101 to 3 m (delta1). Highest peaks: poppy2 8.95 / 9.50 to 8.45 / 8.71 km, delta1 9.01 / 9.03 to 8.86 / 8.98 km, rime1
9.22 / 9.31 to 9.02 / 9.23 km. No highest point is a river.

### After the first review (0.16.28-water2)

Three more worlds, whole land at 4 km: ochre7 and quillon3 (default settings), hoarfrost2 (solar constant 1,300, ice on 22 % of
the land). Base is 0.16.28.

| | | ochre7 | quillon3 | hoarfrost2 |
|---|---|---|---|---|
| Cells of rivers over 5,000 m³/s with about twice their water (%) | base / water1 / water2 | 6.2 / 1.13 / 0 | 3.4 / 0.01 / 0.01 | 4.9 / 0.04 / 0 |
| Distance from a lake to its river (km, median) | water1 / water2 | 31 / 0 | about 1 in water2 | 0 in water2 |
| Longest last step of a drawn river into the sea at the scale of the whole world (km) | water1 / water2 | 14.4 / 5.2 | 12.0 / 5.3 | 9.5 / 3.3 |
| Lake edge with land over 300 m higher in the next cell (%) | base / water1 / water2 | 0.30 / 1.90 / 1.94 | 0.49 / 2.61 / 2.72 | 1.58 / 6.53 / 6.95 |
| Mean height of land (m) | base / water1 / water2 | 971 / 964 / 964 | 1,013 / 1,005 / 1,004 | 717 / 705 / 705 |
| Largest climb of a river outside the fixed channels (m) | base / water1 / water2 | 553 / 72 / 71 | 467 / 29 / 29 | 605 / 34 / 33 |
| River cells over 100 m above the land around them | base / water1 / water2 | 225 / 78 / 85 | 205 / 2 / 57 | 1,063 / 0 / 47 |

- The double water had three causes. At a confluence near the rim every tributary brought the area of the main river. A straight reach
  of the coarse mesh that crossed the rim beside a trunk came on top of it. Rivers that leave a patch and come back added all their
  water again; the three worlds have no such case in their real patches, but a patch edge laid along a river makes them.
- Two sources on one river whose channels join after 10 to 324 steps are separate lakes or melting ice: the area of each node is the
  sum of both and the ground between. They stay.

### On the mountains of 0.16.29 (0.16.29-water1)

The same three worlds after the merge with PR #46, which gives high ground more relief and lets the detail erode all of it. All
land in 4 km cells, 0.16.29 / now:

| | ochre7 | quillon3 | hoarfrost2 |
|---|---|---|---|
| Lake edge more than 1 m above the land beside it (%) | 24.9 / 0 | 23.7 / 0 | 30.2 / 0 |
| Largest such drop (m) | 3,024 / 1 | 2,606 / 1 | 2,256 / 1 |
| Patches with a loop (%) | 6.8 / 0 | 9.8 / 0 | 6.7 / 0 |
| Cells of rivers over 5,000 m³/s with about twice their water (%) | 3.30 / 0 | 4.38 / 0.006 (one cell) | 2.79 / 0 |
| Largest climb of a river outside the fixed channels (m) | 412 / 76 | 525 / 78 | 674 / 36 |
| Lake edge with land over 300 m higher in the next cell (%) | 0.17 / 0.57 | 0.25 / 1.00 | 0.78 / 3.80 |
| Mean height of land (m) | 977 / 969 | 1,020 / 1,009 | 720 / 708 |
| Highest point sampled (m) | 7,080 / 6,905 | 8,176 / 8,693 | 6,453 / 6,613 |
| Mean step where two patches meet (m) | 54.8 / 51.2 | 59.0 / 54.5 | 63.5 / 57.1 |
| Steps over 300 m between neighbors (%) | 1.11 / 1.07 | 1.82 / 1.74 | 2.74 / 2.65 |
| Trunk length drawn in the sea (%) | 1.16 / 0.04 | 1.86 / 0.04 | 2.49 / 0.12 |
| River cells away from shores over 100 m above the land around them | 172 / 41 | 534 / 9 | 2,043 / 0 |
| The same over 300 m | 3 / 0 | 22 / 0 | 768 / 0 |
| River cells at a lake shore over 300 m above the land around them | 0 / 12 of 332 | 0 / 7 of 329 | 0 / 11 of 294 |

- **Walls.** The land around a river cell is the mean of the cells two and three away, lakes at their water level, other
  rivers left out. All cells over 300 m are the first cell of a river at the shore of a lake. They stand no more than 1 m above the
  shore beside them, so it is the bank of the lake that falls away, at 1 in 10 (400 m per cell).
  Shore cells without a river do so too (94, 26 and 60 cells over 300 m). A river that started farther from the lake would leave
  the same bank.
- **Cliffs beside lakes.** Marlinspike, 15.763° S, 7.417° W (`docs/scorecard.md`, "Cliffs beside lakes"): the drop from
  3,365 m is gone. The largest step within 5 km goes from 1,796 to 347 m at 250 m cells, the deepest shore pixel of this lake in the
  160 km square from 2,081 to 304 m below the water.
- This square also showed a fault of the first two versions. Ground behind a shore was held up for 16 cells only, 4 km at 250 m
  cells, and then fell by up to 2,500 m in two pixels. The ground now goes on down at 1 in 2 (`descend`), and a river sinks into it
  by at most half a cell width, so its ravine has no cliffs either.
- The end of a tributary also claims cells of the river it joins. These carry the water of the whole river again, as
  in water1; water2 gave them that of the tributary alone, which would lose water where rivers meet in a lake.

## Missed and open

- Five river cells on all worlds at 4 km still count as more than 300 m above their surroundings (delta1 3, delta4 1, rime1 1). The four on
  delta1 and delta4 are mouths 1 to 10 m above the sea beside a steep sea floor, which the measure takes for land; rime1 was not looked at.
- Small lines that end at nothing: 0 to 0.4 % on four worlds, 4.6 % on delta2 (9 of 196; the limit was 2 %). Their channels lie in
  different places in two patches and do not meet within 64 cells. Twice the way leaves 2.5 % but asks for 23 % more patches.
- At the 1 km and 250 m sites, single worlds miss the seam limit (5 %) or the drainage limit (0.1 points), others improve by as
  much. Over all five worlds the mean step between patches goes from 19.2 to 19.4 m at 1 km and from 29.0 to 27.2 m at 250 m.
- Land at 4 km is 0.8 to 1.7 % lower on average (1 % was expected), most on icy worlds.
- More shores stand under steep land: 2.4 to 5.3 % of the lake edge has land over 300 m higher in the next 4 km cell (base 0.3 to 1.4 %),
  and 7.0 % on the icy hoarfrost2 (base 1.6 %; 9.3 % and 1.9 % in the third of its patches that the review measured, where
  ordinary neighbors have 5.0 %). Ordinary land cells have such steps at 4.3 to 6.7 %.
- No cell of the fixed trunk channels climbs. Other rivers climb by up to 78 m in single cells (0.16.29: 674 m).
- Where a lake lies on the edge of high ground, its river begins on a bank that falls away to both sides, by up to 470 m within
  8 to 12 km. Another main river that passes such a lake within 4 to 12 km at 250 m cells can still have a cliff beside it. Rivers between two lakes stay at the level of the lower one and can stand over
  100 m above lower ground beside them (also in water1).
- A lake whose own river is smaller than a main river and joins one in the next mesh cell has no drawn outlet: 6 of 83, 8 of 99 and
  10 of 141 lakes on the three worlds.
- Some main rivers end in a pool, about 55 km from the sea for the largest one of quillon3. The cause is probably the coarse
  world; not looked into.
- Drainage divides can have square cliff rims, as before these changes.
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
