# Product review, round 2 (December 2026)

*Reviewed against master `0972cbf` (engine 0.13.1, SPEC v0.4.6), plus the in-flight branches listed in `docs/handoff/README.md`. Round 1 reviewed `a38a555`; see [../README.md](../README.md). Docs only: nothing here is implemented yet.*

**Method:** read the handoff, the round-1 review and proposals, SPEC §5–§9, the in-flight branches' handoff notes, and the current `apps/ui` code (every feature module, `lib/`, `map/`), the chronicle and book code in `worldcore`/`worldexport`, and the project store in `worldhost`. No app runs or screenshots this round (six engine agents were compiling); findings cite code.

| Lens | File |
|---|---|
| CEO: what changed in the bet, what's at risk | [ceo.md](ceo.md) |
| Marketing: the story the new features make possible | [marketing.md](marketing.md) |
| Customer analyst: personas revisited, the owner as the primary customer | [customer.md](customer.md) |
| Application PM: new findings R2-P1…R2-P20 | [product.md](product.md) |
| Game producer: pipeline, pacing, version churn | [producer.md](producer.md) |

## Executive summary

**Since round 1 the engine and the showpiece got much better; the frame around them did not move.**

Shipped since `a38a555`:
- **Chronicle polish** (`cb19a35`): natural, never-numbered names with look-alike rejection; era and chapter summaries in prose; "Appendix: The Annals"; backdrop told as prose; rank-equalised heat map; faster book. Round 1's worst showpiece bug ("Dunmordora" ×15) is fixed.
- **UI audit fixes** (`3e135b4`): world-switch and scrub races, workspace reset, accessibility (labelled controls, keyboard timeline, modal focus), lazy-loaded panels and engine entry points, persisted UI prefs, an in-app confirm dialog, the first UI test suite (`pnpm test:ui`).
- **Ultra performance pass** (`1a9cc2e`): faster hydrology, landforms, mesh and vectors, bit-identical.
- Earlier in the same stretch and now part of the baseline: climate 0.13.1 (ocean heat transport, upwelling), simulated volcanism, the detail-erosion cascade with rivers that follow carved valleys.

In flight (not on master): continent coherence over billions of years (0.14.0), engine audit fixes (0.14.1), host/CI audit fixes, the R7 Earth-likeness scorecard (merging), and draft research PRs R12 climate biases, R13 carbon cycle + planet age, R14 rivers-first detail.

**What has not changed:** of round 1's 18 proposals, one is largely done (14), four have partial progress from the audit, and thirteen have not started. The top three round-1 risks are all still open: no autosave or close guard, no legends, and a cold first run (fixed seed `terraforge`, seven-step setup).

**New this round:**
1. **A silent data-change risk.** Projects are recipes replayed by the current engine, and the stored `engineVersion` is never checked. The 0.14.0/0.14.1/0.15.x merges will quietly turn saved worlds into different planets and detach chronicle renames, notes and pins. This is now the single biggest trust risk ([25](../proposals/25-engine-upgrades-and-saved-worlds.md)).
2. **Civilisations need a home.** The engine supports replacement (rename, names, style, note, merge), but only through a per-entry editor inside the chronicle text. The owner, the primary user, wants to replace every civilisation; that should be a roster, homelands in Setup and reusable people packs ([19](../proposals/19-civilisations-first-class.md)).
3. **Spec parity.** Wind and current layers, slope, watersheds and Phase F stage previews are in the SPEC but not the app ([21](../proposals/21-spec-layers-wind-slope-watersheds.md), [22](../proposals/22-phase-f-stage-previews.md)).
4. **Chronicle voice and book layout:** present-tense event templates inside past-tense prose; region chapters that each force a new page and a full-width map, leaving half-empty pages ([20](../proposals/20-chronicle-voice-and-book-layout.md)).
5. **Web responsiveness:** detail patches solve on the single engine worker and freeze tiles and the inspector for seconds ([23](../proposals/23-web-responsiveness.md)).
6. **Onboarding:** a one-click first world and a five-step tour that teaches the two-phase model by doing ([24](../proposals/24-onboarding-first-world.md)).
7. **Show the realism:** a World health card built on the R7 scorecard ([26](../proposals/26-world-health-card.md)).

## Status of round-1 proposals

Legend: ✅ done · 🟡 partial · ⬜ not started. "Evidence" cites current master.

| # | Proposal | Status | Evidence / what's left |
|---|---|---|---|
| 01 | First-run welcome, presets, Surprise me | ⬜ | Seed still `terraforge` (`config.ts:115`); app opens on Setup. Loading shell now paints before the engine loads (UI-16), a small step. Folded into [24](../proposals/24-onboarding-first-world.md). |
| 02 | Autosave, close guard, recovery | 🟡 (minimal) | Only annotation saves flush on unload (`workspace.ts`, UI-02). No project autosave, no close guard. Still the top S1. Extend with [25](../proposals/25-engine-upgrades-and-saved-worlds.md). |
| 03 | Map legend for every layer | ⬜ | No legend component. New layers in [21](../proposals/21-spec-layers-wind-slope-watersheds.md) depend on it. |
| 04 | Setup modes, safe presets | ⬜ | Preset still replaces config silently; an in-app confirm dialog now exists (UI-28) and can guard it. |
| 05 | Playback, stage previews, reveal | ⬜ | `PhaseFProgress.tsx` is a checklist. Stage previews re-specified concretely in [22](../proposals/22-phase-f-stage-previews.md). |
| 06 | Export recipes | ⬜ | Bug fixes only (history exports register their frame, UI-11). |
| 07 | Layers: hide debug, switcher, looks | ⬜ | "Debug" group still in `lib/layers.ts:69`. Narrow selectors improved perf only. |
| 08 | Inspector in plain language | ⬜ | Still "Strahler n", "Soil class n" (`InspectorPanel.tsx:85,100`). |
| 09 | Timeline clarity | 🟡 | Keyboard-scrubbable timeline, accessible pins/markers/lanes (UI-15). Legend, filters, clusters, bookmarks still open. |
| 10 | Keyboard, Ctrl+K, undo, UI scale | 🟡 | Labelled controls, modal focus, scoped map shortcuts, persisted UI prefs (`lib/prefs.ts`). No palette, no undo, no UI scale. |
| 11 | Colour-vision-safe palettes | ⬜ | Unchanged. Now also needed for civilisation colours ([19](../proposals/19-civilisations-first-class.md)). |
| 12 | Project home / library grid | ⬜ | Library delete now confirms in-app; otherwise unchanged. |
| 13 | Visual identity | ⬜ | — |
| 14 | Chronicle polish | ✅ mostly | Names never numbered, look-alikes rejected, summaries, Annals appendix, ribbon perf. Left: "History ›" entry points from map/inspector, the disabled-button reason, ribbon tick legend. New issues in [20](../proposals/20-chronicle-voice-and-book-layout.md). |
| 15 | World touch-ups | ⬜ | Larger bet; unchanged. |
| 16 | Glossary, disabled-state reasons | ⬜ | Chronicle button tooltip still "Historical eras of this world" (`TopBar.tsx:56`). |
| 17 | Workflow navigation | ⬜ | Six-tab left panel unchanged. |
| 18 | Photo mode, planet card | ⬜ | Planet card gains a World health section ([26](../proposals/26-world-health-card.md)). |

**Reading:** the audit cycle fixed correctness and accessibility (worth it; the races were real), but no round-1 *experience* proposal has been implemented, because the owner hasn't yet requested implementation. The recommendation below is to green-light a small "Now" batch.

## New proposals (round 2)

| # | Proposal | Impact | Effort | Mock-up |
|---|---|---|---|---|
| 19 | [Civilisations as first-class, user-replaceable](../proposals/19-civilisations-first-class.md) | VH | M–L | [civilisations.svg](../proposals/civilisations.svg) |
| 20 | [Chronicle voice and history-book layout](../proposals/20-chronicle-voice-and-book-layout.md) | H | S–M | ASCII |
| 21 | [Missing SPEC layers: wind/currents, slope, watersheds, boundaries](../proposals/21-spec-layers-wind-slope-watersheds.md) | H | M | ASCII |
| 22 | [Phase F stage previews](../proposals/22-phase-f-stage-previews.md) | H | M | [stage-previews.svg](../proposals/stage-previews.svg) |
| 23 | [Web responsiveness: detail worker](../proposals/23-web-responsiveness.md) | H (web) | M | ASCII |
| 24 | [Onboarding: first world in 60 s, guided tour](../proposals/24-onboarding-first-world.md) | VH | M | ASCII |
| 25 | [Engine upgrades must not silently change saved worlds](../proposals/25-engine-upgrades-and-saved-worlds.md) | VH | S → M–L | ASCII |
| 26 | [World health card (R7 in the app)](../proposals/26-world-health-card.md) | MH | S–M | [world-health.svg](../proposals/world-health.svg) |

## Prioritised roadmap (round 2)

Impact/effort as in round 1 (S ≤ 3 days, M 4–7 days, L 2+ weeks).

### Now (about 2–3 weeks): protect the work, fix the showpiece
| Order | Item | Why now |
|---|---|---|
| 1 | **25 stage 1:** engine-version check on open, "open a copy", unresolved-edit list | 0.14.0 is about to merge; without this, the owner's saved worlds change silently |
| 2 | **02:** autosave, close guard, crash recovery | Still the worst possible experience (S1) |
| 3 | **19 slices 1–3:** Peoples roster, style samples, civilisation colours | The owner's stated use; the engine is ready, only UI and display data are needed |
| 4 | **20:** past-tense voice, book page flow | The book is the showpiece; both fixes are small and contained |
| 5 | **24 step 0 + 01a:** random seed, collapsed empty timeline, lit globe | One-line defaults with outsized first-impression value |
| 6 | **03 + 07:** legends; hide debug layers | Every layer, including the new ones, needs a legend |
| 7 | **08 + 16:** inspector plain language; disabled reasons; glossary | Cheap, broad comprehension wins |

### Next (about 4–6 weeks): the first five minutes and spec parity
| Order | Item |
|---|---|
| 8 | **24:** one-click first world + guided tour (needs 22 for the payoff) |
| 9 | **22:** Phase F stage previews + finish reveal |
| 10 | **19 slices 4–6:** homelands in Setup, people packs, replace-all wizard |
| 11 | **21:** wind/currents, slope, watersheds, boundaries |
| 12 | **23:** web detail worker + IndexedDB cache (before any public web link) |
| 13 | **26:** World health card (after R7 merges) |
| 14 | **09, 04, 10, 11:** timeline clarity, setup modes, palette/undo, colour-safe palettes |

### Later: larger bets
- **25 stages 2–3:** finished-world snapshots, geo-anchored edits.
- **06** export recipes, **17** workflow navigation, **12** project home, **13** identity, **18** photo mode, **15** touch-up brushes.
- **19 slice 7:** split a civilisation.
- Deep-time presets once R13/R17 (carbon cycle, planet age) and the continent fix are both on master: "Young Earth (1 Gyr)", "Old world (4 Gyr)", "Hothouse (high CO₂)" — each presented with the World health card over time.

## Top 5 recommendations
1. **Land the engine-version warning (25, stage 1) before or with the 0.14.0 merge.** It is small, host/UI only, and the only thing standing between engine progress and silently changed saved worlds.
2. **Autosave and close guard (02).** Unchanged since round 1 and still the worst failure mode.
3. **Give civilisations a roster (19, slices 1–3).** The owner's primary workflow; the engine already does the hard part.
4. **Fix the chronicle voice and book page flow (20).** Small, contained, and it upgrades the one artifact people will print and share.
5. **Stage the finish (22) and the first run (24).** The engine now produces a world worth revealing; ten seconds of stage previews and a one-click first world turn compute time into the product's best moment.

## Decisions only the owner can make
1. **Green-light implementation of the "Now" batch?** The standing instruction is docs-only for product proposals. Items 1–7 above are ready to build.
2. **Civilisations: names-only or simulation traits** (proposal 19)? Recommended: names-only (reproducible recipes, no engine bump).
3. **Snapshots of finished worlds by default** (proposal 25)? Disk cost vs. permanence. Recommended: on for worlds with user edits.
4. **Warning before the 0.14.0 merge** (proposal 25)? Recommended: yes.
5. **World health: show an aggregate number** (proposal 26)? Recommended: bars and sentences only; number in the full report.
6. **Where the personal people-pack library lives** (proposal 19): app data folder or next to projects.
7. **Web build ambitions:** if the web build is meant to be a public front door, proposal 23 moves into "Now".
