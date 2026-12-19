# 06: Export recipes (destination presets), bundles, scale metadata and re-export

**Perspectives:** Producer (engine pipelines), Customer (Kai, Dev), CEO C6, PM P23–P27
**Impact:** high · **Effort:** M–L (7–10 days; the first three steps alone take about 3 days) · **Tier:** Larger bet with quick-win slices

## Problem
- `features/export/kinds.ts` lists 22 kinds and 14 resolution presets, organised by file format.
- Users must know engine conventions: Unity needs R16, little-endian and 2ⁿ+1 sizes; Unreal needs its component-aligned sizes; Godot has its own needs.
- The Export button stays disabled until a path is picked, with no hint (`ExportPanel.tsx:242`; `bugfix/06-export-poster-defaults.png`).
- Labels leak ids ("satellite", "contours:500").
- The sidecar JSON (`e2e/out/height.json`) records the vertical encoding but not the horizontal scale.
- No bundle (height + splats + normal + colour in one go), no tiling and no re-export.

## Proposal
### 1. "Export for…" recipes as the top of the Export panel
A grid of destination cards. Each one fills the existing `ExportDraft` fields and lists its companion files.

| Recipe | Produces | Key defaults |
|---|---|---|
| **Unity terrain** | `height.r16` + `splat_0.png` (+ `splat_1.png`) + `normal.png` + `terrain.json` + `IMPORT-UNITY.txt` | 2049² (choices 513–4097), azimuthal-equidistant crop around the view centre, detail erosion on where ≤ 2.6 km/px, metres mode |
| **Unreal landscape** | `height.png` (16-bit) + per-layer weight PNGs + `landscape.json` + `IMPORT-UNREAL.txt` | 2017² (505/1009/2017/4033/8129), XY scale in cm, Z scale = range_m × 100 / 512 |
| **Godot (Terrain3D / HTerrain)** | `height.r16` or `height.exr` + `splat.png` + `godot.json` | 2048² region-aligned |
| **Blender displacement** | `height.tif` (float32) + `albedo.png` | Equirectangular or crop |
| **Space skybox / planet** | Cube map, 6 faces, satellite layer + height cube | 2048 per face |
| **Print poster** | PDF/SVG poster with legend, labels, graticule, title | A3/A2/A1 at 300 dpi; style: Atlas / Satellite / Political |
| **TTRPG regional map** | PNG + PDF with hex or square grid, labels and scale bar ("1 hex = 10 km") | Crop to view, letter/A4 tiling |
| **GIS** | GeoTIFF + `.tfw` + GeoJSON vectors | Equirectangular |
| **Custom…** | Today's full panel | – |

### 2. Bundle export
- A recipe writes into a **folder** (`<name>-unity/`) in one job, with one progress bar and one "Open folder" toast.
- The job is internally a list of `ExportRequest`s run sequentially, sharing the detail patch cache.

### 3. Better sidecar (all heightmaps)
- Add to the existing JSON:
  - `metresPerPixel` (at the centre) and `extentKm` `[w, h]`
  - `centre` `[lat, lon]` and `planetRadiusKm`
  - `seaLevelM` and `heightRangeM`
  - a `recipe` string for exact regeneration
  - per-engine `engineHints` (Unity `terrainSize` x/y/z in m; Unreal `scale` x/y/z).
- The `README/IMPORT-*.txt` files contain 5-step import instructions with the numbers already filled in.

### 4. Tiled export
- Option "Split into N×M tiles", with a shared 1-px edge for multi-terrain (Unity neighbours, Unreal World Partition).
- File naming `height_x{i}_y{j}.r16`.

### 5. Path and labels fixes
- Default output: `Documents/Terracana/<project>/<recipe or kind>/`. The Export button is always enabled and asks for a path only when needed (shown as a path chip with **Change…**).
- Human labels everywhere: "Satellite", "Contours (500 m)", "Settlements".

### 6. Export profiles and re-export
- Each recipe run is remembered per project (`exportHistory` in the project file).
- "Re-export" re-runs it on the current finished world, for example after a re-generate or a fork finish.

## Mock-up
See `export-presets.svg`.

```
┌ Export ─────────────────────────────────────┐
│ EXPORT FOR…                                 │
│ ┌──────┐ ┌──────┐ ┌──────┐ ┌──────┐         │
│ │Unity │ │Unreal│ │Godot │ │Blender│        │
│ └──────┘ └──────┘ └──────┘ └──────┘         │
│ ┌──────┐ ┌──────┐ ┌──────┐ ┌──────┐         │
│ │Poster│ │TTRPG │ │Skybox│ │ GIS  │ Custom… │
│ └──────┘ └──────┘ └──────┘ └──────┘         │
│─────────────────────────────────────────────│
│ Unity terrain                               │
│ Area     ◉ Current view (≈ 410 × 410 km)    │
│          ○ Whole planet (equirect)          │
│ Size     [2049² ▾]   ≈ 200 m per pixel      │
│ Tiles    [1 × 1 ▾]                          │
│ Detail erosion  ☑ (≈ 40 s)                  │
│ Includes: height.r16 · splat ×2 · normal ·  │
│           terrain.json · IMPORT-UNITY.txt   │
│ To  📁 Documents/Terracana/Kelkarora/unity  │
│                               [Change…]     │
│ [            Export bundle             ]    │
│ Recent: Unity 2049² · 12:04  ↻ Re-export    │
└─────────────────────────────────────────────┘
```

## Implementation steps
1. **Quick slice (about 1 day):**
   - Default the output path. `features/export/actions.ts` gets `defaultOutPath(kind, projectName)` through a new `engine.defaultExportDir()` (Tauri: `dirs::document_dir()/Terracana`).
   - Initialise `exportDraft.outPath` when the tab opens.
   - Add display names for layers and vectors (`COLOR_LAYERS` and vector ids in `kinds.ts` → `{ id, name }`).
2. **Sidecar:** extend the sidecar writer in `crates/worldhost/src/export.rs` (where heightmap JSON is written next to the raster) with `metresPerPixel`, `extentKm`, `centre`, `planetRadiusKm`, `heightRangeM` (from `HeightEncoding`, `crates/worldexport/src/heightmap.rs:42`), `recipe` and `engineHints`. Compute the scale with the same maths as `exportPixelKm` in `kinds.ts`, ported to Rust (`worldexport::raster`).
3. **Recipes:**
   - Add `apps/ui/src/features/export/recipes.ts`: `Recipe { id, name, icon, description, steps: (world, view) => ExportRequest[], options: RecipeOption[] }`.
   - Add `features/export/RecipeGrid.tsx` and `RecipeForm.tsx`. "Custom…" shows today's `ExportPanel` body.
4. **Bundle job:** add `runBundle(requests, folder)` in `features/export/actions.ts`, which runs the requests sequentially in one `startJob("export", …)` with a fraction across items. Native optimisation (later): a `export_bundle` Tauri command in `commands.rs` that shares one patch cache across requests (`worldexport` already chunks with a shared cache per request).
5. **Import notes:** templated text files in `crates/worldexport/src/` (e.g. `import_notes.rs`) written by the bundle command, with the numbers already filled in.
6. **Unreal weight maps:** split the splat RGBA into per-layer 8-bit grayscale PNGs (a new `SplatFormat::PerLayer` in `worldexport::maps`).
7. **Tiling:** add `tiles: [nx, ny]` to `ExportRequest` (`packages/engine-api/src/index.ts`, `crates/worldexport/src/request.rs`). The host loops over sub-crops with a 1-px overlap and names the files with `_x{i}_y{j}`.
8. **Hex/square grid:** add a `grid: { kind: "hex"|"square", sizeKm }` overlay in `crates/worldexport/src/svg.rs` (poster) and a raster grid in `maps.rs` for PNG.
9. **History and re-export:** store `exportHistory: { recipeId, options, at }[]` in the project metadata via a new `engine.setProjectMeta`, or in `localStorage` keyed by project id for v1.

## Acceptance criteria
- With a finished world open, the Export button is enabled immediately, and the default folder is created on first export.
- The **Unity** recipe produces files that import into Unity 6 Terrain with the documented settings, at the right size and height (spot-check: a known peak's height matches within one 16-bit step).
- The **Unreal** recipe's PNG imports at the suggested scale, and the landscape's max height matches `heightRangeM` within 1 %.
- The sidecar includes `metresPerPixel` matching `exportPixelKm` × 1000 within 0.5 %.
- Tiled 2×2 export: adjacent tiles share identical edge rows and columns.
- No internal ids are visible in the Export UI.
- Default (Custom) exports stay byte-identical to today's (existing golden tests in `worldexport/tests`).
