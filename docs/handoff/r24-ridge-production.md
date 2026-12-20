# R24: ocean-floor production and seafloor age (`feature/r24-ridge-production`)

Status: done, PR #16 open against `master` (now R24 + R8, engine 0.16.2). It is a research PR, so it waits for the owner's review and is never merged by an agent.
Design note: `docs/research/r24-ridge-production.md`. ENGINE_VERSION 0.15.26, goldens re-blessed, SPEC v0.4.26.

## What
1. Cherry-picked R10's diagnostics-only commit (`21dff5b`, scorecard "Plate kinematics" group) to measure. It has no effect on output. It also sits on PR #12, so expect a trivial conflict, or nothing at all, when both land.
2. `tectonics/sim.rs::advect`, gap branch (oceanic case):
   - A cell that stays a gap on the same plate keeps its crust, so it keeps ageing. Before, it got age-0 crust every step until the resample.
   - A new gap becomes new ridge crust only if `gap_opening` > 0, meaning the plates within two cells are moving apart. Otherwise `fill_source` fills it from a neighbouring oceanic cell.
3. New example `ridge_diag`. It prints young-bin production, the plates' net and gross opening flux, ridge length, spreading rate, median speed and seafloor ages.

## Why
At 400 Myr production C₀ was 7–8.5 km²/yr against a net opening of 3.2–4.2. About half the excess was the age reset. The other half was churn: rounding holes, each paired with an overlap, along ragged transform and convergent boundaries. With the fix, C₀ is 3.3–3.7 km²/yr at 400 Myr and 3.2–3.8 at 2000 Myr. Mean seafloor age is 49–57 Myr at 400 Myr and 54–66 Myr at 2000 Myr.

## R8 folded in, supercontinent cadence, stretched margins (2026-12-20)
Owner decisions: supercontinent cycles wanted but not too often; R8 lands with R24; realism first.
- Rebased onto master (R18 merged, 0.16.0). ENGINE **0.16.2** (R23 is reworked as 0.16.1;
  renumber at merge if the order changes), goldens re-blessed, SPEC v0.4.11.
- R8 commits 1, 2 and the docs commit are cherry-picked; mode A (commit 3) is dropped; the 0.40
  crust fraction stays rejected (measured again: it raises sea level 400–500 m).
- Cadence: see `docs/research/r24-ridge-production.md` §6. 8 seeds over 3 Gyr: mean tenure
  363 → 210 Myr, spacing 587 → 750 Myr, share assembled 0.33 → 0.22. `tests/continent_shape.rs`
  now tests the cycle (share < 0.45, spacing ≥ 200 Myr, tenure ≤ 600 Myr, dispersed fatness).
- Depth: stretched passive-margin crust (§7). Mean ocean depth 4.8–5.1 → 4.1–4.5 km; W₁ ocean
  fail → warn on all seeds. Scorecard and relief gate: `docs/scorecard.md` (R24 + R8 section).
- Checks: fmt, clippy (workspace, all targets), `cargo test --workspace --release` (230 passed),
  `pnpm typecheck`, `pnpm test:ui` (49), `pnpm test:wasm-parity` (50/50) all pass.

## Left / open
- Remaining ≈ 0.3–0.5 km depth gap: only ≈ 8 % of the ocean lies on continental crust (Earth 17 %).
  Closing it needs the sea-level solve to follow water volume, or Earth's 41 % crust fraction:
  owner decisions (both change what the ocean/crust settings mean).
- Land stands ≈ 200–250 m high at 2000 Myr (mean ≈ 1.0 km vs 790 m); R23 should bring it down.
- A seed that starts as one block (alpha) can keep it ≈ 1 Gyr (initial layout).
- p99 old-floor issue: follow-up (owner). R13 REFs: recalibrate after the open PRs merge.
- R10 (PR #12) slab pull now sees true ridge-flank ages; re-measure after it lands.

## Commands
```
cargo run -p terraforge-worldcore --release --example ridge_diag -- terraforge 400 100
cargo run -p terraforge-worldcore --release --example scorecard -- terraforge,alpha,kepler,beta standard 400 out.md
PREVIEW_TERRAIN_ONLY=1 cargo run -p terraforge-worldcore --release --example preview -- out/<seed> <seed> standard
```
