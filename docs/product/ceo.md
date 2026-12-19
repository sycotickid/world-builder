# CEO review: vision, differentiation, positioning

*Product review, Dec 2026, against engine 0.13.x / UI on master (`a38a555`). Screenshot paths are relative to the e2e scratchpad, `…/scratchpad/e2e/`. They are QA runs from engine 0.4–0.13, so some of them are older than the current build.*

## The one-line thesis

> **Terracana is the only world generator where geography has a *cause*.** You plant the continents, it runs 400 million years of plate tectonics, and you get a planet whose mountains, rain shadows, rivers, deserts, people and history all follow from that past. You can then rewind it, fork it, and take it into your book, your table or your engine.

No competitor has all three of these together:

1. **Process, not paint.** Climate, hydrology, erosion, biomes and population come from simulated causes (SPEC §1 goal 1).
2. **A navigable deep past.** The timeline lets you scrub, finish the world at any moment, continue or fork (SPEC §6.3). This is unique in the category.
3. **One planet, every output.** The same world gives a globe explorer, 16-bit heightmaps, splat maps, posters, vectors and a printable history book.

## Competitive landscape

| Tool | What people love | Where Terracana wins | Where Terracana loses today |
|---|---|---|---|
| **Azgaar's Fantasy Map Generator** | Instant, free, browser; deep political/culture/religion layers; huge community; editing everything | Physically grounded terrain and climate; a real globe; 16-bit heightmaps and engine exports; a deep-time history | Azgaar gives you a usable map in 2 seconds with no setup. Its editing tools (draw a coastline, move a border) are mature. Its political layer is richer, but the user replaces cultures anyway (memory note) |
| **Wonderdraft / Inkarnate** | Beautiful hand-drawn, "fantasy cartography" look; full artistic control | Generation from causes, real scale, data layers | No illustrated or parchment style. Posters look like GIS output, not fantasy-book maps (`bugfix/08-poster-labels-settlements-hillshade.png`) |
| **Gaea / World Machine** | Node-based terrain authoring at 1 m–10 km scale; erosion that looks gorgeous; mature engine pipelines | Planet-scale context, climate and biomes that are *consistent* with the terrain; history | Local-scale realism and the export pipelines artists expect (tiling, mask stacks, per-engine presets) |
| **WorldEngine / Tectonics.js / PlaTec** | Scientific plate simulation | A real explorer, a UI, labels, exports and population on top of the simulation | None of note. Terracana already supersedes these |
| **Worldographer / Hexographer** | Hex maps for TTRPGs at multiple scales | Realistic geography | No hex output and no "campaign map at 6-mile hexes" export |

**Position:** *"The planet simulator for people who care why the map looks the way it does."* It sits between Azgaar (fast, fantasy, political) and Gaea (artist terrain). It owns the "believable whole planet + deep history" space.

## Strategic findings

### C1. The core loop is excellent but invisible
Phase H for 400 Myr takes **3.5 s** and a Standard finish takes about **13 s** (SPEC §10). That is far ahead of what users expect from a "simulation", but nothing in the product celebrates it. The first screen shows a night-side crescent of a black globe (`walkthrough/01-launch.png`) and a 7-step settings stepper. The fastest path to a wow moment (pick a preset, run, finish) needs about 6 clicks, and the user has to know to make them.
**Proposal:** a first-run "Make a planet" welcome that delivers a finished, lit, labelled world in under 30 seconds ([proposals/01-first-run-welcome.md](proposals/01-first-run-welcome.md)).

### C2. Deep time is the moat, so make it the hero
Fork, continue and "finish here" are powerful but sit behind small grey buttons in the timeline strip (`walkthrough/13-finished.png`). Event glyphs (✕ ↻ ∧ ✲) carry no legend. Users will not find "rewind the planet 150 Myr and see Pangaea" unless they are shown it.
**Proposal:** a timeline with a legend, named moments and a "Pangaea finder" ([proposals/09-timeline-clarity.md](proposals/09-timeline-clarity.md)).

### C3. The product has two audiences with opposite needs
Science hobbyists want every knob (density, eccentricity, CH₄, mantle heat). Writers and GMs want "give me an interesting continent with a desert and a mountain range". Today both share one expert-shaped panel (44 editors in `features/setup/sections.tsx`).
**Proposal:** Quick / Guided / Expert setup modes over the same config ([proposals/04-setup-modes.md](proposals/04-setup-modes.md)).

### C4. Trust is lost on the first crash or close
The app has no autosave and no close guard: `grep onCloseRequested` finds nothing, and Save sits only in the Library tab (`LibraryPanel.tsx:31`). A writer who loses a world they named and annotated will not come back.
**Proposal:** autosave with an unsaved-changes guard ([proposals/02-autosave.md](proposals/02-autosave.md)). **This is the top priority for retention.**

### C5. Brand debt
- The default seed is still `terraforge` (`packages/engine-api/src/config.ts:115`).
- The IndexedDB name is `terraforge` and the automation handle is `__terraforge`.
- The SPEC calls the file `.world` (§8), but the library opens `.terracana`/`.terraforge`.
- The top bar gives prime space to `engine 0.13.1 · native · 24 threads`.

The name "Terracana" is good: evocative, and it suggests "earth" + "arcana". It deserves a consistent identity ([proposals/13-visual-identity.md](proposals/13-visual-identity.md)).

### C6. Exports are deep but aimed at nobody in particular
The app has 22 export kinds in one dropdown (`features/export/kinds.ts`). A Unity developer has to know R16, 2ⁿ+1 sizes, little-endian and splat maps. A GM wants "a printable A3 map of this region with labels".
**Proposal:** export recipes per destination ([proposals/06-export-presets.md](proposals/06-export-presets.md)).

## Where to invest (CEO view)

1. **Retention and trust:** autosave and a close guard.
2. **First 60 seconds:** a welcome screen, a lit hero globe and a preset gallery.
3. **Comprehension:** legends, plain-language inspector, glossary.
4. **Make the moat visible:** timeline clarity and named moments.
5. **Destination exports:** engine and print recipes.
6. **Identity:** a consistent brand, an illustrated poster style and a shareable "planet card".

## What NOT to do

- **Don't chase Azgaar's political simulation.** The user replaces cultures with their own (memory note). Invest in *replaceability* (already started: replaceable civilizations, §7.5), not in more culture generation.
- **Don't build node-graph terrain authoring.** That is Gaea's game. Instead, offer *targeted* post-edits on the finished world, such as "raise this range" or "carve a strait" ([proposals/15-world-touch-ups.md](proposals/15-world-touch-ups.md)), so users are not forced to re-roll for one wrong coastline.
- **Don't add accounts or cloud.** Local-first is a feature (SPEC §1.5).
