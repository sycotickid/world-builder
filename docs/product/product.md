# Application product manager review

Scope: information architecture, discoverability, defaults, error and empty states, performance perception, accessibility and consistency. Findings carry an ID (P#), evidence and a proposal link. Severity: **S1** blocks or loses work, **S2** major friction, **S3** polish.

## Information architecture

The left panel has six tabs in a 3×2 grid: Setup, Layers, Inspector, Labels, Export, Library (`components/LeftPanel.tsx`). The top bar holds Chronicle and Timeline toggles. The timeline docks at the bottom and the Chronicle on the right.

| # | Finding | Sev | Evidence | Proposal |
|---|---|---|---|---|
| P1 | **No autosave, no close guard.** Save exists only in the Library tab. Closing the window drops unsaved projects, branches, finished worlds and annotations' project association | S1 | `LibraryPanel.tsx:31`; no `onCloseRequested`/`beforeunload` in `apps/` | [02](proposals/02-autosave.md) |
| P2 | Tabs mix three kinds of thing: a *stage* (Setup), *tools* (Inspector, Labels: search, measure, annotate) and *outputs* (Export, Library). "Labels" also contains Search and Measure, which nobody would look for under "Labels" | S2 | `LeftPanel.tsx`, `LabelsPanel.tsx:199-235` | [17](proposals/17-workflow-navigation.md) |
| P3 | The project lifecycle (new, open, save, save as, recent) has no top-level home. "New project" doesn't exist as an action; you edit Setup and press "Create & run history" | S2 | `SetupPanel.tsx` footer | [12](proposals/12-project-home-library.md) |
| P4 | The Chronicle toggle is disabled with no reason unless the world is finished *and* has eras. The tooltip says "Historical eras of this world" | S3 | `TopBar.tsx` `hasChronicle` | [17](proposals/17-workflow-navigation.md) |
| P5 | The timeline takes about 30% of the height even before any history exists ("No history yet") | S3 | `walkthrough/01-launch.png` | [01](proposals/01-first-run-welcome.md) |

## Setup flow

| # | Finding | Sev | Evidence | Proposal |
|---|---|---|---|---|
| P6 | **Too many knobs up front:** 7 steps and about 44 controls (`grep -c` of `<Num\|<Toggle\|<select\|<Segmented` in `sections.tsx`), plus Advanced drawers. The SPEC's own rule says "a few high-level controls" (§5 "Config UX rule") | S2 | `features/setup/sections.tsx` | [04](proposals/04-setup-modes.md) |
| P7 | The stepper order (Planet, Atmosphere, Continents, Timeline, Climate, People, Quality) puts the most engaging, visual step (Continents) third. SPEC §9.1 lists no Timeline step, so code and spec disagree | S3 | `SetupPanel.tsx` `STEPS` | [04](proposals/04-setup-modes.md) |
| P8 | Choosing a preset silently replaces all settings, including placed seeds. There is no confirm and no undo | S2 | `SetupPanel.tsx` preset `onChange` → `replaceConfig` | [04](proposals/04-setup-modes.md), [10](proposals/10-keyboard-and-command-palette.md) (undo) |
| P9 | No undo/redo anywhere: seed drags, deletions, label edits | S2 | `grep -ri undo apps/ui/src` → none | [10](proposals/10-keyboard-and-command-palette.md) |
| P10 | The default seed `terraforge` makes every first world the same, so the "it's random" magic is lost | S3 | `config.ts:115` | [01](proposals/01-first-run-welcome.md) |
| P11 | The "Preview plates" vs "Create & run history" difference is unclear. Preview is the safer first click but secondary | S3 | `SetupPanel.tsx` footer | [04](proposals/04-setup-modes.md) |

## Map UX: layers, legend, labels

| # | Finding | Sev | Evidence | Proposal |
|---|---|---|---|---|
| P12 | **No legend for any layer.** Temperature, precipitation, Köppen, biomes, soils, NPP, aridity, population, crust age and steps all show without a scale. Ramps live only in Rust (`crates/worldcore/src/palette.rs`) | S2 | `grep -i legend apps/ui/src` → none | [03](proposals/03-map-legend.md) |
| P13 | Debug layers ("DEM (land, Terrarium)", "DEM (with bathymetry)", "Test pattern") are shown to all users | S3 | `walkthrough/13-finished.png`; `lib/layers.ts` | [07](proposals/07-layers-panel.md) |
| P14 | The Layers panel is a long scroll: base layer chips, overlay raster `<select>`, relief, sun, vectors, contours, re-generate. A base layer and an overlay use two different control types for the same list | S3 | `LayersPanel.tsx` | [07](proposals/07-layers-panel.md) |
| P15 | Unavailable layers (e.g. Regions at low detail) are greyed with the reason only in a tooltip | S3 | `LayersPanel.tsx:38` | [07](proposals/07-layers-panel.md) |
| P16 | There is no on-map quick switcher. Changing layer means opening the Layers tab, which hides the Inspector | S2 | `LeftPanel.tsx` (single tab body) | [07](proposals/07-layers-panel.md) |

## Inspector

| # | Finding | Sev | Evidence | Proposal |
|---|---|---|---|---|
| P17 | Raw internals shown as facts: "Cell #110897", "Plate #24", "Soil class 0", "Strahler 0", "Discharge 0.0 m³/s" | S3 | `InspectorPanel.tsx:37,45,85,100`; `walkthrough/16-inspector-landform.png` | [08](proposals/08-inspector-plain-language.md) |
| P18 | Köppen shows the code "BSk" with no name. The biome "Lake" with NPP 0 reads like an error | S3 | same | [08](proposals/08-inspector-plain-language.md) |
| P19 | No summary sentence ("Cold semi-arid steppe at 1,532 m, 6 °C mean, dry winters") and no "copy as note" or "pin this place" | S3 | same | [08](proposals/08-inspector-plain-language.md) |

## Timeline

| # | Finding | Sev | Evidence | Proposal |
|---|---|---|---|---|
| P20 | Event markers are coloured glyphs (◉ ✳ ❄ ⋀ ✕ ↻ ⌄) whose meaning is only in an SVG `<title>` hover. There is no legend or filter, and dense clusters overlap ("✕✕⋀") | S2 | `TimelinePanel.tsx:29-37, 274-290`; `walkthrough/13-finished.png` | [09](proposals/09-timeline-clarity.md) |
| P21 | Action buttons (Resume, Finish world here, Continue, 100 Myr, Fork…, Export frame) all sit in one row. "Finish world here" is red (primary) while disabled during a run | S3 | `walkthrough/06-history-running.png` | [09](proposals/09-timeline-clarity.md) |
| P22 | The metric sparklines (Land, Continents, Largest share, CO₂, Temperature) have no y-scale. CO₂ and Temperature are flat lines unless CO₂ evolution is on | S3 | same | [09](proposals/09-timeline-clarity.md) |

## Exports

| # | Finding | Sev | Evidence | Proposal |
|---|---|---|---|---|
| P23 | 22 kinds in one dropdown, organised by file type, not by goal | S2 | `features/export/kinds.ts` | [06](proposals/06-export-presets.md) |
| P24 | The Export button is disabled until a path is chosen, with no hint. The output field shows the placeholder "file.svg" | S2 | `ExportPanel.tsx:242`; `bugfix/06-export-poster-defaults.png` | [06](proposals/06-export-presets.md) |
| P25 | Internal ids leak into labels: Layer "satellite", vector toggles "contours:500" | S3 | `bugfix/06-export-poster-defaults.png` | [06](proposals/06-export-presets.md) |
| P26 | The sidecar has vertical encoding but no horizontal scale (m/px) or engine import hints | S3 | `e2e/out/height.json` | [06](proposals/06-export-presets.md) |
| P27 | No export history or "re-export with same settings" | S3 | – | [06](proposals/06-export-presets.md) |

## Library and saving

| # | Finding | Sev | Evidence | Proposal |
|---|---|---|---|---|
| P28 | The library is a list in the left panel. It shows a full AppData path, and the thumbnail is about 70 px | S3 | `bugfix/01-reopened-library.png` | [12](proposals/12-project-home-library.md) |
| P29 | Jargon: "saved, rebuilt on open", a "Rebuild" button, "Copy recipe", "Open from recipe…" | S3 | same | [12](proposals/12-project-home-library.md), [16](proposals/16-glossary-and-help.md) |
| P30 | No duplicate, rename, search, sort or "show in folder" | S3 | `LibraryPanel.tsx` | [12](proposals/12-project-home-library.md) |

## Chronicle

| # | Finding | Sev | Evidence | Proposal |
|---|---|---|---|---|
| P31 | **Name collisions:** one civilization's regions are named Dunmordora/Dunmorora about 15 times in the history-book contents | S2 | `chronicle/extreme-pdf-p-002.png` | [14](proposals/14-chronicle-polish.md) |
| P32 | The chronicle is reachable only from the top bar. Clicking a settlement on the map doesn't offer "read its history" | S3 | `TopBar.tsx`; `ChroniclePanel.tsx` | [14](proposals/14-chronicle-polish.md) |
| P33 | Era ribbon ticks are dense and unlabeled. "Snapshot / Heat map / Follow text" checkboxes are terse | S3 | `chronicle/extreme-03-era-snapshot.png` | [14](proposals/14-chronicle-polish.md) |

## Terminology and help

| # | Finding | Sev | Evidence | Proposal |
|---|---|---|---|---|
| P34 | Jargon without a glossary: Myr, kyr BP, R⊕, Phase F (shown in a button title), NPP, Köppen, Strahler, craton, isostasy, fork/branch, "Finished world", "History frame" | S2 | `TimelinePanel.tsx:195` title; chips in `TopBar.tsx` | [16](proposals/16-glossary-and-help.md) |
| P35 | `?` tips exist on most setup fields (good) but not on layers, inspector rows or timeline metrics | S3 | `controls.tsx` `Tip` | [16](proposals/16-glossary-and-help.md) |

## Accessibility

| # | Finding | Sev | Evidence | Proposal |
|---|---|---|---|---|
| P36 | Keyboard: only Esc, Enter and Delete are bound (`map/interactions.ts:127-141`). There is no tab cycling shortcut, no layer hotkeys, no timeline scrub keys and no command palette. The tablist has `role="tab"` but no arrow-key handling | S2 | `LeftPanel.tsx`, `interactions.ts` | [10](proposals/10-keyboard-and-command-palette.md) |
| P37 | Only 9 `aria-*` attributes across all TSX. Icon buttons ("🎲", "▾", "›", "×") rely on `title`. The timeline SVG and era ribbon are mouse-only | S2 | `grep -c aria-` | [10](proposals/10-keyboard-and-command-palette.md) |
| P38 | Colour: plate and categorical palettes put saturated red next to green (`walkthrough/03-atmosphere.png`). Temperature and precipitation ramps were not checked for CVD. Markers are told apart by colour plus glyph (OK) | S2 | `crates/worldcore/src/palette.rs` | [11](proposals/11-colour-blind-palettes.md) |
| P39 | 13 px base font with no UI scale setting. Hard on high-DPI laptops and projectors | S3 | `styles.css:4` | [10](proposals/10-keyboard-and-command-palette.md) |
| P40 | No reduced-motion handling, though fly-to and migration animations are planned | S3 | `chronicleSync.tsx` | [10](proposals/10-keyboard-and-command-palette.md) |

## Performance perception

The engine is fast (Standard finish about 13 s, SPEC §10). Perception is mostly about *feedback*, not speed.

| # | Finding | Sev | Evidence | Proposal |
|---|---|---|---|---|
| P41 | Phase F has a stage checklist (good, `PhaseFProgress.tsx`) but **no stage previews** (SPEC §9.3 promises them) and no ETA. At High/Ultra Phase F takes up to about 5 min (SPEC §10) | S2 | `PhaseFProgress.tsx` | [05](proposals/05-progress-and-reveal.md) |
| P42 | During Phase H, the globe may keep showing the plate preview, or a dark globe with coastlines only, instead of animating the plates | S2 | `walkthrough/06-history-running.png`, `globe/progress.png` | [05](proposals/05-progress-and-reveal.md) |
| P43 | Detail-erosion tiles fill in asynchronously with no "refining terrain…" indicator, so users may think the blurry tile is final | S3 | SPEC §7.4; `detailStatus` | [05](proposals/05-progress-and-reveal.md) |
| P44 | Engine details in the top bar ("engine 0.13.1 · native · 24 threads") take the place of meaningful status | S3 | `TopBar.tsx` | [13](proposals/13-visual-identity.md) |

## Consistency

- Button casing and verbs vary: "Create & run history", "Finish world here", "Export frame", "Copy recipe", "Open from recipe…". Adopt a verb-first sentence-case rule and one name per concept ("Finish world" everywhere, not "Phase F").
- Units: Myr in the timeline, "kyr BP" in spawns, "years ago" in the chronicle. Prefer human phrasing in UI ("150 million years ago"), with compact units in dense places.
- Spelling: "Colour map" (UK) in exports vs "color" in the SPEC. Pick UK, since the UI is mostly UK.

## Defaults worth changing now (quick wins)

1. Seed defaults to `randomSeed()` on a fresh launch (keep `terraforge` for tests).
2. Hide the timeline until a project exists, or collapse it to a 36 px strip.
3. Default the globe light to a 3/4-lit day side on launch (camera faces the subsolar point).
4. Hide the Debug layer group unless `?debug` or a dev build.
5. Fill the Export output path with `<Documents>/Terracana/<project>/<kind>.<ext>`, so the button is enabled immediately.
6. Rename Labels to Tools, or move Search and Measure to a map toolbar.
