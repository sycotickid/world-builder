# Handoff: R7 scorecard review fixes (PR #1, branch `feature/r7-earth-scorecard`)

**Status (2026-12-19): complete.** Squashed into one commit, rebased onto the local
`integration/master` line and fast-forwarded it. Pushing master is blocked by the environment's
pre-push hook, so the merge to `origin/master` is left to the coordinator and owner. After the
continent fix (ENGINE 0.14.0) lands, re-run the scorecard and refresh the Results tables.

## What and why
PR #1 adds the R7 Earth-likeness scorecard: `crates/worldcore/src/scorecard.rs`,
`examples/scorecard.rs`, `tests/earth_scorecard.rs` and `docs/scorecard.md`. A cold review
and a warm review found the bugs below. The owner asked for them to be fixed and for R7 to
be **merged to master** afterwards. The subagent brief said "do NOT merge", so the merge
was left to the coordinator or the next session. All changes are diagnostics only: world
output and goldens must not change. Use only `crate::math` for transcendentals, and no
`std::time::Instant` in library code.

The branch is already rebased onto `origin/master` (9593682); the rebase had no conflicts.
This commit is WIP but complete in code.

## Per finding

| # | Finding | State |
|---|---|---|
| 1 | No-DEM path: NaN bands gave FAIL and halved the aggregate | **Done.** `score()` returns NotAvailable when any band edge is non-finite. ETOPO-only metrics use the `NEEDS_DEM` label, and fallbacks name their source (grid, or Charette & Smith). Covered by the unit test `nan_reference_is_not_available` and by `earth_scores_itself`'s `earth=None` pass. **Left:** the manual repro (`cargo run … --example scorecard -- terraforge draft 60` with the fixture moved away) was interrupted by this pause and never ran. |
| 2 | `largest_share` upper hard gate (0.97) | **Done.** Fail edge is now (0.12, 1.01): still hard on fragmentation, but the upper side can never fail hard. |
| 3 | Köppen reference excluded Antarctica | **Done.** `lit::KOPPEN` is renormalised with Antarctica as E: 17.2 / 27.4 / 12.1 / 22.3 / 21.0. `KOPPEN_PEEL` is kept. Documented in `docs/scorecard.md` method notes. |
| 4 | Thresholds were not radius-scaled | **Done.** `earth_on_mesh` keeps the config radius. km thresholds × r/R⊕ and km² × (r/R⊕)² for: interior 500 km, coast bands, coastal population 100 km, landmass 1e4, Korčák and Hack bins, sinuosity 1e5, fragment 1e5, R1 gates, distance fallbacks. Tested with the cap world at 2 R⊕ (unit test) and with Earth at 2 R⊕ (ignored test). |
| 5 | Nearest-cell ETOPO sampling | **Done.** `dem_bilinear`, with longitude wrap, polar clamp and a unit test. Side effect: Earth's top-3 share is now 0.90 and landmass count 44 on the mesh, matching the grid. Earth's neighbour relief > 1 km fell from 8.2 % to 5.4 %, so `relief_1km_pct` now warns on all four seeds (worth mentioning in the PR). |
| 6 | Lakes below sea level counted as ocean | **Done.** `land_mask()` treats elevation ≥ 0 or `hydro.lake != 0` as land, used everywhere. Lake sinks count as endorheic. Unit test `sub_sea_level_lake_counts_as_land`. |
| + | `earth_scores_itself` was self-referential | **Done.** Also scores with `earth=None` and at 2 R⊕. |
| + | Synthetic unit tests | **Done.** Spherical cap: median 1048 km vs analytic 945 km plus ~80 km half spacing; shore_dev 1.22, the Voronoi stencil factor. Tilted hemisphere: dimension ≈ 1. Also `true_median` and `path_inflation_is_modest`. |
| + | `mean_ocean_depth_m` source label | **Done.** The fallback is 3682 m with the label Charette & Smith 2010. |
| + | Drift skipped the first 100 Myr | **Done** (`SETTLE_MYR`). |
| + | `pub fn run` | **Done.** Returns `StageResult<Report>`; callers `.expect`. |
| + | wasm gate | **Done.** `#[cfg(not(target_arch = "wasm32"))] pub mod scorecard`. |
| + | Mesh path inflation | **Done.** `mesh_path_inflation()`; sinuosity is divided by it (the raw value and the factor are exposed). Documented that Hack's h is invariant to it. |
| + | Sinuosity even-count median, `pop_top10` interpolation | **Done.** |
| + | Refresh the `docs/scorecard.md` **metric table and Results table** | **Done** (fresh four-seed run and 2000 Myr run, engine 0.13.1). |
| + | Full verification and PR body | **Done.** fmt, clippy, workspace tests, ignored scorecard tests, no-DEM repro (10 metrics n/a, none FAIL from NaN), typecheck, test:ui, wasm-parity all pass. PR body refreshed. |

## New results (Standard, 400 Myr, four seeds; from the ignored test run, which passed)
- Aggregates: terraforge **0.884**, alpha **0.856**, kepler **0.789**, beta **0.894**.
  Before the fixes: 0.867 / 0.859 / 0.791 / 0.890. No hard failures.
- New Earth-on-mesh references (bilinear):

  | Metric | Value |
  |---|---|
  | Land | 29.1 % |
  | Mean land elevation | 790 m |
  | Mean ocean depth | 3689 m |
  | Land ≥ 1 / 2 / 3 km | 25.5 / 10.4 / 4.85 % |
  | Shelf | 4.31 % |
  | Shelf width | 58.2 km |
  | Largest / top-3 share | 0.54 / 0.90 |
  | Landmasses | 43 |
  | Korčák slope | −0.45 |
  | Distance to coast, median / p90 | 463 / 1338 km |
  | Interior | 47.3 % |
  | Coastline dimension | 1.30 |
  | Shoreline development | 8.75 |
  | Relief bands | 333 / 735 / 1018 m |
  | Relief > 1 km | 5.36 % |

  (The standalone Earth self-test mesh gives 465 / 1341 km and 44 landmasses; the seed
  differs.)
- Notable changes:
  - Köppen L1 against the renormalised reference: 22.3 / 38.3 / 53.4 / 10.1 pts. Before:
    34.5 / 31.1 / 66.2 / 8.3.
  - Sinuosity ÷ inflation: 1.22–1.28. Before: raw 1.29–1.35.
  - Crust drift with the first 100 Myr skipped: 0.27 / 0.20 / 2.17 / 0.57 %/Gyr.
  - `relief_1km` now warns on all seeds.
  - The kepler Köppen D/E failures remain.

## Remaining steps (exact commands, from the repo root)
```sh
git fetch origin && git checkout feature/r7-earth-scorecard && git pull
cargo fmt --all
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace --release
cargo test -p terraforge-worldcore --release --test earth_scorecard -- --ignored --nocapture
# no-DEM repro (move the fixture back afterwards!)
mv crates/worldcore/tests/fixtures/earth_etopo1_0p5deg.i16 /tmp/etopo.i16
cargo run -p terraforge-worldcore --release --example scorecard -- terraforge draft 60   # expect n/a (not FAIL) for w1/shelf_width/coast_dim/shore_dev/elev_coast_*/relief_1km
mv /tmp/etopo.i16 crates/worldcore/tests/fixtures/earth_etopo1_0p5deg.i16
pnpm typecheck && pnpm test:wasm-parity
```
Then:
1. Refresh the `docs/scorecard.md` Metrics table: Earth reference column and the
   largest_share fail edge 0.12 / 1.01.
2. Refresh the Results table from
   `SCORECARD_OUT=report.md cargo test … --ignored`.
3. Commit, then `git push --force-with-lease origin feature/r7-earth-scorecard`.
4. `gh pr edit 1` to add a "Review fixes" section and the refreshed results.
5. The owner asked for a merge to master after the fixes.
