# Handoff: worldcore engine-audit fixes (branch `wip/worldcore-audit-fixes`)

## What and why
Audit cycle → fix the engine findings from the worldcore audit (36 findings, C1/H1–H4/M1–M12/L1–L19;
the audit file lived in a local scratchpad, the finding IDs are quoted in code comments as "audit Xn").
Goal: one branch mergeable to master, with one output-changing bump to **ENGINE_VERSION 0.14.1**
(`crates/worldcore/src/lib.rs` and `packages/engine-api/src/config.ts`), goldens re-blessed once.

Off-limits for this branch (owned by other agents): `crates/worldcore/src/tectonics/*`, `history.rs`
(M5, L2, L4, H3, L8, L17, L18, M12 init-side), `population/chronicle/*` (L10, L11).

## Status per finding
| ID | Status | Notes |
|---|---|---|
| C1 | done | `World::inputs` (`StageInputs`: terrain elevation, post-hydro (elevation, hydro)), restored by `pipeline::run_from`. Rerun from Hydrology starts at Climate. Test `tests/determinism.rs::rerun_from_equals_fresh_generation` (every stage, twice). |
| H1 | done | `PlanetConfig::gravity()` clamps 0.5–50 m/s², density 1–15, NaN-safe; `radius_km` NaN-safe; `WorldConfig::sanitized()` (non-finite → default, unsafe ranges clamped, valid configs unchanged; unit test) called by worldhost at every config entry point (preview, create, fork, finish, rerun, load). |
| H2 | done | climate/mod.rs: `dry_cols`, `plateau_f`, `q_fine` dropped right after `t_surf` (insolation f32 built there), `pres_f` built after the moisture solve. |
| H3 | not mine | tectonics/history agent. |
| H4 | done | `tests/determinism.rs`: 200 Myr Draft timeline, resume-from-checkpoint == continuous run, fork deterministic + parent untouched, 1 vs 6 rayon threads, rerun equivalence, zero-gravity config stays finite. Golden test asserts `# engine` header == ENGINE_VERSION. SPEC §4.6 now says FNV-1a 64. |
| M1 | done + recalibrated | `hydro::route()` = water balance, lakes, breach, flow (keeps pass-1 sediment). Erosion `BASE_MYR` 2→4, `MAX_MYR` 6→12 (one pass = old two). Test `uplift_and_strong_erosion_stay_sane` uses strength 1.25 (same 5 Myr as before). Examples/tests updated to call `route` for the second pass. |
| M2/M3/M4 | done | `config::fold_tilt`, `obliquity_from_tilt`, `PlanetConfig::{tilt_deg, obliquity_deg}`; one PET `biome::pet_thornthwaite(_f64)` (exact declination asin(sin ε sin λ), Willmott held at 37.5 °C); hydro/water.rs copy and hard-coded 23.44° removed; solar uses folded tilt; circulation/jets normalise by obliquity; fallback climate uses obliquity. |
| M6 | done | population `sim_years` clamped 200–200 000; snapshots ≤ ~64 (spread.rs `snap_every`). |
| M7 | done | fine `wind_f`/`twind_f` stored f32 (`moisture::Winds` enum F64/F32), moisture `Cell` array allocated once and refilled, `u3` built in parallel. |
| M8 | done | `StreamingDetail::passes` capped at 6; parent patches stamped when created; stamps pruned on eviction. |
| M9 | done | `group_rings` precomputes areas + bboxes, bbox reject before winding. |
| M10 | done | `smooth_flats` passes = round(0.5·(150/spacing_km)²) clamp 1–200 (Draft unchanged: 1 pass), double-buffered. |
| M11 | done | in `pipeline::run_from`: on landforms error the post-hydro snapshot is restored. |
| M12 | partly | counts clamped in `sanitized()` (plates ≤64, hotspots ≤64, seeds ≤32); init.rs untouched. |
| L1 | done | sealevel: target ≤ 0 → min−1, all ocean → max+1. |
| L3 | done | `crate::consts::{SHELF_BREAK_M = 130, WAVE_BASE_M = 80}` used by hydro erosion, palette, satellite. tectonics/surface.rs `SHELF_DEPTH = 80` should switch to `WAVE_BASE_M` (tectonics agent). |
| L5 | done (minus powi) | clippy.toml (all 4 crates) bans the remaining f32/f64 transcendentals; `math::sq` added, powi removed outside tectonics. `powi` NOT banned yet: `tectonics/init.rs:272` still uses it. |
| L7 | done (host side) | worldhost `ensure_branch` / `run_branch` / `finish` return "unknown branch" instead of reaching history.rs `expect`. |
| L13 | done | `warm_caches()` after hydrology and landforms in `run_from`. |
| L14 | partly | `golden::bench` gated `cfg(not(target_arch = "wasm32"))`; `golden` module stays public because worldwasm's parity test uses `golden::stages`. |
| L15 | done | via `sanitized()` + `solar_constant_wm2()` (not yet used at climate call sites; sanitize covers hosts). |
| L9, L12, L16, others | left | not started. |

## Relief check (Standard, `examples/preview`, final world), targets coast 0–100 km mean 250–350 m, ≥2000 m ≤ 15 %, peaks 6–9 km
| seed | master (2 erosion passes) | route-only, BASE 2 Myr | route-only, BASE 4 Myr (committed) |
|---|---|---|---|
| terraforge | 268 m / 6.7 % / 6385 m | 309 / 7.4 / 6838 | **275 / 6.7 / 6380** |
| alpha | 311 / 6.1 / 6228 | 381 ✗ / 6.7 / 7154 | **325 / 6.2 / 6202** |
| kepler | 321 / 9.6 / 7971 | 361 ✗ / 10.2 / 8252 | **313 / 9.7 / 7978** |
| beta | 298 / 7.1 / 7478 | 321 / 7.4 / 7972 | **297 / 7.1 / 7482** |
All targets met after the one recalibration. Perf: timings were unusable (machine heavily loaded by other agents); after recalibration total erosion steps equal master's, so the hydrology saving is only the second pass's erosion setup (route-only pass ≈ 0.2–0.4 s vs ≈ 1–1.5 s at Standard). Memory at Ultra (estimate): climate peak −≈ 1.0 GB (H2 ≈ 0.5 GB, f32 winds ≈ 0.5 GB); snapshots add ≈ 115 MB persistent.

## Rebased onto integration/master cfce228 (continent fix, engine 0.14.0) — 2026-12-19
Conflicts resolved: ENGINE_VERSION 0.14.1 (lib.rs, config.ts); SPEC changelog v0.4.8 above v0.4.7; hashes.txt re-blessed
(climate→population changed, mesh/noise/tectonics/terrain unchanged); worldhost `api.rs`: master's `validate::config` /
`validate::project_file` rejection runs first, then `sanitized()`; `run_branch`/`finish` use master's `ensure_branch_job`
followed by `known_branch`. The needless_range_loop allow and pdf.rs fix were already identical on integration/master.

Relief after rebase (Standard, 400 Myr). Gate = `PREVIEW_TERRAIN_ONLY=1` first `[profile]` + `[synth]`; `[final]` = full pipeline:
| seed | gate coast 0–100 km | gate ≥2000 m | gate max | final coast | final ≥2000 m | final max |
|---|---|---|---|---|---|---|
| terraforge | 299 m | 9.3 % | 7978 m | 240 m | 7.6 % | 6536 m |
| alpha | 256 m | 10.4 % | 8161 m | 296 m | 9.5 % | 6473 m |
| kepler | 287 m | 6.4 % | 8337 m | 250 m | 5.6 % | 7694 m |
| beta | 298 m | 10.7 % | 8054 m | 317 m | 10.2 % | 6679 m |
Gate passes on all seeds; no retune (BASE_MYR 4 / MAX_MYR 12 kept). terraforge's final coast (240 m) stays below 250 m as at
0.14.0 (224 m) and on master before it (268 m with the old two passes).

## Commands
```
cargo clippy --workspace --all-targets -- -D warnings
TERRAFORGE_BLESS=1 cargo test -p terraforge-worldcore --test golden --release   # only if output changed
cargo test --workspace --release -j 4
pnpm install && pnpm typecheck && pnpm test:wasm-parity
cargo run -p terraforge-worldcore --release --example preview -- out/<seed> <seed> standard elevation   # relief, seeds terraforge alpha kepler beta
```

## Merge criteria
All four commands green; determinism tests pass (if `thread_count_independent` or `rerun_from_equals_fresh_generation` fail, that is a real bug to fix, not to relax); relief targets above hold; squash the WIP commits; rebase on master (expect conflicts only in climate/ with the climate feature branch and hashes.txt → re-bless); keep ENGINE_VERSION 0.14.1 unless master already moved past it.
