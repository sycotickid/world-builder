# 22: Phase F stage previews (the finish reveal, made concrete)

**Perspectives:** Producer (the payoff beat), Marketing (the moment people record), PM R2-P11
**Impact:** high · **Effort:** M (5–7 days) · **Tier:** Next (supersedes the stage-preview part of 05)

## Problem
SPEC §9 step 3 says "Phase F progress shows stage previews", and the architecture diagram in §2.1 lists "live stage previews". The app shows a numbered checklist (`apps/ui/src/features/timeline/PhaseFProgress.tsx`): six names, a percentage and a Cancel button. The globe doesn't change until the whole world lands. A Standard finish takes about 10 s, which is long enough to be a show and short enough to stay engaging, and today it is dead time.

## Proposal
As each Phase F stage completes, the globe crossfades to a preview of what it just made, with a caption:

| Stage done | Globe shows | Caption |
|---|---|---|
| Terrain & isostasy | hypsometric + hillshade | "The land settles: 31 % above the sea" |
| Atmosphere & climate | annual temperature | "Climate: −38 °C to 31 °C" |
| Rivers, lakes & erosion | rivers over relief | "1 240 rivers carve their valleys" |
| Recent epoch | snow & ice | "The last ice age leaves 4 % under ice" |
| Biomes, Köppen & soils | satellite blend | "Forests, steppe and desert take hold" |
| Population | population density | "People spread from 3 homelands" |

Then the finish reveal from proposal 05: a 1.5 s camera glide to the largest landmass and a world card.

```
┌─────────────────────────── globe ───────────────────────────┐
│              (satellite preview fading in)                   │
│                                                              │
│  ✓ Terrain  ✓ Climate  ✓ Rivers  ● Biomes 62 %  ○ People     │
│  "Forests, steppe and desert take hold"          [Cancel]    │
└──────────────────────────────────────────────────────────────┘
```

See [stage-previews.svg](stage-previews.svg).

## Implementation steps
1. **Engine API (host, 2 days).**
   - `finishWorld`/`rerunFrom` progress already streams `{ stage, fraction }`. Add a `stageDone` progress message carrying a provisional world handle: `{ stage, previewId }`.
   - In `crates/worldhost/src/api.rs`, after each stage, register the partial world under a preview id (the stages already produce a `World` with `stages` filled incrementally) so the existing tile server can render layers whose `stage` is present. Previews are freed when the job finishes or is cancelled.
   - Pure: previews are the same data the final world will have for those stages, so there is no determinism risk.
   - Web: the worker posts `stageDone` the same way; tiles for a preview are served by the same worker between stages (see proposal 23 for queueing).
2. **Captions (1 day).** A `stageSummary(previewId, stage)` call returning 1–2 numbers per stage (land %, temperature range, river count, ice %, population sources). Format in `PhaseFProgress.tsx`.
3. **UI (2–3 days).**
   - `apps/ui/src/map/sync.tsx`: while a finish job runs, point the base raster at `tileUrl(previewId, layerForStage)` and crossfade with the double-buffered raster already used for era snapshots (`map/buffered.ts`).
   - `PhaseFProgress.tsx`: a horizontal step row over the map bottom instead of the panel checklist; captions fade per stage.
   - Reduced motion: swap without crossfade; no camera glide.
4. **Reveal (1 day).** On completion, `map.flyTo` the largest landmass centroid (from `worldSummary`), then show the world card (proposal 18's planet card, small form).
5. **Tests.** UI race test (like `timeline/race.test.ts`) that a cancel during previews leaves no preview layer and no orphan preview on the host; host test that preview tiles equal final tiles for completed stages.

## Acceptance criteria
- During a Standard finish, the globe changes at least four times, each with a caption.
- Tiles of a preview are byte-identical to the final world's tiles for the same layer.
- Cancelling restores the previous view with no leaked previews.
