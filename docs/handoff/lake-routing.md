# Handoff: lakes and rivers in closed basins with several lows (`feature/lake-routing`)

## Status

PR against `master`, engine 0.16.15 (R25, PR #21, uses the same number; whichever merges second
is renumbered). SPEC changelog v0.4.26 and §6.7; background in `docs/research/hydrology.md` §2.5.

- Cause: `hydro/lakes.rs` grew the closed lake of a dry basin from its deepest cell only and
  routed the rest of the basin to it by a breadth-first search that ignored height.
- Fix: `hydro/lows.rs` replaces that step. It builds the tree of lows, balances each low from
  empty, spills and merges, and routes cells by steepest descent.
- `hydro/breach.rs`: a spilling low cuts its sill down to the next lake's level at most.
- `flow::accumulate` starts the river below every open lake with the lake's own outflow.
- A closed lake's `area_km2` and evaporation follow its inflow and may be less than a cell. The
  lake mask still holds whole cells.
- Outer basins, open lakes and basins with a single low keep their earlier rules.

## Measured (16 Standard seeds, 400 Myr, finished worlds; `lr-1` to `lr-8` never used before)

| | Before | After |
|---|---|---|
| Hollows > 5 m without a lake, per world | 61.7 | 4.3 |
| of these inside a closed basin | 57.4 | 0 |
| Land in them | 0.36 % | 0.04 % |
| River length climbing > 5 m | 2,799 km | 450 km |
| Lakes / closed lakes | 289 / 108 | 312 / 129 |
| Lakes, share of land (by `area_km2`) | 2.22 % | 2.05 % |
| Lakes, share of land (whole cells) | 2.22 % | 2.26 % |
| Largest river below a lake against the lake's outflow | 69.5 × | 6.7 × |
| Land draining to closed basins (Earth about 20 %) | 10.72 % | 10.72 % |
| Scorecard aggregate | 0.8847 | 0.8847 |

- basalt7 (1500 Myr), coastal population 30 → 19 %: two starting regions on one landmass score
  within 0.3 %. The new lakes tip the choice to the less coastal one. With the same starting point,
  both versions give the same share to within 0.5 points.
- beta's lake share passes only because of the area count (2.96 % by area, 3.14 % by cells, limit
  3 %).

## Left to do

- **Lakes with a raised outlet.** All 69 hollows left (16 seeds) hold an open lake. In 67 the
  landforms stage raised the outlet cell of an existing lake, mostly with glacial deposits, and
  left the lake at its old level; in 2 a caldera lake lies below its rim. `landforms/edit.rs`
  (`raise`) protects lake cells but not their outlets.
- Hollows shallower than 5 m hold no lake and rivers cross them, as before.
- **Lakes and rivers after landforms.** Hydrology makes the river below a lake equal its outflow.
  The landforms stage then moves rivers and lakes and does not update the stated outflows. In
  finished worlds 16 of 114 open lakes (tundra9, 1500 Myr) and 21 of 257 (basalt7) differ by more
  than 10 % from the river below them, by 200 × at worst (the same on master).
- **Outlets that cut a dry rim.** In `breach.rs` the channel of an open lake follows the open
  routing, so a lake upstream of a closed basin can carve through that basin's dry rim and open
  it. Old behavior, kept. It explains ostrava: master cut the rims of two large closed basins
  (237 → 59 m and 675 → 656 m) that now stay closed, 11.4 → 16.6 % of land.
- **Repeated passes.** Routing a finished surface again can still lower single cells and
  sometimes removes a lake: 2 cells by up to 2.2 m on cobalt3 (High), 4 by up to 33 m on zephyrine
  (Standard, 1500 Myr; the same on master), 10 by up to 10 m on saguaro. The cause is
  `BREACH_PASSES = 3` in `hydro/mod.rs`, which ends the rounds of cutting before they settle. With a
  cap of 8 a repeat changes nothing on the four worlds measured. Raising it changes output, so it
  needs a new engine version.
- **Early merges.** Two lows also merge when neither alone has room for the water on their sill
  but both together do. One receiver per cell cannot split that water. The lake's area and
  evaporation still match its inflow.
- A level planet of merging lows is slow (18 s for one routing pass at High, 96 s before), because
  the balance is repeated after each round of merges. It can be canceled. Generated worlds take 0.2 s
  at Standard.
- Up to 6 fresh closed lakes per world cover less than half a cell and still get the lake biome.
