# 08: Inspector in plain language, with pinning and notes

**Perspectives:** Customer (Mara, Dev), PM P17–P19
**Impact:** medium · **Effort:** S (2–3 days) · **Tier:** Quick win

## Problem
`features/inspector/InspectorPanel.tsx` shows engine internals as primary facts (`walkthrough/16-inspector-landform.png`):
- "Cell #110897", "Plate #24"
- "Soil class 0", "River order Strahler 0", "Discharge 0.0 m³/s"
- Köppen code "BSk" without a name
- "Biome: Lake" with "NPP 0 gC/m²/yr", which reads like an error.

There's no summary, no way to keep a place, and no way to copy its facts into notes.

## Proposal
1. **Headline sentence** at the top, generated from the cell: *"Cold semi-arid steppe on a 1,532 m plateau. Mean 6 °C (−3 to 14 °C), 161 mm of rain a year, mostly in late summer. 12 km from Elsana."* It shows the landform name if any ("in the Seldurek Mountains").
2. **Human values first, codes second:**
   - "Köppen: Cold semi-arid (BSk)"
   - "Soil: Aridisol" (the name from the soil table)
   - "River: none" instead of "Strahler 0 / 0.0 m³/s"
   - Water cells say "Lake #277 (freshwater, 340 km²)" and hide land-only rows.
3. **Sections collapse**, and "Show technical" reveals the cell id, plate id, crust age and raw indices.
4. **Pin this place:** creates a user pin annotation (existing annotation system, `features/labels/actions.ts`) named after the nearest settlement or landform, with the headline as its note.
5. **Copy:** puts the headline + table as Markdown on the clipboard (writers paste it into notes).
6. **Compare:** shift-click a second point to show the two side by side (temperature/precip climographs overlaid). A stretch goal.
7. **Hover tips** on each row label explain the term (from the glossary, [16](16-glossary-and-help.md)).

## Mock-up
```
┌ Inspector ─────────────────────────────────────┐
│ Cold semi-arid steppe on a 1,532 m plateau,    │
│ 12 km from Elsana. Mean 6 °C (−3 to 14 °C),    │
│ 161 mm/yr, wettest in Jan.                     │
│ [📌 Pin]  [⧉ Copy]                             │
│────────────────────────────────────────────────│
│ ▾ Climate   (climograph)                       │
│   Köppen     Cold semi-arid (BSk)              │
│   Wind       4 m/s from the north              │
│ ▾ Land                                         │
│   Biome      Temperate grassland               │
│   Soil       Aridisol                          │
│   Feature    Seldurek Mountains (7,840 m)      │
│ ▾ People     4.1 /km² · Region Brashora        │
│ ▸ Technical  (cell, plate, crust age…)         │
└────────────────────────────────────────────────┘
```

## Implementation steps
1. **Names:**
   - Add `koppenName`, `soilName` and `biomeName` (if the biome is an id) to `CellInfo` in `crates/worldcore/src/inspect.rs` and `packages/engine-api/src/index.ts`, using the tables in `crates/worldcore/src/biome/`.
   - Add `lake: { id, areaKm2, saline }` instead of a bare id.
2. **Headline:** a pure function `describeCell(c: CellInfo): string` in `features/inspector/describe.ts` with unit tests covering ocean, lake, ice, desert, mountain and settlement cases. Choose words from thresholds (e.g. aridity < 0.2 → "arid") and month names.
3. **Restructure** `InspectorPanel.tsx`:
   - Wrap the sections in collapsible `Section`s with an `id` (persisted, as in [07](07-layers-panel.md)).
   - Move Cell/Plate/Crust age into a "Technical" section, collapsed by default.
   - Hide water/land-irrelevant rows by cell type.
4. **Pin:** call the existing annotation add path (`editAnnotations`, see `features/labels/actions.ts`) with a Point feature `{ name, note: headline }`.
5. **Copy:** `navigator.clipboard.writeText(markdown)`.
6. Add tooltips on `Row` labels using `Tip` from `components/controls.tsx`.

## Acceptance criteria
- No row shows a bare numeric class ("class 0") or a zero-valued river line on cells without a river.
- The headline reads correctly for at least 8 representative cell types (unit tests).
- Pin creates a visible labelled pin that survives a reload (annotations persist per world).
- Copy produces Markdown that pastes cleanly.
- The Technical section still exposes every value present today.
