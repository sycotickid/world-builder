# 07: Layers panel and on-map layer switcher

**Perspectives:** PM P13–P16, Customer (Dev, Ana)
**Impact:** medium-high · **Effort:** S–M (3–4 days) · **Tier:** Quick win

## Problem
- The Layers tab is a long scroll (`features/explore/LayersPanel.tsx`): base layer chips, an overlay `<select>`, relief and view, sun and date, vector overlays, contours and re-generate.
- Debug layers ("DEM (land, Terrarium)", "DEM (with bathymetry)", "Test pattern") are visible to all users (`walkthrough/13-finished.png`; `lib/layers.ts`).
- Base and overlay pick from the same list with two different control types.
- The left panel shows one tab at a time, so switching layers hides the Inspector.
- Unavailable layers explain themselves only in a hover tooltip (`LayersPanel.tsx:38`).

## Proposal
1. **On-map layer switcher** (top-left of the map): a compact button showing the active layer's thumbnail and name.
   - Clicking it opens a popover grid of layer tiles (a tiny swatch rendered from the legend ramp, [03](03-map-legend.md)) grouped as Terrain, Geology, Climate, Life, People.
   - Number keys 1–9 select favourites ([10](10-keyboard-and-command-palette.md)).
   - This frees the left panel for Inspector or Labels while switching layers.
2. **"Looks" presets** at the top of the Layers panel: one click sets base + overlay + hillshade + vectors.
   - *Atlas:* satellite, hillshade, rivers, labels.
   - *Political-ish:* regions + settlements + routes.
   - *Climate study:* Köppen + coastline.
   - *Topographic:* elevation steps + contours.
   - *Clean globe:* satellite, no vectors.
3. **Restructure the panel** into collapsible sections (remembered open/closed):
   - **Layer** (base + overlay with an "Add overlay" button and blend opacity)
   - **Map features** (vector toggles in a 2-column grid with icons)
   - **Relief** (hillshade, 3D, detail)
   - **Lighting** (sun and date)
   - **Advanced** (re-generate, debug when enabled).
4. **Hide debug layers** unless dev build or `?debug` (`main.tsx` already reads `?debug`).
5. **Unavailable layers** show inline, in muted text under the chip group: "Regions need population detail High or more. Change in Setup → People" (a link that jumps there).
6. **Monthly layers:** a month scrubber with ▶ play (animate the 12 months at 2 fps) instead of a slider label "Month: Jul".

## Mock-up
```
Map (top-left):                       Popover:
┌──────────────────────┐              ┌ Terrain ─────────────────────────────┐
│ ▣ Satellite blend  ▾ │──click──►    │ ▣ Hypsometric  ▣ Steps               │
└──────────────────────┘              │ Geology  ▣ Plates ▣ Crust ▣ Crust age│
                                      │ Climate  ▣ Temp ▣ Precip ▣ Köppen …  │
                                      │ Life     ▣ Biomes ▣ Satellite ▣ NPP …│
                                      │ People   ▣ Density ▣ Regions (High+) │
                                      │──────────────────────────────────────│
                                      │ Looks: Atlas · Topo · Climate · Clean│
                                      └──────────────────────────────────────┘
```

## Implementation steps
1. In `lib/layers.ts`, add `debug: true` to the Debug group, and export `visibleGroups(debug: boolean)`. Use it in `LayersPanel.tsx` and the new switcher.
2. Add `apps/ui/src/map/LayerSwitcher.tsx`, rendered in `MapView.tsx`. It reuses the availability logic in `LayersPanel.tsx:30-45` (extract it to `lib/layers.ts` as `layerAvailability(def, world, detail)` → `{ ok, reason }`).
3. Add `apps/ui/src/features/explore/looks.ts`, with `Look { id, name, apply: Partial<MapSlice> & { vectors } }`. Apply through `setMap` + `toggleVector`.
4. Split `LayersPanel.tsx` into section components. Store collapse state in `localStorage` (a small hook in `components/controls.tsx` `Section` with an `id` prop).
5. Month play: `setInterval` stepping `month`, stopped on unmount or any manual change.
6. Wire "Change in Setup → People" with `setTab("setup")` and a new `setSetupStep("people")` (expose the step in the store instead of `useState` in `SetupPanel.tsx`).

## Acceptance criteria
- Layers can be switched from the map without leaving the Inspector tab.
- Debug layers are not visible in a release build without `?debug`.
- Each look sets a reproducible map state. Applying the same look twice is idempotent.
- Unavailable layers show a visible reason and a working link to the setting.
- Monthly playback animates 12 months and stops on interaction.
