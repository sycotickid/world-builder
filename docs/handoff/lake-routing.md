# Handoff: lakes and rivers in closed basins with several lows (`feature/lake-routing`)

## Status

PR against `master`, engine 0.16.15 (R25, PR #21, uses the same number; whichever merges second
is renumbered). SPEC changelog v0.4.26 and §6.7; background in `docs/research/hydrology.md` §2.5.

- Cause: `hydro/lakes.rs` grew the closed lake of a dry basin from its deepest cell only and
  routed the rest of the basin to it by a breadth-first search that ignored height.
- Fix: `hydro/lows.rs` replaces that step. It builds the tree of lows, balances each low from
  empty, spills and merges, and routes cells by steepest descent.
- `hydro/breach.rs`: a spilling low cuts its sill down to the next lake's level at most.
- Outer basins, open lakes and basins with a single low keep their earlier rules.

## Measured (16 Standard seeds, 400 Myr, finished worlds; `lr-1` to `lr-8` never used before)

| | Before | After |
|---|---|---|
| Hollows > 5 m without a lake, per world | 61.7 | 4.3 |
| of these inside a closed basin | 57.4 | 0 |
| Land in them | 0.36 % | 0.04 % |
| River length climbing > 5 m | 2,799 km | 450 km |
| Lakes / closed lakes | 289 / 108 | 312 / 129 |
| Lakes, share of land | 2.22 % | 2.26 % |
| Land draining to closed basins (Earth about 20 %) | 10.72 % | 10.72 % |
| Scorecard aggregate | 0.8847 | 0.8847 |

## Left to do

- **Lakes with a raised outlet.** All 69 hollows left (16 seeds) hold an open lake. In 67 the
  landforms stage raised the outlet cell of an existing lake, mostly with glacial deposits, and
  left the lake at its old level; in 2 a caldera lake lies below its rim. `landforms/edit.rs`
  (`raise`) protects lake cells but not their outlets.
- Hollows shallower than 5 m hold no lake and rivers cross them, as before.
- Discharge along open lakes is clamped cell by cell in `flow::accumulate`, so it can exceed the
  lake's own outflow. Not changed here.
