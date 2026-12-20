# Terracana World Builder: product review and improvement roadmap

> **Round 3 (December 2026, master `6e11e49`):** see [round-3/README.md](round-3/README.md) for what shipped since round 2, how the open research PRs change what users see, new proposals 27–31 (release notes, planet vital signs, ocean view, deep-time presets, remembered places) and updated owner decisions.
>
> **Round 2 (December 2026, master `0972cbf`):** see [round-2/README.md](round-2/README.md) for what changed since this review, the status of the 18 proposals below, new proposals 19–26 (civilisations as first-class, chronicle voice and book layout, missing SPEC layers, Phase F stage previews, web responsiveness, onboarding, engine upgrades and saved worlds, World health card) and an updated roadmap.

*December 2026. Reviewed against master `a38a555` (engine 0.13.x). There is no go-to-market plan; the aim is to make the app itself more usable, understandable, polished and appealing.*

**Method:**
- Read the SPEC (§1, §5, §7–§10), the design notes and every UI feature module (`apps/ui/src/features/*`, `components/`, `map/`, `store/`).
- Reviewed about 120 screenshots from recent end-to-end runs (`…/scratchpad/e2e/{walkthrough,chronicle,detail,rivers,bugfix,globe}/`).
- Applied five lenses:

| Lens | File |
|---|---|
| CEO: vision, differentiation, positioning | [ceo.md](ceo.md) |
| Marketing: story, first impression, brand, shareability | [marketing.md](marketing.md) |
| Customer analyst: personas, jobs-to-be-done, pain points | [customer.md](customer.md) |
| Application product manager: IA, discoverability, defaults, accessibility, consistency (44 numbered findings) | [product.md](product.md) |
| Game development producer: loop pacing, feel, scope, engine pipelines | [producer.md](producer.md) |

## Executive summary

**The engine is exceptional and the experience undersells it.**
- Terracana does something no competitor does: Azgaar, Wonderdraft, Inkarnate, Gaea, World Machine and WorldEngine all lack it. It simulates a planet's *causes*: 400 Myr of plate tectonics in about 3.5 s, then climate, rivers, erosion, biomes, people and an in-world chronicle, all deterministic and forkable.
- A Standard world finishes in about 13 s.
- The output, from the satellite globe and detail-eroded valleys to the chronicle prose and the PDF history book, is genuinely impressive.

**But the product doesn't yet *stage* or *protect* that value:**
1. **Trust:** there is no autosave and no close guard. Save lives only in the Library tab, so one closed window loses a world.
2. **First impression:** the app opens on a dark crescent globe with a 7-step, 44-control setup. The hook (presets) is hidden in a dropdown, and the payoff (a finished world) needs vocabulary the user doesn't have yet.
3. **Comprehension:**
   - No layer has a legend.
   - The inspector shows codes ("Soil class 0", "Strahler 0").
   - Timeline glyphs have no legend.
   - Jargon is everywhere: "Phase F", Myr, kyr BP.
4. **Ceremony:**
   - History runs are faster than you can watch.
   - Finishing a world has no reveal moment.
   - There's no photo mode or shareable card.
5. **Destinations:**
   - The 22 export kinds are organised by file format, not by goal (Unity, Unreal, Godot, print, TTRPG).
   - There's no bundle and no saved profile.
   - The sidecar lacks horizontal scale.
6. **Polish bugs that undermine the showpieces:**
   - Near-duplicate region names fill the history book ("Dunmordora" ×15).
   - Debug layers ship to users.
   - The default seed is still `terraforge`.
   - The plate palette is red/green and not colour-blind safe.

**Strategy:** protect the work (autosave) → explain the map (legend, inspector, glossary) → stage the first five minutes (welcome, presets, playback, reveal) → make it portable (export recipes, photo mode) → restructure around the workflow (Create · Explore · Share) → bigger bets (touch-up brushes, atlas style, project home).

## Prioritised roadmap

Impact: **VH** very high · **H** high · **M** medium. Effort: **S** ≤ 3 days · **M** 4–7 days · **L** 2+ weeks (one developer familiar with the codebase).

### Now: quick wins (about 2 weeks total)
| # | Proposal | Impact | Effort | Why now |
|---|---|---|---|---|
| 02 | [Autosave, close guard, crash recovery](proposals/02-autosave.md) | VH | S–M | Prevents the single worst experience: data loss |
| 03 | [Map legend for every layer](proposals/03-map-legend.md) | VH | M | Every analytic layer is unreadable without it |
| 06a | [Export: default output path, human labels, scale in sidecar](proposals/06-export-presets.md) (implementation step 1–2) | H | S | Removes an unexplained disabled button and leaked ids, and makes heightmaps engine-usable |
| 14 | [Chronicle: unique region names, map entry points](proposals/14-chronicle-polish.md) | MH | S–M | The history book is the showpiece; the name collision makes it look machine-made |
| 08 | [Inspector in plain language, Pin, Copy](proposals/08-inspector-plain-language.md) | M | S | Writers' most-used panel; it shows codes today |
| 07 | [Layers: hide debug, on-map switcher, looks](proposals/07-layers-panel.md) | MH | S–M | Keeps the Inspector visible while switching layers; removes debug noise |
| 01a | Defaults from [01](proposals/01-first-run-welcome.md): random seed, lit globe, collapsed empty timeline | H | S | Three one-line changes that improve the first screen |
| 16 | [Terminology, glossary, disabled-state reasons](proposals/16-glossary-and-help.md) | M | S–M | Removes "Phase F", explains Myr and craton; cheap and broad |

### Next: the first five minutes (about 3–4 weeks)
| # | Proposal | Impact | Effort |
|---|---|---|---|
| 01 | [First-run welcome, preset gallery, "Surprise me"](proposals/01-first-run-welcome.md) | VH | M |
| 05 | [History playback, Phase F stage previews and ETA, finish reveal](proposals/05-progress-and-reveal.md) | H | M |
| 09 | [Timeline: legend, filters, clustering, moment finder, bookmarks](proposals/09-timeline-clarity.md) | H | M |
| 04 | [Setup modes (Quick / Guided / Expert), safe presets, review step](proposals/04-setup-modes.md) | H | M |
| 10 | [Keyboard, Ctrl+K palette, undo/redo, UI scale, reduced motion](proposals/10-keyboard-and-command-palette.md) | MH | M |
| 11 | [Colour-vision-safe palettes and preference](proposals/11-colour-blind-palettes.md) | M | S–M |
| 18 | [Photo mode and planet card](proposals/18-photo-mode-share-card.md) | M | S–M |

### Later: larger bets
| # | Proposal | Impact | Effort |
|---|---|---|---|
| 06 | [Export recipes (Unity / Unreal / Godot / Blender / Poster / TTRPG grid / Skybox / GIS), bundles, tiling, re-export](proposals/06-export-presets.md) | H | M–L |
| 17 | [Workflow navigation: Create · Explore · Share, map toolbar, flow status](proposals/17-workflow-navigation.md) | H | M–L |
| 12 | [Project home: library grid, project menu, duplicate/rename/reveal](proposals/12-project-home-library.md) | M | M |
| 13 | [Visual identity: palette, display type, logo mark, top bar, atlas poster style](proposals/13-visual-identity.md) | M | M |
| 15 | [World touch-ups: physical brushes that re-run Phase F](proposals/15-world-touch-ups.md) | H | L |

**Not yet written up as proposals (noted for future cycles):**
- A fork compare view (split map, A/B metrics) for educators.
- Hex/square grid overlays on the live map (export side covered in 06).
- Imperial units.
- Animated wind and ocean-current layers (SPEC §7.2 lists them as unbuilt).
- A web-build first-run download size and loading screen.

## Top 12 at a glance (recommended order)

1. **02 Autosave and close guard:** never lose a world.
2. **03 Legends:** every layer gets a scale or class list, with a hover needle.
3. **01 Welcome and presets:** a lit hero globe, preset cards and "Surprise me" give a finished world in under 30 s (ship the default fixes first).
4. **06 Export recipes:** destination presets, bundles and m/px in the sidecar (start with the path and label fix).
5. **05 Playback and reveal:** watch 400 Myr in 8 s, stage previews in Phase F, a camera glide and a world card.
6. **14 Chronicle polish:** distinct region names and "History ›" from the map.
7. **09 Timeline clarity:** a legend and filters for event markers, clusters, "Find the supercontinent", bookmarks.
8. **04 Setup modes:** Quick intent sliders, Guided with Continents first, Expert with JSON, and preset diffs.
9. **08 Inspector:** a plain-language headline, names instead of codes, Pin and Copy.
10. **07 Layers:** an on-map switcher, looks, debug hidden.
11. **10 and 11 Accessibility:** shortcuts, Ctrl+K, undo, UI scale, focus rings, colour-vision-safe palettes.
12. **17 Workflow navigation:** Create · Explore · Share, with a map toolbar for tools.

## Mock-ups

| File | Shows |
|---|---|
| [proposals/onboarding.svg](proposals/onboarding.svg) | Welcome screen: hero planet, Surprise me, preset cards, recent |
| [proposals/setup-modes.svg](proposals/setup-modes.svg) | Quick mode intent sliders; Guided with Continents first |
| [proposals/legend.svg](proposals/legend.svg) | Continuous and categorical legend cards |
| [proposals/timeline.svg](proposals/timeline.svg) | Timeline with legend chips, clusters, bookmark, axis ranges |
| [proposals/export-presets.svg](proposals/export-presets.svg) | "Export for…" grid, the Unity form, sidecar and import notes |
| [proposals/home.svg](proposals/home.svg) | Project menu and library grid |
| [proposals/workflow-nav.svg](proposals/workflow-nav.svg) | Explore workspace: map toolbar, layer switcher, inspector, chronicle, collapsed timeline |

ASCII wireframes are inline in every proposal.

## Conventions for implementers
- Each proposal lists problem, proposal, mock-up, implementation steps (with actual files), acceptance criteria and effort.
- **Determinism is sacred.** Any engine-side change (legend data, name uniqueness, palettes, touch-ups) must keep default outputs byte-identical, or bump the engine version and update the SPEC changelog and goldens deliberately.
- E2E automation uses `window.__terraforge` and `setTab`. Proposals 13 and 17 keep compatibility aliases.
- Update `docs/SPEC.md` §7–§9 as each proposal lands, so the spec keeps describing the product.
