# R24: ocean-floor production and seafloor age (`feature/r24-ridge-production`)

Status: done, PR open against `master`. It is a research PR, so it waits for the owner's review and is never merged by an agent.
Design note: `docs/research/r24-ridge-production.md`. ENGINE_VERSION 0.15.26, goldens re-blessed, SPEC v0.4.26.

## What
1. Cherry-picked R10's diagnostics-only commit (`21dff5b`, scorecard "Plate kinematics" group) to measure. It has no effect on output. It also sits on PR #12, so expect a trivial conflict, or nothing at all, when both land.
2. `tectonics/sim.rs::advect`, gap branch (oceanic case):
   - A cell that stays a gap on the same plate keeps its crust, so it keeps ageing. Before, it got age-0 crust every step until the resample.
   - A new gap becomes new ridge crust only if `gap_opening` > 0, meaning the plates within two cells are moving apart. Otherwise `fill_source` fills it from a neighbouring oceanic cell.
3. New example `ridge_diag`. It prints young-bin production, the plates' net and gross opening flux, ridge length, spreading rate, median speed and seafloor ages.

## Why
At 400 Myr production C₀ was 7–8.5 km²/yr against a net opening of 3.2–4.2. About half the excess was the age reset. The other half was churn: rounding holes, each paired with an overlap, along ragged transform and convergent boundaries. With the fix, C₀ is 3.3–3.7 km²/yr at 400 Myr and 3.2–3.8 at 2000 Myr. Mean seafloor age is 49–57 Myr at 400 Myr and 54–66 Myr at 2000 Myr.

## Left / open
- **`tests/continent_shape.rs` fails (required check).** terraforge's crust fatness at 1000 / 2000 / 3000 Myr is 0.63 / 0.28 / 0.31; the minimum is 0.42. On the four seeds (`longrun`, 1000/2000/3000) the values are terraforge 0.63 / 0.29 / 0.31, alpha 0.34 / 0.63 / 0.62, kepler 0.52 / 0.52 / 0.54 and beta 0.44 / 0.65 / 0.61. The continent-fix handoff recorded 0.45–0.70 for all. The low values come during supercontinent assembly: terraforge is one block (largest share 0.99, IPQ 0.03) at 1750–2000 and again at 3000 Myr. Likely cause: churn holes on convergent boundaries used to put fresh ocean floor right at the trenches, which kept oceans between converging continents open. Without the churn, oceans close as the plate motions dictate, so continents assemble more often into sprawling supercontinents. Owner decision: accept a supercontinent cycle, which R19 wants anyway, and re-baseline the fatness test (for example per-fragment fatness, or excluding assembly episodes). The alternative is to make sutured supercontinents compact or break up sooner, as continent-fix follow-up work.
- Not run, because the shared disk was full (the linker died with a bus error at 2.8 MB free): workspace clippy and tests for the crates other than worldcore, and `pnpm test:wasm-parity`. worldcore clippy (`--all-targets -D warnings`) and all worldcore tests other than `continent_shape` pass.
- **Mean ocean depth (hard metric) gets deeper.** It goes from ≈ 4.8 to ≈ 5.2 km at 400 Myr (warn). At 2000 Myr alpha reaches 5808 m, 94 m short of the 5.9 km fail edge. Older floor is deeper, and master's depth–age curve keeps subsiding past 80 Myr. R8 (PR #6, GDH1) is the fix. Land R8 before or together with this PR.
- At 2000 Myr the p99 seafloor age is 271–551 Myr (fail on 3 seeds), because some old enclosed basins never subduct.
- Advect now carries a `fill` index per gap cell. A filled gap takes its neighbour's strata column (read before the write loop). A persistent gap keeps its own column and volcanic record. This keeps `strata.total() == sed`, which `surface_processes_move_mass` checks.
- R13 (PR #2) `*_REF` constants read ridge production, which halves here. R10 (PR #12) slab pull now sees true ridge-flank ages. Re-measure both after they land.

## Commands
```
cargo run -p terraforge-worldcore --release --example ridge_diag -- terraforge 400 100
cargo run -p terraforge-worldcore --release --example scorecard -- terraforge,alpha,kepler,beta standard 400 out.md
PREVIEW_TERRAIN_ONLY=1 cargo run -p terraforge-worldcore --release --example preview -- out/<seed> <seed> standard
```
