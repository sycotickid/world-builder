# 03: Map legend for every layer

**Perspectives:** Customer (Ana, Dev), PM P12, Marketing (comprehension)
**Impact:** very high · **Effort:** M (4–5 days) · **Tier:** Quick win (high value per effort)

## Problem
- None of the 20 raster layers has a legend (`grep -i legend apps/ui/src` finds nothing).
- Colour ramps are defined only in Rust (`crates/worldcore/src/palette.rs`: `OCEAN`, `LAND`, `TEMPERATURE`, `PRECIP`, `DENSITY`, `SEQUENTIAL`, `HEAT`, `categorical`), plus biome, Köppen and soil palettes in `crates/worldcore/src/biome/`.
- Users can't tell whether purple is hot or cold, which green is "temperate forest", or what an elevation step is worth. Poster export has a "legend" option in the SPEC (§8 Poster) but there's no UI equivalent.

## Proposal
- **Placement:** a compact, collapsible legend card at the bottom-left of the map (above the scale bar) that follows the active base layer (and the overlay, if any).
- **Continuous layers:** a horizontal gradient bar with 4–6 tick labels in the layer's unit (°C, mm/month, W/m², gC/m²/yr, Myr, people/km², m).
  - For monthly layers it shows the month.
  - Elevation shows a split land/ocean bar with 0 m marked.
- **Categorical layers** (biome, Köppen, soils, crust type, plates/regions): a swatch list of *the classes present in this world*, sorted by area, with the top 8 visible and "+N more" expandable.
  - Hovering a swatch highlights that class on the map (dims the others through a raster opacity mask or a `classFilter` tile parameter, phase 2).
- **Live value:** when the cursor is over the map, a needle marks the hovered value on the bar ("12.4 °C").
- **Single source of truth:** the engine exposes `legend(layerId)` → `{ kind: "ramp", unit, stops: [value, rgb][] } | { kind: "classes", items: [{ id, name, rgb, areaFrac }] }`, generated from the same Rust constants used to render tiles, so legend and map can never disagree.
- **Export:** the same legend data renders into poster SVG/PDF (closing the SPEC §8 "legend" option) and into the photo mode ([18](18-photo-mode-share-card.md)).

## Mock-up
See `legend.svg`.

```
┌ Temperature · July ─────────── ▾ ┐     ┌ Köppen climate ─────────────── ▾ ┐
│ ███████████████████████████████  │     │ ■ Af  Tropical rainforest   18 % │
│ -40   -20    0    20    40 °C    │     │ ■ BWh Hot desert            14 % │
│              ▲ 12.4 °C           │     │ ■ Cfb Oceanic               11 % │
└──────────────────────────────────┘     │ ■ Dfc Subarctic              9 % │
                                         │   + 14 more                      │
                                         └──────────────────────────────────┘
```

## Implementation steps
1. **Rust:** add `pub fn legend(layer: &LayerId, world: Option<&World>) -> Legend` in `crates/worldcore/src/palette.rs` (or a new `legend.rs`).
   - Map each layer family to its ramp and unit.
   - For categorical layers, iterate the world's class field to compute area fractions (cheap: one pass over Tier B cells).
   - Reuse the biome, Köppen and soil name tables from `crates/worldcore/src/biome/`.
2. **Host:**
   - Add the Tauri command `layer_legend(world_id, layer)` in `apps/desktop/src-tauri/src/commands.rs`.
   - Add the WASM binding in `crates/worldwasm`.
   - Add `legend(w: WorldId, layer: LayerId): Promise<Legend>` to `EngineAPI` (`packages/engine-api/src/index.ts`), with implementations in `native.ts`, `wasm.ts` and `mock.ts`.
3. **UI:**
   - Add `apps/ui/src/map/Legend.tsx`, rendered inside `.map-wrap` in `App.tsx`. Fetch the legend for the resolved base layer id (`resolveLayer` in `lib/layers.ts`) and cache it per `(world.id, layerId)`.
   - Collapsing state lives in `MapSlice` (`legendOpen`).
   - The hover value comes from the existing `mousemove` in `map/interactions.ts`. Throttle it to 10 Hz and call `engine.inspect()` only for the needle value (or add a cheaper `sample(layer, lat, lon)`).
4. **Highlight on hover (phase 2):** add a `&hl=<classId>` tile parameter that renders non-matching pixels at 30 % alpha (`crates/worldhost/src/tiles.rs` / `render.rs`).
5. **Poster:** pass `Legend` into `crates/worldexport/src/svg.rs`, which draws it in the bottom-right corner when `legend: true`, and add the toggle in `ExportPanel.tsx` options.
6. **Styling:** reuse the `--panel-2` and `--line` tokens. The legend is semi-transparent over the map (`backdrop-filter: blur(6px)`).

## Acceptance criteria
- Every non-debug base layer shows a legend with correct units. Categorical legends list only classes present in the world, with names (not codes alone).
- For 10 random map points, the colour under the cursor matches the legend position within one ramp segment (automated check: render a legend stop and sample the tile).
- The legend collapses to a one-line title. Its state persists across sessions.
- Poster SVG with the legend option includes the same legend.
- Keyboard: the legend's expand control is focusable and labelled (`aria-expanded`).
