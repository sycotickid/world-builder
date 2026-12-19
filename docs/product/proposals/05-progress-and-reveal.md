# 05: Progress you can watch, and a finish "reveal"

**Perspectives:** Producer (feel and juice), Marketing (story beats), PM P41–P43
**Impact:** high · **Effort:** M (5–7 days) · **Tier:** Larger quick-win

## Problem
- **Phase H is faster than you can watch.** 400 Myr takes about 3.5 s at Standard (SPEC §10). The live animation in `runHistoryLive` (`features/timeline/actions.ts:81`) updates the map at most every 700 ms, so the user sees about 5 jerky frames. The first screenshot of a run still shows the plate preview (`walkthrough/06-history-running.png`). At High/Ultra the run is longer but uses the same sparse update.
- **Phase F has a checklist but no visuals.** `PhaseFProgress.tsx` lists the stages with a percentage. SPEC §9.3 promises "stage previews", which aren't built. High/Ultra Phase F takes minutes (Ultra about 270 s), and there's no ETA.
- **No payoff.** When a world finishes, `showWorld(w, "finished")` swaps the layer in place. No camera move, no title, no summary.
- **Detail tiles refine silently** (SPEC §7.4). A blurry first tile can look final.

## Proposal
### A. History playback ("watch the planet form")
- While Phase H runs, keep today's live updates. When it **finishes in under 15 s**, automatically play the recorded frames as a smooth 6–8 s animation (about 60 frames, 5 Myr apart, prefetched) with a play/pause control on the timeline.
- Event markers pop in as playback crosses them, with a one-line caption at the bottom of the map: "126 Myr · Collision: two continents meet".
- The user can skip at any time (click or Esc).
- Setting: "Play history after building" (default on).

### B. Phase F stage previews and ETA
- Each stage, when complete, swaps the map to its natural preview layer with a 300 ms crossfade:
  - terrain → `elevation`
  - climate → `temperature`
  - hydrology → rivers on `elevation`
  - biomes → `biome`
  - population → `population`
- The `.phasef` card shows "≈ 40 s left", from the per-stage timings of the last run on this machine. Keep these in `localStorage` keyed by quality and detail. The first run uses the SPEC §10 table.

### C. The reveal
On finish:
1. Crossfade to **Satellite blend**.
2. Glide the camera (1.6 s, `flyTo` with easing) to the centroid of the largest landmass, at a zoom that frames it.
3. Fade in the continent and ocean labels.
4. Show the **World card** for 6 s (dismissible; it stays in the History/Chronicle area): the world name, then "4 continents · 29 % land · highest peak Mt Seldurek 7,840 m · longest river Nasutul 4,100 km · 509 M people", with buttons **Explore**, **Read its history**, **Export…**.

### D. Detail refinement indicator
A small chip near the zoom controls, "Refining terrain… 12 patches", while `detailPending > 0` (already in `MapSlice`). It fades out at 0.

All motion respects `prefers-reduced-motion`: the reveal becomes an instant jump and playback is off by default.

## Mock-up
```
 Phase F (High):
 ┌ Finishing world at 400 Myr ──────────── ≈ 38 s ┐
 │ ✓ Terrain & isostasy                           │
 │ ✓ Atmosphere & climate      [map: temperature] │
 │ ● Rivers, lakes & erosion   54 %               │
 │ ○ Recent epoch                                 │
 │ ○ Biomes, Köppen & soils                       │
 │ ○ Population                                   │
 │ ▓▓▓▓▓▓▓▓▓▓▓▓░░░░░░░░░░░░                      │
 │                                        Cancel  │
 └────────────────────────────────────────────────┘

 Reveal card (bottom-center over map, after camera glide):
 ┌──────────────────────────────────────────────────────────┐
 │  KELKARORA                                               │
 │  4 continents · 29 % land · 509 million people           │
 │  ▲ Mt Seldurek 7,840 m    ≈ Nasutul River 4,100 km       │
 │  [ Explore ]  [ Read its history ]  [ Export… ]          │
 └──────────────────────────────────────────────────────────┘
```

## Implementation steps
1. **Playback:**
   - Add `playHistory(branchId, fromMyr, toMyr, seconds)` in `features/timeline/actions.ts`. Prefetch frames through the existing `showFrame` cache (`frameCache`; raise `FRAME_CACHE_MAX` temporarily or prefetch `frameWorld` summaries only), then step `setScrub` + `showFrame` with `requestAnimationFrame`, timed by wall clock.
   - Call it at the end of `runHistoryLive` when the run's elapsed time is under 15 s and the setting is on.
   - Add a play/pause button in `TimelinePanel.tsx`.
2. **Captions:** while playing, find markers in `timeline.markers` crossed since the last tick and render `apps/ui/src/map/Caption.tsx` (lower-third). Reuse the names from `MARKER_STYLE`.
3. **Stage previews:**
   - The engine emits `stage` progress events already (`job.stagesSeen` in `JobState`). The engine must also expose a partial world after each stage. Add an optional `previewWorldId` to `ProgressEvent` from `finishWorld` (`crates/worldhost` job runner: register the intermediate world as a temporary "frame"-like world after the stage). Without that, fall back to the stage list only.
   - In `PhaseFProgress.tsx`, when `previewWorldId` changes, call `showWorld(preview, "frame")` and set the matching base layer.
4. **ETA:** in `store/ui.ts` `updateJob`, record stage start times. On `endJob`, persist `{quality, detail, stage → ms}` to `localStorage`. Render `≈ N s` in `PhaseFProgress.tsx` and `TopBar.tsx`.
5. **Reveal:**
   - Add `apps/ui/src/features/explore/reveal.ts`, called from `finishHere` (`features/timeline/actions.ts:186`) after `showWorld`. It needs a world summary with the largest landmass centroid and bbox, the highest peak and the longest river. Add these to `WorldSummary` (`packages/engine-api/src/index.ts`) from `worldcore` labels and vector data (most already exist in the label set: continents, peaks, rivers).
   - Fly the camera with `getMap().flyTo` (`map/instance.ts`).
6. **World card:** add `apps/ui/src/features/explore/WorldCard.tsx`, with buttons that call `setTab("layers")`, `setChronicleOpen(true)` and `setTab("export")`.
7. **Detail chip:** render in `map/MapView.tsx` from `detailPending`.
8. **Reduced motion:** a `prefersReducedMotion()` helper in `lib/` is consulted by playback, the reveal and the chronicle animation (`map/chronicleSync.tsx`).

## Acceptance criteria
- After a Standard history run, a smooth playback of at least 40 distinct frames runs over 6–8 s and can be skipped. The scrubber ends at the branch end.
- During a High-quality finish, the map changes at least 4 times (one per completed stage) and the ETA is within ±30 % after the first run on that machine.
- On finish, the camera frames the largest landmass and the world card shows correct stats (cross-checked with the inspector and labels).
- With OS reduced-motion on, no animated camera moves or auto-playback happen.
- The detail chip appears while detail patches are pending and disappears when they are done.
