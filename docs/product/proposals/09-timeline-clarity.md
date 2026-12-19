# 09: Timeline clarity: legend, filters, named moments and a "Pangaea finder"

**Perspectives:** CEO C2 (make the moat visible), PM P20–P22, Producer
**Impact:** high · **Effort:** M (4–5 days) · **Tier:** Larger quick-win

## Problem
- The timeline (`features/timeline/TimelinePanel.tsx`) is the product's unique feature, but:
  - Event markers are bare glyphs (◉ ✳ ❄ ⋀ ✕ ↻ ⌄, `MARKER_STYLE` lines 29–37), explained only by an SVG `<title>` hover. Clusters overlap ("✕✕⋀", `walkthrough/13-finished.png`).
  - Sparklines (Land, Continents, Largest share, CO₂, Temperature) have no axis.
  - Six action buttons compete in one row. "Finish world here" is styled primary even while disabled during a run (`walkthrough/06-history-running.png`).
- Finding "the moment when the continents were most joined" requires reading the "Largest share" sparkline.

## Proposal
1. **Legend and filter chip row** to the left of the marker lane:
   - Each kind gets a chip with its glyph, name and count ("✕ Collisions 14").
   - Clicking a chip toggles visibility. Hovering highlights those markers.
2. **Clustering:** markers closer than 10 px merge into a numbered badge ("3"). Hovering it lists the events, and clicking zooms the timeline x-axis around them. The timeline also gets wheel-zoom and drag-pan.
3. **Named moments** ("bookmarks"):
   - Users can bookmark the scrub time with a name ("The Long Rift").
   - Bookmarks show as flags above the axis and appear in the branch selector and the Chronicle backdrop.
   - They are stored in the project.
4. **Moment finder** (a "Find…" button):
   - Preset queries over the metric series: *Most joined (supercontinent)*, *Most dispersed*, *Most land*, *Coldest*, *Warmest*, *Most continents*.
   - Each query jumps the scrubber to the best frame on the current branch and shows "Supercontinent at 236 Myr (largest landmass 82 %)".
   - Uses data already in `timeline.metrics`.
5. **Action hierarchy:**
   - The primary action is contextual: during a run, **Cancel**; after a run, **Finish world here**; on a finished world, **Explore**.
   - Secondary actions (Continue, Fork, Export frame) go in a split button or overflow menu, with a one-line explanation on hover ("Fork: start a new branch from this moment with different settings").
6. **Metric axes:** hovering a sparkline shows its value at the cursor time, with min and max labels at its ends. Flat series (e.g. CO₂ with `co2Evolution: fixed`) collapse to a single value label.
7. **Branch lanes:** label the branches inline at their fork point. Branch rename lives here, not only in the Library.

## Mock-up
See `timeline.svg`.

```
┌ Timeline ─ main ▾ ─ 236 Myr ───────────────────── [Find… ▾] [★ Bookmark] [ Finish world here ] [⋯] ┐
│ ✕ Collisions 14  ⋀ Rifts 6  ↻ Reorg 9  ◉ Super 2  ✳ Dispersal 1  ⌄ Subduction 4                    │
│     ✕   ↻   ③   ⋀      ◉        ✕  ⑤    ↻    ✳                ★ The Long Rift                      │
│ 0 ─────── 50 ────── 100 ────── 150 ────── 200 ──|─── 250 ────── 300 ────── 350 ────── 400 Myr       │
│ Land 29 %       ~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~|~~~~~~~~~~~~~~   (24–31 %)                         │
│ Largest share   ___/‾‾‾‾\_____________/‾‾‾‾‾‾‾‾‾‾\_____         (34–82 %)                         │
│ main ●━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━●    │
│ hot             └──────────────────────────────────────────────────◆ (finished at 380)            │
└────────────────────────────────────────────────────────────────────────────────────────────────────┘
```

## Implementation steps
1. **Legend row:** in `TimelinePanel.tsx`, compute counts per `Marker["kind"]` from `timeline.markers`. Render the chips above the SVG and keep `hiddenKinds: Set` in component state (persist it in `localStorage`).
2. **Clustering:** in the marker render loop (`TimelinePanel.tsx:272-292`), sort the markers by x and greedily merge any within 10 px. Render a `<g>` with a circle and count. The hover list uses a positioned `<div>` tooltip, not `<title>`.
3. **Zoom/pan:** keep `viewRange: [t0, t1]` in state. The x-scale `x()` uses `viewRange`. Wheel zooms around the cursor and middle-drag or shift-drag pans. Add a "Reset zoom" button.
4. **Finder:** add `features/timeline/finder.ts`, pure functions over `timeline.metrics` (largest share max/min, land max, temperature min/max, continents max), returning `{ tMyr, label }`. Unit-test them on a synthetic timeline.
5. **Bookmarks:** store `bookmarks: { branchId, tMyr, name }[]` in project metadata. Until there's a project-meta API, persist them alongside annotations, or add `engine.setProjectMeta(projectId, key, json)` (also needed by [06](06-export-presets.md) export history). Render flags in the SVG.
6. **Action hierarchy:** refactor the button row (`TimelinePanel.tsx:185-215`) into a `primaryAction` chosen by state plus an overflow menu component (`components/Menu.tsx`, new, keyboard accessible).
7. **Sparkline hover:** add a vertical hover line plus a value readout. Compute min and max per series once.

## Acceptance criteria
- Every marker kind is identifiable without hovering (legend visible). Toggling a kind hides its markers.
- No overlapping glyphs at the default width. Clusters expand on hover or click.
- "Find → Most joined" lands on the frame with the maximum "largest share" on the current branch.
- Bookmarks persist across save and reopen.
- During a history run, only Cancel is styled primary.
