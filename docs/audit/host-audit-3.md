# Host audit, round 3

Scope: `crates/worldhost`, `crates/worldexport`, `crates/worldwasm`, `apps/desktop/src-tauri`, and the
detail-tile pipeline as the host and the web worker drive it (`crates/worldcore/src/detail` only for
cancellation). Base: `origin/master` at engine 0.14.1. Branch: `feature/host-audit-3`.

This round started from the open items in `docs/handoff/host-audit-fixes.md` (HOST-13, -16, -20, -21, -26,
-35, -38, -40, -42) and `docs/audit/ui-audit-2.md` (UI2-11, UI2-13), then did a fresh review pass.
New findings are numbered HOST3-01 and up.

World output did not change. The engine stays at 0.14.1, the goldens and wasm parity are unchanged, and no
fix touches what a world contains. The detail solver change only adds a stop check that never alters a
solve that runs to completion (see the tests below).

Severity: **H** = data loss, a crash or a security hole in a normal flow; **M** = a visible malfunction
or a real performance or memory problem; **L** = minor or rare.

| ID | Sev | Where | Status |
|----|-----|-------|--------|
| UI2-11 | M | `worldhost/src/detail.rs:592` `step_interruptible`, `worldcore/src/detail/mod.rs:630`, `solver.rs:278`, `worldwasm/src/lib.rs:144` | fixed |
| HOST-16 | L | `worldhost/src/sync.rs:63` `LifoGate`, `apps/desktop/src-tauri/src/lib.rs` | fixed (LIFO); skipping aborted requests is not possible |
| HOST-13 | M | `worldexport/src/svg.rs:42` `write_base64`, `:667` | fixed |
| HOST-20 | L | `worldexport/src/heightmap.rs:71`, `:123` `encoded_rows` | fixed (in-memory spool up to 16 MP) |
| HOST-40 | L | `worldhost/src/chronicle.rs:29` `ChronicleCache` | fixed |
| HOST-21 | M | `worldhost/src/chronicle.rs:80` `check_edits`, `:172`; `validate.rs` `project_file` | fixed |
| HOST-35 | H | `worldhost/src/grants.rs`, `apps/desktop/src-tauri/src/commands.rs:416`, `:551`, `:587` | fixed (path grants); `core:default` narrowing open |
| HOST3-01 | M | `worldhost/src/export.rs:590`, `:612` `run_history` | fixed |
| HOST3-02 | L | `worldhost/src/detail.rs:605` `step_batch_with` (planning under the queue lock) | fixed |
| HOST3-03 | L | `worldhost/src/detail.rs:641` (job of a released world) | fixed |
| HOST3-04 | L | `worldhost/src/patchcache.rs:174` `decode` | fixed |
| HOST3-05 | L | `worldhost/src/detail.rs:882` `clear_queue`, `:253` `release_world` | fixed |
| HOST-26 / UI2-13 | L | `worldhost/src/detail.rs` `DetailStatus::version`, `apps/ui/src/map/sync.tsx` | open (design below) |
| HOST-38 | L | `worldhost/src/api.rs` `get_timeline` | open |
| HOST-42 | L | tests | partly done (tests listed below) |

## Fixed

**UI2-11 (M): a started patch solve could not be interrupted on the web.** The web worker is
single-threaded. `detail_step` ran `preload` and `plan_cascade`, then solved a whole patch, which takes
seconds at level 1. A tile or inspect call that arrived meanwhile waited for all of it.
*Fix:*
- `worldcore::detail::solve_patch_interruptible` and `solver::solve_interruptible` take a `stop`
  predicate and poll it before sampling and at the start of every solver iteration. They return `None`
  when stopped. `solve_patch` and `solve` call them with a predicate that never stops, so their results
  are the same as before.
- `DetailService::step_interruptible(stop)` makes starting a job (disk reads and planning) a step of its
  own. A step then solves at most one patch. An interrupted patch goes back to the front of the active
  plan and is solved again in a later step.
- The page's shared buffer grows to two slots. Slot 1 counts the messages posted to the worker that it
  has not received yet: `WasmEngine.post` adds 1 and the worker subtracts 1 when the message arrives.
  `detail_step` stops the solve while the count is above 0. Without cross-origin isolation there is no
  shared buffer, and steps behave as before.
- A request now waits for at most one solver iteration, not a whole patch.

**HOST3-05 (L, desktop counterpart): turning detail off or releasing a world did not stop the running
batch.** The background thread solved the whole level of the active job (up to dozens of patches) even
after `clear_queue` or `release_world` dropped it. *Fix:* both bump an `interrupts` counter, and a solve
in progress stops at its next iteration.

**HOST-16 (L): tile renders were admitted in arbitrary order.** The tile gate's condvar woke any waiter.
While the map pans, the newest requests are the visible ones. *Fix:* `worldhost::sync::LifoGate` admits
the most recent waiter first and still bounds concurrency at 2 to 8. Tauri's custom-protocol handler is
not told when the webview drops a request, so the host cannot skip aborted requests. LIFO order puts them
last, which is the closest it can get.

**HOST-13 (M): the poster raster was held twice as a base64 string.** `write_poster_svg` built the
entire SVG in one `String`, including the base64 of the raster PNG, which is 1.33× the PNG's size.
*Fix:* the header goes to the writer first, then `write_base64` writes the base64 in 48 KiB chunks.
The bytes are unchanged: chunk boundaries fall on multiples of 3 input bytes.

**HOST-20 (L): normalized heightmaps sampled the world twice.** The range pass and the encoding pass both
ran the full sampler, which includes the detail passes. *Fix:* rasters up to `SPOOL_MAX_PIXELS` (16 MP,
64 MB of f32) are sampled once into memory. The min/max is computed in the same order, and the same row
chunks are replayed to the encoder. Larger rasters still take two passes, so memory stays bounded on the
web. `write_png16` also validates the spec before it writes the PNG header.

**HOST-40 (L): the chronicle cache was cleared completely when a ninth chronicle arrived.**
*Fix:* `ChronicleCache` evicts the least recently used entry. Its lock helpers no longer panic on a
poisoned lock (HOST-05 style).

**HOST-21 (M): chronicle edits from the UI were not bounded.** `save_chronicle_edits` accepted JSON of
any size and strings of any length, and they were stored in the project. *Fix:* the JSON is limited to
16 MB. `check_edits` limits keys and renames to 1 000 characters, notes to 100 000, and the total number
of entries to 100 000. Project files are validated with the same check.

**HOST-35 (H): the host wrote and read any path the webview passed.** `export_world` wrote to `outPath`
and `open_project` read `path` without asking where they came from. A compromised or buggy page could
overwrite or probe arbitrary user files.
*Fix:*
- The desktop host now opens the dialogs itself with new commands: `pick_save_path`, `pick_open_path`
  and `pick_directory`. `native.ts` calls them, and the capability no longer grants `dialog:default`.
- Each chosen path is recorded in `worldhost::grants::PathGrants`, which keeps up to 256 paths.
- `export_world` accepts only a recorded `outPath`. All files it writes are derived from that path.
- `open_project` accepts a recorded path or a project file directly inside the library folder.
- `@tauri-apps/plugin-dialog` is removed from `packages/engine-api`. The Rust plugin stays.

The desktop GUI could not be run here. The commands compile, and the grant logic is unit-tested.
**Check the export and open dialogs once in the desktop app before releasing.**

**HOST3-01 (M): in-memory history exports were not bounded.** `check_memory_budget` covered raster kinds
only. On the web, a history frame or animation at the allowed maximum of 16 384 × 8 192 (134 MP per frame)
would trap the wasm instance and restart the engine. *Fix:* in-memory history frames are limited to 64 MP
and animations to 1 GP of total frame pixels, with the same error message as other exports.

**HOST3-02 (L): desktop planning blocked tile requests.** `plan_cascade` ran while the queue lock was
held, and every tile render that needed to enqueue a patch waited for it. For the 4 km bake over
1 500 km of mountains, that is thousands of points. *Fix:* planning now runs after the lock is released,
and the generation check runs afterwards.

**HOST3-03 (L): a job popped just before its world was released recreated that world's detail state.**
*Fix:* after planning, the job is dropped if the world's detail entry is no longer the one it started
with.

**HOST3-04 (L): `patchcache::decode` multiplied header sizes without a check.** On 32-bit targets a
corrupt header could wrap `nx * ny` past the size limit. *Fix:* `checked_mul`. Today only the desktop
has a store.

## Open

**HOST-26 / UI2-13 (L): every detail version bump reloads every visible tile of five sources.** The
version is global, and MapLibre can only reload a whole source, not chosen tiles. Two possible
approaches:
- A per-world version with the solved patches' bounds. The UI would bump only when a changed rectangle
  meets the viewport, and only for sources whose zoom range uses that cascade level.
- Encoding the version per tile in a custom protocol, so unchanged tiles keep their URL.

Either one changes the `EngineAPI` surface and the map sync, so this needs a UI design decision. No
change was made in this round.

**HOST-38 (L): `get_timeline` returns every frame's metrics on each call.** An incremental variant (frames
after index *n*) needs `apps/ui` timeline changes. Not done.

**HOST-35 remainder (L):** `core:default` could be narrowed: the UI uses only `invoke` and `Channel`.
This was left as is because it can only be verified in the running desktop app.

**HOST-42 (L): tests.** Added in this round:
- `interruptible_solve_matches_or_gives_up`
- `interrupted_steps_resume_to_identical_patches`
- `clear_interrupts_the_running_solve`
- `lifo_gate_serves_the_newest_waiter_first`
- `lifo_gate_bounds_concurrency`
- `streamed_base64_matches_whole_encoding`
- the poster base64 well-formedness check
- the heightmap spool equivalence check
- `chronicle_cache_evicts_least_recently_used`
- `edit_limits`
- the oversized chronicle edit check in `tests/chronicle.rs`
- `memory_history_exports_are_bounded`
- `only_picked_paths_pass`
- the worker's shared waiting-slot test

Still missing: an end-to-end test of the desktop dialogs (it needs a GUI harness).
