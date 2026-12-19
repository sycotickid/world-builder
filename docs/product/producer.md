# Game development producer review: scope, polish, feel, pipelines

## The create→explore loop

```
 Setup ──► Preview plates ──► Run history (Phase H, ~3.5 s) ──► Scrub / pick ──► Finish (Phase F, ~10 s)
   ▲                                                                                     │
   └──── Fork / Continue ◄──── Explore (layers, inspector, labels, chronicle) ◄──────────┘
                                         │
                                         └──► Export (22 kinds) / Save
```

**Pacing verdict:** the *compute* pacing is great (seconds, not minutes, at Standard). The *experience* pacing is flat:

- There is no anticipation. Nothing tells the user what will happen before pressing "Create & run history".
- There is no spectacle during the run. The globe may sit on the plate preview (`walkthrough/06-history-running.png`).
- There is no payoff when the world finishes. The layer just swaps in, the camera doesn't move and nothing is named.
- There is no "next thing to try" prompt.

A good loop has a beat at each transition. We have the content, we just don't stage it.

## Feel and juice audit

| Moment | Today | Proposed juice | Cost |
|---|---|---|---|
| Place a seed | A circle appears with a drag handle and an arrow (`setupFeatures.ts`) | Soft "ripple" ring on drop; the plate preview animates its boundaries in (200 ms) | S |
| Run history | Top-bar progress bar, timeline fills | Live plate animation on the globe each frame. Event markers "pop" in on the timeline as they're detected, with a toast such as "Collision: two continents meet (126 Myr)" | M |
| Finish world | A checklist overlay, then a swap | Stage previews (terrain → climate → rivers → biomes) crossfading on the globe; on completion a 1.5 s camera glide to the largest landmass, the continent label fading in, and a chime-free "World complete" card with stats | M |
| Scrub timeline | Map updates per frame | Snap to markers with a subtle magnet; a ghost of the finished world's coastline when scrubbing on its branch | S |
| Detail tiles | Blurry → sharp with no signal | Thin "refining terrain" shimmer in the corner and a fade-in of refined tiles | S |
| Chronicle play | Era-by-era animation (already good) | Era title card ("The Age of the Furrow") lower-third fade | S |
| Export done | Toast | Toast with **Open file** / **Show in folder** buttons and a thumbnail | S |

All motion respects `prefers-reduced-motion` (see [10](proposals/10-keyboard-and-command-palette.md)).

## Scope and polish triage

**What's in great shape (protect it):**
- Determinism and recipes. These are a producer's dream for bug reports and sharing.
- The fork/continue model.
- The chronicle's voice and map sync.
- The detail-erosion river and valley rendering at deep zoom (`rivers/run3-z9.2-detail.png`).

**What looks like scope creep vs. polish debt:**
- 22 export kinds and 14 resolution presets show breadth without curation. Curate them, don't add more.
- Debug layers ship to users.
- Some SPEC-promised UX is not built:
  - Phase F stage previews (§9.3)
  - animated wind streamlines, jet streams and ocean currents as layers (§7.2)
  - a contours layer exists as a vector; slope, watersheds, wetlands and floodplains are listed in §7.2 but not in `lib/layers.ts`.
  Either build or de-scope these in the SPEC, so the doc matches the product.

**Polish backlog by player-visible impact:** autosave › legends › finish reveal › export recipes › timeline legend › inspector wording › photo mode › colour-blind palettes › shortcuts.

## Export pipelines into engines

Current capability is strong at the file level (R16/R32/PNG16/GeoTIFF, 2ⁿ+1 sizes, splat maps, normal map, cube map, JSON sidecar). What's missing is the **pipeline**: presets, scale, tiling, batch and re-export.

### Engine targets

| Engine / tool | Heightmap expectation | Sizes | Masks | What we should emit |
|---|---|---|---|---|
| **Unity** (Terrain) | RAW 16-bit, little-endian (Windows byte order), square | 513, 1025, 2049, 4097 (2ⁿ+1) | Terrain Layers via splat RGBA (4 per map) | `.r16` + `splat0.png` (+ `splat1.png`) + `terrain.json` with `terrainWidthM`, `terrainLengthM`, `terrainHeightM`, and an import cheat-sheet `README.txt` |
| **Unreal** (Landscape) | 16-bit grayscale PNG or RAW | Recommended overall sizes 505, 1009, 2017, 4033, 8129 (component-aligned) | Weight-map PNGs per layer | `.png` 16-bit + per-layer weight PNGs + `landscape.json` with an XY scale (cm/px) and a Z scale computed so that 32768 equals the max height (`Z = range_m × 100 / 512`) |
| **Godot 4** (Terrain3D / HTerrain) | EXR/R16, or a PNG16 heightmap | Any; region tiles of 1024 (Terrain3D) | Control and splat maps | `.r16` or `.exr` (32-bit float) + `splat.png` + `godot.json` with the vertical scale |
| **Blender** | 32-bit float EXR/TIFF displacement | Any | Colour as albedo | GeoTIFF already works; add EXR |
| **QGIS / GIS** | GeoTIFF + world file | Any | – | Already have `.tif` + `.tfw` |

### Gaps and proposals (detail in [06](proposals/06-export-presets.md))

1. **Destination presets**:
   - "Unity terrain"
   - "Unreal landscape"
   - "Godot Terrain3D"
   - "Blender displacement"
   - "Print poster A2"
   - "TTRPG regional map + hex grid"
   - "Space skybox (cube map)"

   Each fills kind, size, projection (a local azimuthal crop for regional terrain, avoiding equirectangular distortion), detail erosion and companions.
2. **Bundle export**: one click writes heightmap + splats + normal + colour + sidecar into a folder.
3. **Horizontal scale** in the sidecar (`metresPerPixel`, and `extentKm` at the centre). Add `engineHints` per target.
4. **Tiled export** with N×M tiles and a 1-px shared edge (for Unity multi-terrain / Unreal World Partition).
5. **Export profiles** saved per project. "Re-export all" after a re-generate.
6. **Sea level option**: write ocean as a constant floor vs. real bathymetry (exists as `clamp_sea_floor`, `heightmap.rs:35`). Surface it in presets.

## Producer's recommended sequencing (three milestones)

**M1 "Never lose, always understand" (about 2 weeks):** autosave and close guard, legends, debug layers hidden, export path defaults, inspector wording, random default seed.

**M2 "First five minutes" (about 3 weeks):** welcome and preset cards, setup modes, Phase H live animation, Phase F previews and the finish reveal, timeline legend and filters.

**M3 "Take it with you" (about 3–4 weeks):** export recipes and bundles, tiling, photo mode and planet card, colour-blind palettes, keyboard and command palette, project home.

Later bets: world touch-ups (local edits), compare view for forks, hex-grid overlay and illustrated atlas style.
