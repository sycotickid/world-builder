# Customer analyst review: personas, jobs-to-be-done, pain points

## Personas

### P1. Mara, novelist and worldbuilder
- **Context:** writing a fantasy trilogy. She needs a believable continent, plausible climates for her cities, travel distances and a history to mine. She is not technical and replaces generated cultures with her own (owner's stated use).
- **Jobs-to-be-done:**
  - "Give me a continent shape I can fall in love with, then let me *keep* it."
  - "Tell me what the weather is like in my capital in winter."
  - "How long does it take to ride from A to B?"
  - "Give me deep history I can rename and annotate."
  - "Print a map for my wall and the book's endpaper."
- **What she loves today:** the chronicle prose and rename/annotate (`chronicle/extreme-09-civilization-edit.png`), the climograph in the inspector (`walkthrough/16-inspector-landform.png`), the measure tool (`LabelsPanel.tsx` "Measure").
- **What she'd hate:**
  - Losing her world because she never clicked *Library → Save* (no autosave; see product.md P1).
  - Jargon such as "Myr", "kyr BP", "R⊕", "Strahler 0", "Soil class 0", "NPP".
  - Re-rolling a whole planet because one coastline is wrong.
  - 44 setup controls before seeing anything.
  - Posters that look like a GIS printout.
- **Success signal:** she names three places within 10 minutes and exports a poster.

### P2. Dev, TTRPG game master
- **Context:** runs a weekly sandbox campaign. Needs regional maps at "session scale" (100–500 km), settlement names, travel routes and hex or square grids. Prepares on a laptop, sometimes the night before.
- **Jobs-to-be-done:**
  - "Zoom into a region and print it with a hex overlay."
  - "Know what biome the party is walking through."
  - "Find ruins and old roads for adventure hooks."
  - "Hand players a clean, spoiler-free map."
- **What he loves:** ruins and routes in the era snapshot (`chronicle/extreme-03-era-snapshot.png`), "Crop to current map view" in export (`bugfix/06-export-poster-defaults.png`).
- **What he'd hate:**
  - No hex/square grid overlay or export.
  - No "player map" that hides chosen labels or layers.
  - Fiddly export: the Export button stays disabled until a path is picked, with no hint why (`ExportPanel.tsx`, `bugfix/06…png`).
  - Ruins and settlements are buried behind layer toggles with no legend.
- **Success signal:** a printable regional map with a grid in under 5 minutes.

### P3. Kai, indie game developer (Unity/Godot/Unreal)
- **Context:** building an open-world or strategy game and needs terrain and masks at a known scale, repeatably.
- **Jobs-to-be-done:**
  - "Export a 4097² R16 tile set plus splat masks for a 200 km region, with known metres per unit."
  - "Re-export after tweaks without re-configuring."
  - "Get the planet as a cube map for a space view."
- **What he loves:**
  - R16/R32/GeoTIFF exports; the 2ⁿ+1 sizes and the note "use 2ⁿ+1 sizes for Unity/Unreal" (`kinds.ts:23`)
  - the JSON sidecar (`e2e/out/height.json`)
  - splat maps, normal maps, the cube map
  - deterministic recipes.
- **What he'd hate:**
  - Having to know which of 22 kinds and 14 resolutions to combine.
  - No horizontal scale (metres per pixel) or Unity/Unreal "terrain size" in the sidecar.
  - No multi-tile export with overlap for large landscapes.
  - No saved export profiles. Re-entering everything after a re-generate.
  - No batch export (height + splat + normal in one go).
- **Success signal:** terrain imported into the engine at the right scale on the first try.

### P4. Ana, educator and science hobbyist
- **Context:** teaches Earth science or simply loves planets. Wants to show cause and effect: "what if Earth had no tilt?", "why are deserts at 30°?".
- **Jobs-to-be-done:**
  - "Change one parameter and compare two worlds side by side."
  - "Explain this layer to a class."
  - "Show the history as an animation."
- **What she loves:** the physical tooltips (every `Num` in `sections.tsx` has a `tip`), Köppen, insolation, the real sun position and terminator, fork, the history animation export.
- **What she'd hate:**
  - **No legends.** A temperature map without a scale is useless in a classroom (`grep -i legend apps/ui/src` finds nothing).
  - No side-by-side or A/B comparison of forks.
  - Red/green palettes that a colour-blind student can't read.
  - Small 13 px UI on a projector.
- **Success signal:** a two-world comparison and a labelled screenshot inside one lesson.

## Jobs-to-be-done matrix (how well we serve each today)

| Job | Mara | Dev | Kai | Ana | Today |
|---|---|---|---|---|---|
| Get an appealing world fast | ●●● | ●●● | ●● | ●● | ◐ needs knowledge of the preset/run/finish path |
| Keep and iterate on a world safely | ●●● | ●● | ●●● | ● | ○ manual save only, no close guard |
| Understand what a layer means | ●● | ●● | ● | ●●● | ○ no legends |
| Fix a small part without re-rolling | ●●● | ●● | ●● | ● | ○ not possible (re-run from stage only) |
| Regional printable map | ●●● | ●●● | ● | ●● | ◐ poster export exists; no grid, style or print sizes |
| Engine-ready terrain | – | ● | ●●● | – | ◐ formats exist; no presets, scale or tiling |
| Deep history to mine | ●●● | ●● | ● | ●● | ●● chronicle is strong; name collisions hurt |
| Compare what-ifs | ● | ● | ● | ●●● | ◐ forks exist; no compare view |

(●●● = critical for the persona; ○ = unmet, ◐ = partly met, ●● = well met)

## Top pain points by severity

1. **Data loss risk:** no autosave or close guard (all personas).
2. **No legends:** every analytic layer is uninterpretable without prior knowledge.
3. **Cognitive load at setup:** 7 steps and 44 editors before the first result.
4. **Jargon:** "Myr", "kyr BP", "Phase F", "Strahler", "class 0", "Finish world here".
5. **Export guesswork:** no destination recipes, an unexplained disabled button, internal ids in labels ("satellite", "contours:500").
6. **No local edits:** one bad coastline means a full re-roll or fork.
7. **No grid overlay** for TTRPG use.
8. **No compare view** for forks.

## What users would say (synthesised quotes)

- *"It made the most realistic continent I've ever seen, and then I closed the window and it was gone."*
- *"What do the little X's and arrows on the timeline mean?"*
- *"The temperature map is pretty, but is purple hot or cold?"*
- *"I just wanted a Unity heightmap. Why are there fourteen resolutions?"*
- *"The history book is amazing, but why does every chapter have the same name?"*
