# R24: ocean-floor production and seafloor age (`feature/r24-ridge-production`)

Status: done, PR #16 open against `master` (R24 + R8 + water-volume sea level + initial supercontinent breakup, engine **0.16.4**; R25 holds 0.16.3 on `feature/r25-subduction-initiation`, stacked on this branch). It is a research PR, so it waits for the owner's review and is never merged by an agent.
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

## Water-volume sea level and initial breakup (2026-12-20, engine 0.16.4)
Owner decisions: sea level from water volume if it is the more realistic route; the starting
supercontinent should break up within ≈ 100–250 Myr, by a physical cause, not a timer.
Commits on top of `454fd13` (no history rewritten, so R25 can rebase):
1. `tectonics: supercontinents break up as the insulated mantle warms` — a collision records
   when the continents first met and a major weld restarts the rifting clock from then (the
   initial layout counts as assembled); failed-rift halves keep their pre-rift clock; crust
   near a rift's Euler pole counts against a cut; the upwelling under a ≥ 65 % landmass pushes
   all its plates outward when it rifts; the rifting rate grows while a continent stays whole.
2. `sea level: follow the ocean's water volume` — water volume fixed at the start from the
   ocean fraction, steady-state starting ocean floor (Parsons triangular, ≤ 180 Myr), terrain
   and frames keep the history's sea level; UI tip rewritten.
3. Goldens re-blessed for 0.16.4; docs (SPEC changelog and §6.2, scorecard section, research
   note §8–10, this note).
Results (research note §8–9, `docs/scorecard.md` last section):
- Routes on 8 seeds: water volume (steady floor) keeps the aggregate within noise and moves
  land metrics toward Earth; Earth's 41 % crust alone or combined lowers the aggregate; no
  route closes the ocean-depth gap; hyperextended "starved" margins drowned the crust.
- 0.16.2 → 0.16.4, 8-seed means: aggregate 0.875 → 0.852 (400), 0.861 → 0.848 (2000); land
  29.7 → 27.9 % and 30.0 → 27.4 % (kepler 21–23 %); depth 4.35 → 4.44 and 4.13 → 4.40 km;
  mean land 881 → 785 and 1070 → 963 m; land ≥ 1 km 30 → 26 % and 43 → 34 %.
- Initial supercontinent tenure alpha / kepler / beta / gamma / zeta 1050 / 300 / 360 / 180 /
  120 → 250 / 330 / 280 / 180 / 120 Myr; mean tenure 159 Myr, spacing 825 Myr, share 0.15.
- Relief gate: kepler coast 243 m and beta 421 m miss the 250–350 m band (others pass).
- Checks: fmt, clippy, `cargo test --workspace --release` (230 passed), `pnpm typecheck`,
  `pnpm test:ui` (49), `pnpm test:wasm-parity` — see the PR body for the final state.

## Left / open
- Ocean depth ≈ 0.7 km too deep at 2000 Myr; needs wide hyperextended margins that stay
  continental (then Earth's 41 % crust fraction could work too).
- Relief gate coast band on kepler (high sea stand) and beta (tectonic trajectory).
- Slow upward sea-level drift on long runs (sediment fill); revisit freeboard after R23.
- Alpha, beta, kepler initial breakups at 250–330 Myr by the cadence measure (target ≤ 250).
- p99 old-floor issue: follow-up (owner). R13 REFs: recalibrate after the open PRs merge.
- R10 (PR #12) re-tunes initial ages: it will conflict with the steady-state starting floor
  in `tectonics/init.rs`; keep the steady-state distribution when resolving.

## Commands
```
cargo run -p terraforge-worldcore --release --example ridge_diag -- terraforge 400 100
cargo run -p terraforge-worldcore --release --example scorecard -- terraforge,alpha,kepler,beta standard 400 out.md
PREVIEW_TERRAIN_ONLY=1 cargo run -p terraforge-worldcore --release --example preview -- out/<seed> <seed> standard
```
