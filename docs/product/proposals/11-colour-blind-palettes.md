# 11: Colour-vision-safe palettes and a palette preference

**Perspectives:** PM P38, Customer (Ana: classrooms), Marketing (brand-consistent look)
**Impact:** medium · **Effort:** S–M (3–4 days) · **Tier:** Quick win (categorical) + follow-up (all ramps)

## Problem
- `categorical()` in `crates/worldcore/src/palette.rs` uses ColorBrewer *Set1*. Its first three colours are red `[228,26,28]`, blue and green `[77,175,74]`, and in the plate preview they sit next to each other (`walkthrough/03-atmosphere.png`). Red/green adjacency can't be read by about 8 % of men (deuteranopia/protanopia).
- The temperature ramp (`TEMPERATURE`), the precipitation ramp (`PRECIP`) and the biome, Köppen and soil palettes have not been checked for colour-vision deficiency (CVD).
- The timeline marker colours (`MARKER_STYLE`) use both a glyph and a colour, which is fine.
- The chronicle heat map (`HEAT`, yellow→red) is fine for CVD, but has low contrast on the satellite layer.

## Proposal
1. **Change the default categorical palette** for plates and regions to a CVD-safe 12-colour set:
   - Okabe–Ito (8) extended with 4 Tol "muted" colours, ordered to maximise neighbour contrast.
   - Seams are drawn darker (already "dark seams are boundaries").
   - It's also calmer and more on-brand than the saturated Set1 ([13](13-visual-identity.md)).
2. **Continuous ramps:**
   - Temperature becomes a perceptually uniform diverging ramp centred at 0 °C (e.g. a "vik"/"roma"-like blue→white→red, or the Crameri "batlow" family). Check that the CVD simulation stays monotonic in lightness.
   - Precipitation becomes a sequential lightness ramp (white→teal→deep blue).
   - Density and NPP use viridis-like ramps.
3. **Palette preference** (Preferences → Colour vision): *Default*, *Deuteranopia/Protanopia-safe*, *Tritanopia-safe*, *High contrast*. Only the ramps that differ change. The palette choice goes in the tile URL (`&pal=cvd-rg`), so cached tiles don't mix.
4. **Pattern assist** for categorical layers (optional): hatch overlays for the 3 largest classes when *High contrast* is on.
5. **Exports:** posters and colour maps take the current palette, and the sidecar notes it.

## Implementation steps
1. **`crates/worldcore/src/palette.rs`:**
   - Add `pub enum PaletteSet { Default, CvdRg, CvdTritan, HighContrast }`.
   - Make `categorical(id)` delegate to `categorical_in(set, id)`, with the default switched to the CVD-safe table. This is a visual change: update the render goldens that hash tile bytes, if any.
   - Add alternative `Ramp` constants for `TEMPERATURE`, `PRECIP`, `DENSITY` and `SEQUENTIAL`.
2. **Biome/Köppen tables** (`crates/worldcore/src/biome/`): provide alternative colours where adjacent classes collide under CVD simulation. Run a small offline script that simulates CVD (Machado 2009 matrices) on all class pairs that share borders in a test world, and flags any ΔE2000 < 10.
3. **Tile plumbing:** parse `pal` in `apps/desktop/src-tauri/src/tiles.rs` and the WASM tile handler, pass it into `render.rs` and include it in the tile cache key.
4. **UI:** add the Preferences control ([10](10-keyboard-and-command-palette.md)). Store `palette` in `MapSlice` and append it to tile URLs in `map/sync.tsx` / `map/layerSpecs.ts`. The legend ([03](03-map-legend.md)) asks the engine for the active set.
5. **Exports:** add `palette` to `ExportRequest` (`packages/engine-api`, `crates/worldexport/src/request.rs`). Its default is `Default`, which keeps existing export goldens stable.

## Acceptance criteria
- Under simulated deuteranopia and protanopia, no two adjacent plates in the 12-colour set have ΔE2000 < 12 (scripted check committed under `crates/worldcore/examples/`).
- Temperature and precipitation ramps are monotonic in CIELAB L* (scripted check).
- Switching the palette re-renders tiles without stale mixing, and the legend matches.
- Default exports stay byte-identical except where the default categorical palette intentionally changed (documented in the SPEC changelog).
