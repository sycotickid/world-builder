# Handoff: host / export / CI audit fixes

Branch: `wip/host-audit-fixes`, rebased onto master `0972cbf` (after the UI audit fixes) and squashed.

**Status: finished, all checks pass; merged to master (see the commit log).**

Integration with the UI audit fixes on master:
- `openFinished` keeps master's `invalidateFrames()`/`viewGen` guard. It rebuilds when the world is listed as pending and not cached, or when the engine no longer holds a world it saw before (LRU unload).
- `adoptProject` calls `releaseReplacedProject(p)` and then master's `resetWorkspace()`; `createAndRun` does the same.
- `EngineApi.worldSummary` stays required (master); `releaseWorld`/`closeProject` are optional.
- CI keeps master's unconditional `pnpm test:ui`.
- `cargo fmt --all` applied to the pre-existing unformatted worldcore files. Clippy 1.97 flags `needless_range_loop` in 26 worldcore index loops and one in `worldexport/src/pdf.rs`, so master failed clippy with the current stable toolchain: `crates/worldcore/Cargo.toml` allows the lint (`[lints.clippy]`) and the `pdf.rs` loop uses `zip().enumerate()`, identical to the worldcore-audit branch so the two merge cleanly. No output changes.

## What and why
This comes from the app audit cycle. The host audit (42 findings, HOST-01…HOST-42, covering `crates/worldhost`, `crates/worldexport`, `crates/worldwasm`, `apps/desktop/src-tauri`, `packages/engine-api` and `.github/workflows`) plus UI-04 from the UI audit asked for fixes that can be merged to master. Rules for this work:
- Do not change world-generation output; the goldens and the wasm parity must stay identical.
- Determinism rules apply: `crate::math` only, order-preserving rayon, no rayon inside `OnceLock::get_or_init`, no `Instant` in non-test wasm code.
- Do not touch `worldhost/src/chronicle.rs`, `worldexport/src/{book,pdf}.rs`, `apps/ui/src/features/chronicle/*` or `worldcore/src/tectonics/*`. Other agents own those files.

## Status per finding
Done:
- **HOST-02 / UI-04 (memory).** New APIs: `closeProject` and `releaseWorld` in engine-api (optional methods), the Tauri commands `close_project` and `release_world`, and the WASM exports of the same names.
  - At most 4 finished worlds stay resident (2 on the web). Beyond that, the least recently used world is unloaded to a pending `StoredFinished` entry, but only if it can be rebuilt bit-identically: it was finished or re-finished, or re-run from Terrain, and no other finished world shares its (branch, time). Opening it rebuilds it under the same id.
  - Frames are kept per project (8 each) and previews are capped at 2.
  - Detail data (`Coarse`/`CoarseRivers`) now counts toward the cap and is dropped together with its world. `world_detail` now builds outside the global lock (HOST-25), and stale entries are replaced.
  - UI: `releaseReplacedProject()` in `apps/ui/src/features/timeline/actions.ts` (called from `createAndRun` and `adoptProject`). `openFinished` now rebuilds when a world is pending or unknown.
- **HOST-03 / HOST-18 / HOST-21 (validation).**
  - New module `crates/worldhost/src/validate.rs` validates project files and recipes: the branch graph, end time ≤ 20 000 Myr, config bounds (oceanic plates ≤ 512), a 64 MB size limit, and annotations (must be a FeatureCollection, ≤ 16 MB).
  - Configs coming from the UI are checked too: `try_create_project` and finish/rerun/fork/preview.
  - `open_job` / `project_from_recipe_job` turn replay into a cancellable job that reports `replay` progress. The Tauri and WASM `open_project` / `project_from_recipe` take a progress channel; `LibraryPanel.tsx` passes `onP`.
- **HOST-04 / HOST-19 / HOST-22 (CI).**
  - Every action is pinned to a SHA.
  - `release.yml` builds the UI with no secrets, then runs `cargo tauri build` with `beforeBuildCommand` empty and Azure secrets only. A separate `cargo tauri signer sign` step is the only one that receives the updater key. `latest.json` and the release itself are created with `gh`.
  - Added a tag/version check and removed `workflow_dispatch`. The release now runs the CI checks first through `workflow_call`.
  - `ci.yml` gained: concurrency, `test:ui` (only if that script exists), wasm32 clippy, worldhost tests on Linux, `cargo audit` and `pnpm audit` (also weekly), and a Tauri build check.
  - Both workflows pass `npx @action-validator/cli`.
- **HOST-05 / HOST-14 (panic resilience).**
  - `worldhost::sync` adds poison-recovering locks (`lck`/`rd`/`wr`).
  - `catch_unwind` now wraps the detail worker loop (it drops the failed job and continues), every desktop command, and the tile handler, which always responds and returns 500 on a panic.
  - On the web, a trapped worker is detected, restarted, and `onRestart` is called.
- **HOST-06:** every slow Tauri command now uses async plus `spawn_blocking`.
- **HOST-07:** world ids start from a per-launch base (desktop `set_id_base`).
- **HOST-08:** GeoJSON exports gain the plates, settlements, routes, regions, labels and graticule layers; SVG posters gain plates, routes and regions overlays (`svg::Overlay`).
- **HOST-09:** exports can be cancelled (`worldexport::with_cancel`, checked on every write; uses `export::run_cancellable`), and the history animation now takes short locks.
- **HOST-10 / HOST-11:** files are written atomically (`.part` + fsync + rename) for disk exports and project saves (`write_atomic`), and `png_stream` flushes and propagates errors.
- **HOST-12:** the graticule step must be 1–90°, and the loops use integer counters.
- **HOST-13:** web exports are capped at 64 MP.
- **HOST-15:** the web detail step yields while calls keep arriving (150 ms quiet window).
- **HOST-16:** at most 2–8 tile renders run at once (counting semaphore).
- **HOST-17:** vectors are sent over IPC as raw bytes, stagevec coordinates are rounded to 1e-5°, and regions are built in parallel.
- **Lows also fixed:** HOST-23, HOST-24, HOST-27, HOST-28, HOST-29, HOST-30, HOST-31, HOST-32, HOST-33, HOST-34, HOST-35 (release CSP without the dev `ws:`), HOST-36, HOST-37, HOST-39.

Left (not done; round 3 on `feature/host-audit-3` fixed HOST-13, -16, -20, -21, -35 and -40. See `docs/audit/host-audit-3.md`, which also lists what is still open):
- HOST-20: normalized heightmaps still sample twice. The spool approach was not done.
- HOST-26: the detail version is still per-world, with no dirty rectangles.
- HOST-38: no incremental timeline yet.
- HOST-40: the chronicle cache is only partly fixed. Entries are now dropped when their world is released; the LRU belongs in `chronicle.rs`, which the chronicle agent owns.
- HOST-21: chronicle-edit string caps are not done (also in `chronicle.rs`).
- HOST-16: the LIFO queue and skipping aborted tiles are not done.
- HOST-13: the poster base64 is not streamed.
- HOST-35: dialog path tokens and `core:default` narrowing are not done.
- HOST-42: some of the suggested tests were not added.
- Repo owner setup: create a GitHub Environment named `release` (optionally with required reviewers) holding the signing secrets.

## Verification
Final results after the rebase onto `0972cbf` (rust 1.97):
- `cargo fmt --all -- --check` passed.
- `cargo clippy --workspace --all-targets -- -D warnings` passed; wasm32 clippy of worldwasm/worldhost/worldexport passed.
- `cargo test --workspace --release` passed: 186 passed, 0 failed, 5 ignored.
- `pnpm typecheck` passed; `pnpm test:ui` passed (11 files, 35 tests); `pnpm --filter @terraforge/ui build` passed.
- `pnpm test:wasm-parity` passed, 50/50 stage hashes (engine 0.13.1). Goldens unchanged.
- `npx --yes @action-validator/cli` passed for `ci.yml` and `release.yml`.

New tests to look at:
- `worldhost::api::memory_tests`: eviction/release rebuilds identically, invalid projects and recipes are rejected, a cancelled open cleans up.
- `worldhost::validate::tests`
- `worldhost::vectors::graticule_tests`
- `worldhost::sync::tests`
- `worldhost::export::tests::host_layers_projections_and_budgets`
- `worldexport::output::tests::{disk_files_are_atomic, cancelled_exports_stop_writing}`
- `worldexport::pngio::tests::png_stream_propagates_flush_errors`

## Merge criteria
- All the commands above pass.
- Goldens and wasm parity are unchanged.
- The UI edits stay small. They are only in `apps/ui/src/features/timeline/actions.ts` (`releaseReplacedProject`, the `openFinished` rebuild check) and `apps/ui/src/features/library/LibraryPanel.tsx` (passes `onP`). Reconcile them with the UI-audit branch if it touched the same functions.
- Behaviour changes are documented in `docs/SPEC.md` (§6.3 "Untrusted files", §7.4.1, §8 overlay layers and robustness, §9 IPC).
