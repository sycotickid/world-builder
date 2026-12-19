# 23: Web build responsiveness: detail erosion off the engine worker

**Perspectives:** PM R2-P12, Producer (perceived performance), CEO (the web build is the zero-install front door)
**Impact:** high for the web build · **Effort:** M (5–8 days) · **Tier:** Next (before any public web link)

## Problem
The web build runs the whole engine in one dedicated worker (`docs/WEB.md`). Two consequences are listed as known gaps and in the handoff's open issues ("web detail worker blocking"):
- **Tiles queue behind jobs.** While history runs or a world finishes, the map refreshes only between jobs.
- **Detail erosion competes with everything.** The background solver runs "one patch per idle tick of the engine worker" (SPEC §7.4). A 1 km patch costs ~4 s of a core. While a patch solves, tile requests, inspector clicks and chronicle loads wait, so panning a mountain range on the web feels frozen for seconds at a time.
- There is no persistent patch cache on the web, so every visit pays again.

## Proposal
1. **A second worker for detail patches.** The engine worker stays responsive (tiles, inspect, chronicle); a separate **detail worker** owns the patch solver and cache. When a world is finished, the engine worker sends the detail worker the read-only inputs the solver needs (the fields hashed by the patch fingerprint) once, as transferable buffers.
2. **Time-slicing as a fallback** where a second worker can't be afforded (low memory): split a patch solve into resumable chunks (≤ 50 ms) so the engine worker can answer between chunks.
3. **Priorities.** Visible-tile patches first, prefetch last; cancel queued prefetch when the view moves.
4. **IndexedDB patch cache** using the desktop format (deflated, byte-plane-shuffled f32), keyed exactly as on desktop, with a size cap (for example 300 MB) and LRU eviction.
5. **Visible state.** A small "Refining terrain · 3 areas" chip (producer round 1 "detail shimmer") so users know sharpness is coming.

```
Page ──tiles/inspect──► Engine worker (world, tiles, chronicle)
  │                          │ once per world: solver inputs (transfer)
  └──detailStatus──► Detail worker (patch queue, IndexedDB cache) ──patches──► Engine worker
```

## Implementation steps
1. **Split inputs (2 days).** In `crates/worldcore/src/detail/mod.rs`, make `Coarse` constructible from a serialisable `CoarseInputs` (the fields the fingerprint covers). Export `detail_inputs(world) -> Vec<u8>` and `solve_patch(inputs, level, patch) -> Vec<u8>` through `crates/worldwasm`.
2. **Detail worker (2–3 days).** `packages/engine-api/src/wasm-detail-worker.ts` (next to `wasm-worker.ts`) loads the same wasm module, holds `CoarseInputs`, and solves patches from a priority queue. The engine worker forwards misses to it and inserts returned patches into its cache; `detailStatus().version` bumps as today, so the tile URL logic is unchanged.
3. **Time-slicing fallback (1–2 days).** Make the solver's sweep loop resumable (`SolveState`), used when `navigator.deviceMemory < 4` or SharedArrayBuffer is unavailable.
4. **IndexedDB cache (1–2 days).** `packages/engine-api/src/patchStore.ts` with the desktop key; read before solving.
5. **Tests.** Extend `pnpm test:wasm-parity` with "patches from the detail worker equal native patches"; a UI test that inspector requests complete within 200 ms while a patch solves (mock engine).
6. **Docs.** `docs/WEB.md` architecture diagram and known gaps; SPEC §7.4 web bullets.

## Acceptance criteria
- On the web, inspector clicks and tile loads answer within 200 ms while detail patches are solving.
- Detail patches on the web are byte-identical to native patches (parity test).
- Revisiting a range after a reload is instant (IndexedDB hit).
