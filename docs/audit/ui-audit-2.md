# UI audit, round 2 (TypeScript side)

Scope: `apps/ui`, `packages/engine-api` (including the web worker), `scripts/`. Base: `integration/master`
(origin/master plus the fmt/clippy fix and the host audit fixes). The Rust crates were not changed.
Earlier rounds (UI audit UI-01…, host audit HOST-01…HOST-42) are not repeated here.

Severity: **H** = data loss or a broken session in a normal flow; **M** = a visible malfunction or a
real performance problem; **L** = minor or rare.

| ID | Sev | Where | Status |
|----|-----|-------|--------|
| UI2-01 | H | `packages/engine-api/src/wasm.ts` `restart`, `apps/ui/src/engine.ts` | fixed |
| UI2-02 | H | `packages/engine-api/src/wasm.ts` `savedAs` | fixed |
| UI2-03 | M | `packages/engine-api/src/wasm-worker.ts` `scheduleDetail`, `apps/ui/src/map/sync.tsx` `DetailSync` | fixed (TS part) |
| UI2-04 | M | `apps/ui/src/map/sync.tsx` `DetailSync` | fixed |
| UI2-05 | M | `apps/ui/src/features/library/LibraryPanel.tsx` `save` | fixed |
| UI2-06 | M | `packages/engine-api/src/wasm.ts` `restart` | fixed |
| UI2-07 | M | `packages/engine-api/src/wasm-worker.ts` detail step `catch` | fixed |
| UI2-08 | L | `packages/engine-api/src/wasm.ts` `restart` / `pumpTiles` | fixed |
| UI2-09 | L | `apps/ui/src/map/sync.tsx` `SunSync` | fixed |
| UI2-10 | L | `apps/ui/src/lib/vectorCache.ts`, `features/timeline/actions.ts` | fixed |
| UI2-11 | M | `crates/worldhost/src/detail.rs` `step` (Rust) | open: needs a Rust change |
| UI2-12 | L | `packages/engine-api/src/wasm.ts:75` `MAX_TILES_IN_FLIGHT` | open |
| UI2-13 | L | `apps/ui/src/map/sync.tsx` `RasterSync` and `RiverDetailSync` | open |
| UI2-14 | L | `apps/ui/src/features/chronicle/ChroniclePanel.tsx:148` `Resizer` | open (chronicle agent's file) |
| UI2-15 | L | `packages/engine-api/src/wasm.ts:416` `pickOpenPath` | open |

## Findings

**UI2-01 (H): nothing in the UI handled a web engine restart.** `WasmEngine` replaces a trapped worker
and calls `onRestart`, but nothing set `onRestart`. After a crash the UI kept the dead project, timeline
and world on screen. The new instance numbers projects and worlds from 1 again (`AppState::id`, and the
web build has no per-launch id base). The UI caches keyed by those ids (`frameCache` keyed by
`project:branch:t`, `worldCache`, and `vectorCache` keyed by world id) then gave out the old instance's
summaries and vectors for unrelated new worlds. For example, after a crash, create a new project and
scrub to a time scrubbed before: the map shows a stale frame id.
*Fix:* `engine.ts` installs `onRestart`, which calls `handleEngineRestart` (timeline actions). That
function clears every id cache, drops debounced annotation edits (their world is gone), resets the
workspace and project, and shows the crash message.

**UI2-02 (H): after a restart, saving a new project overwrote an older library entry.** `savedAs`
maps live project ids to IndexedDB record ids and survived the restart. A new project that got the
reused id `p1` was saved over the earlier project's record. *Fix:* `restart` clears `savedAs` and
`uploads`.

**UI2-03 (M): web detail worker blocking (known issue).** A detail patch solve (`detail_step`) runs
synchronously in the engine worker and takes up to seconds. The worker started one 150 ms after the
last *call*. Map gestures send no calls until tiles are requested, so a solve often started just as a
drag began: the pan then got no new tiles, and inspect clicks waited until the solve ended.
*Fix:* the page reports gestures (`EngineAPI.noteInteraction`, optional; MapLibre `move`, throttled to
one message per 100 ms). The worker keeps detail postponed for 400 ms after each hint (`quietUntil`),
so a solve never *starts* mid-gesture. A solve that is already running cannot be interrupted from TS
(see UI2-11).

**UI2-04 (M): stale detail work kept the worker busy after a world change.** Queued detail jobs for
the previous finished world kept being solved after switching to another world or a frame. They were
only dropped when "Detailed mountains" was turned off, and they delayed the new world's tiles.
*Fix:* `DetailSync` cleanup calls `detailClear` (solved patches stay cached; only the queue is dropped).

**UI2-05 (M): Save could miss the latest annotation edits.** Annotation edits are debounced (800 ms)
before `saveAnnotations`. Clicking *Save* inside that window wrote the project file without them. The
debounced write landed in the engine after the file had already been written.
*Fix:* `saveCurrentProject` (`features/library/actions.ts`) awaits `flushSave()` before `saveProject`.

**UI2-06 (M): endless restart loop.** If the worker could not start (missing or broken worker chunk,
or a trap during init), `onerror` called `restart` and started another worker, which failed the same
way, without end. *Fix:* after more than 3 crashes within 60 s the engine stops, and calls reject
with "Reload the page".

**UI2-07 (M): a trap in a background detail step went unnoticed.** The worker only logged
`console.warn`. The poisoned instance stayed in place until some later call happened to fail with a
trap-like message. *Fix:* the worker posts `{ type: "crashed" }`, and the page restarts if the message
matches the trap pattern.

**UI2-08 (L): the tile slot counter could go negative after a restart.** `restart` set
`tilesInFlight = 0`, but the rejected in-flight tile calls still ran their `finally` decrement. This
allowed more than `MAX_TILES_IN_FLIGHT` concurrent tile calls from then on. *Fix:* the reset is
removed, so the `finally` blocks balance the counter.

**UI2-09 (L): a stale sun reply after the effect re-ran.** The sun query's token was local to the
effect and was not bumped on cleanup. A reply in flight when the sun was turned off (or the world,
day or hour changed) still set `sunState`, so the terminator could reappear while the sun was off.
*Fix:* cleanup bumps the token.

**UI2-10 (L): memory held after a project switch.** `worldCache` and up to 80 cached vector
collections (contours can be MBs) of a closed project's worlds were kept until evicted. *Fix:*
`releaseReplacedProject` clears them (`clearVectors`).

**UI2-11 (M, open, Rust): a patch solve cannot be interrupted.** `DetailService::step` solves one
whole patch, and the first step of a job also runs `preload` and `plan_cascade`. A tile or inspect
request that arrives during a step waits for all of it. A full fix needs one of these Rust changes:
smaller step units (split a patch, or plan in its own step), a cooperative cancel flag checked inside
the solver (the `SharedArrayBuffer` cancel buffer already exists), or solving in a second worker that
shares memory.

**UI2-12 (L, open): stale tiles after a block.** Two tile calls are always posted ahead to the
worker. When the worker was blocked (by a job or a detail step) and the user panned, those two now
stale tiles are rendered before any tile for the current view. Posting one tile at a time would pick
the newest request later, at the cost of one round trip per tile. This needs measuring before a
change.

**UI2-13 (L, open): reloads when the detail version bumps.** Each `detailVersion` bump re-creates the
base, overlay, hillshade, terrain and detail-river sources, so every visible tile is rendered again
for five sources, even where no patch changed. This is HOST-26 (no dirty rectangles) seen from the UI.

**UI2-14 (L, open): the chronicle resizer can leak listeners.** `Resizer` adds window
`pointermove`/`pointerup` listeners without `pointercancel` handling, and does not remove them if the
panel unmounts mid-drag. `useDragResize` already handles both cases, so `Resizer` could reuse it. Not
changed here because the chronicle files belong to another agent.

**UI2-15 (L, open): unused uploads stay in memory.** A file picked with `pickOpenPath` stays in
`uploads` until it is opened. Picking a file and then failing before `openProject` leaves its text in
memory.

## Tests added
- `apps/ui/src/lib/wasmWorker.test.ts`: no detail step starts while interaction hints keep arriving,
  and steps resume afterward. A trapping step is reported to the page.
- `apps/ui/src/lib/wasmEngine.test.ts`: a trap restarts the worker and calls `onRestart`; the restarts
  stop after repeated crashes; a library record is not overwritten after a restart; hints are throttled.
- `apps/ui/src/features/library/save.test.ts`: Save writes debounced annotation edits before the
  project file.
- `apps/ui/src/features/timeline/race.test.ts`: cached frame ids are dropped after a restart; cached
  vectors are dropped when the project is replaced.
