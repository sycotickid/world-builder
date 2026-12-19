# 15: World touch-ups: local edits without re-rolling

**Perspectives:** CEO ("don't build Gaea, but don't force re-rolls"), Customer (Mara, Dev, Kai), Producer
**Impact:** high (for writers and GMs) · **Effort:** L (2–3 weeks) · **Tier:** Larger bet

## Problem
- A user who loves 95 % of a world but needs one strait, one more mountain range or one smaller desert has two options today:
  - re-roll (a new seed or preset)
  - fork the history with new parameters.
- Both change everything. Phase F re-run from a stage exists ("Re-generate" in `LayersPanel.tsx`, `rerunFrom` in the Engine API, SPEC §9.4), but it only accepts *global* parameter patches.
- Competitors like Azgaar and Wonderdraft let you paint land directly. Terracana's selling point is causality, so edits should be *physical nudges* that the simulation then makes consistent.

## Proposal
**Touch-up brushes** on a finished world. Each one writes a small, serialisable *edit layer* that Phase F consumes, and re-runs from the terrain stage, so climate, rivers, biomes and people all respond.

| Brush | Effect (physical meaning) |
|---|---|
| **Raise / lower land** | Adds an uplift/subsidence field (Gaussian, radius 50–500 km, ±0–3 km) applied after isostasy |
| **Mountain range** | Draw a polyline: adds an orogen ridge with a profile (height, width) that detail erosion then carves |
| **Carve strait / channel** | Draw a polyline: lowers to −200 m along a width |
| **Wetter / drier** | A precipitation multiplier field (×0.5–×2) applied in the climate stage |
| **Warmer / cooler** | A local temperature offset (±5 °C) |
| **Plant a city** | A user settlement with a name, so population and routes respect it |

- Edits are listed (with names, toggles and strength) and stored in the project as part of the finished world's recipe. Recipes stay deterministic: `(config, seed, branch path, edits)`.
- **Apply** re-runs Phase F from the earliest affected stage. That takes about 10 s at Standard, with stage previews ([05](05-progress-and-reveal.md)).
- **Before / after** toggle on the map.

## Mock-up
```
┌ Touch up ──────────────────────────────────────┐
│ Brush  [Raise] [Range] [Strait] [Wet] [Warm] [City]
│ Size   ━━━━━○━━━━━ 180 km   Strength ━━○━━ +1.2 km
│────────────────────────────────────────────────│
│ EDITS                                          │
│ ☑ Range "Spine of Elsana"      ✎  ✕            │
│ ☑ Strait "Gris Gap"            ✎  ✕            │
│ ☐ Drier: north basin  ×0.7     ✎  ✕            │
│────────────────────────────────────────────────│
│ ⟳ Re-runs from Terrain (≈ 11 s)  [ Apply ]     │
│ ◐ Before / after                               │
└────────────────────────────────────────────────┘
```

## Implementation steps
1. **Edit model:** add `WorldEdits { uplift, ranges, straits, precip, temp, cities }` in `crates/worldcore/src/config.rs`, with serde round-trip and a hash that participates in the world fingerprint (so the persistent detail patch cache invalidates correctly, SPEC §7.4).
2. **Pipeline hooks:**
   - Terrain: `crates/worldcore/src/terrain.rs` applies uplift, ranges and straits after isostasy, before hydrology.
   - Climate: `crates/worldcore/src/climate/` multiplies precipitation and offsets temperature.
   - Population: `crates/worldcore/src/population/settlements.rs` seeds user cities.
3. **API:** `rerunFrom(world, stage, patch)` gains `edits`. `finishWorld` records the edits in the world meta (`packages/engine-api/src/index.ts`, `crates/worldhost`).
4. **UI:**
   - Add `features/touchup/TouchUpPanel.tsx` (a "Touch up" section in the Explore workspace, [17](17-workflow-navigation.md)).
   - Brushes in `map/interactions.ts` reuse the line and polygon draft tools (`draft`, `finishDraft`) and add a circle brush.
   - Show a GeoJSON preview overlay before applying.
5. **Before/after:** keep the previous world id and swap with `showWorld`, or use a split-screen compare (two synced maps).
6. **Determinism tests:** the same edits applied twice give byte-identical tiles. Edits with all toggles off equal the unedited world.

## Acceptance criteria
- Raising a 300 km blob by 2 km produces a highland whose rain shadow and rivers visibly respond after Apply.
- Carving a strait splits a landmass, and the continent count and labels update.
- Edits persist in save/open and in recipes, and re-opening rebuilds an identical world.
- Disabling all edits reproduces the original world exactly (fingerprint equal).
