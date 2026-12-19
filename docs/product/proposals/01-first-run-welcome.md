# 01: First-run welcome, preset gallery and "Surprise me"

**Perspectives:** CEO C1, Marketing (first impression), Customer (all personas), PM P5/P10
**Impact:** very high · **Effort:** M (5–7 days) · **Tier:** Quick-win core + larger follow-up

## Problem
- A first launch shows a mostly unlit crescent globe, a seed called `terraforge`, a 7-pill stepper and four sliders, with an empty timeline filling a third of the screen (`walkthrough/01-launch.png`).
- The path to a first finished world is: preset dropdown → Create & run history → wait → find "Finish world here" in the timeline → wait. That is six or more decisions and requires knowing the vocabulary.
- Presets, the best hook, are hidden in a `<select>` that silently overwrites settings (`features/setup/SetupPanel.tsx`).

## Proposal
1. **Welcome overlay** on a first launch, and whenever no project is open. It sits over a slowly rotating, fully lit demo planet (a bundled, pre-baked thumbnail globe or a cheap Draft world), with:
   - **Start from a preset**: 8 image cards (Earth-like, Pangaea break-up, Archipelago, Desert world, Snowball, Water world, Hothouse, Random). Each card has a thumbnail, a one-line pitch and 2–3 tags ("big oceans", "one supercontinent").
   - **Surprise me**: random preset + random seed, then auto-run history and auto-finish at the configured end, at Standard quality.
   - **Design from scratch**: goes to Setup in Guided mode ([04](04-setup-modes.md)).
   - **Recent projects**: the last 4 with thumbnails ([12](12-project-home-library.md)).
   - **Open file / Paste recipe** links.
2. **One-click "Create world"** from a card. It runs history and then finishes automatically at the end of the timeline ("express path"). The user can still scrub and fork afterwards.
3. **Defaults:**
   - The seed comes from `randomSeed()` on a fresh session.
   - The globe camera faces the sub-solar point (3/4 lit).
   - The timeline is collapsed to a 36 px strip until a project exists.
4. **First-finish coach marks** (three, dismissible, shown once, stored in `localStorage`):
   - "Change what the map shows" (pointing at Layers)
   - "Click anywhere to inspect" (pointing at the map)
   - "Drag back through 400 million years" (pointing at the timeline).

## Mock-up
See `onboarding.svg` in this folder.

```
┌──────────────────────────────────────────────────────────────────────────────┐
│ ◯ Terracana                                                                  │
│                                                                              │
│            ╭───────────╮          Plant a continent.                         │
│           ╱  (lit      ╲         Run 400 million years.                      │
│          │   rotating   │        Meet the world that results.                │
│           ╲  planet)   ╱                                                     │
│            ╰───────────╯          [ ✦ Surprise me ]   Design from scratch →  │
│                                                                              │
│  START FROM A PRESET                                                         │
│  ┌────────┐ ┌────────┐ ┌────────┐ ┌────────┐ ┌────────┐ ┌────────┐ ┌───────┐ │
│  │ (img)  │ │ (img)  │ │ (img)  │ │ (img)  │ │ (img)  │ │ (img)  │ │ (img) │ │
│  │Earth-  │ │Pangaea │ │Archi-  │ │Desert  │ │Snowball│ │Water   │ │Hot-   │ │
│  │like    │ │break-up│ │pelago  │ │world   │ │        │ │world   │ │house  │ │
│  └────────┘ └────────┘ └────────┘ └────────┘ └────────┘ └────────┘ └───────┘ │
│                                                                              │
│  RECENT   ▢ Kelkarora · 2 h ago   ▢ bugfix-e2e · yesterday     Open file…    │
└──────────────────────────────────────────────────────────────────────────────┘
```

## Implementation steps
1. **Preset metadata:** extend `Preset` in `apps/ui/src/features/setup/presets.ts` with `tagline`, `tags: string[]` and `thumbnail: string` (an import of a PNG under `apps/ui/src/assets/presets/`). Generate the thumbnails once with an engine example (`crates/worldcore/examples/preview.rs` already renders previews; add a `--preset <id>` mode, or script it through `worldhost` with a fixed seed per preset) and commit them as small 256×256 WebP files.
2. **Welcome component:** add `apps/ui/src/features/welcome/Welcome.tsx` and render it in `App.tsx` above `.workspace` when `!project && ui.welcomeOpen`. Add `welcomeOpen` / `setWelcomeOpen` to `UiSlice` (`store/types.ts`, `store/ui.ts`). Default it to `true` when there's no project.
3. **Express path:** add `createAndFinish(preset?: Preset)` in `features/timeline/actions.ts`. It applies the preset (`presetConfig`), sets a random seed, calls the existing `createAndRun()`, awaits it and then calls `finishHere(durationMyr)`. Show the progress as a single combined job ("Building your world… plates → climate → rivers → life").
4. **Recent list:** reuse `engine.listProjects()` (as in `LibraryPanel.tsx`) and sort by `modified`.
5. **Defaults:**
   - In `store/setup.ts`, initialise `config.seed` with `randomSeed()` unless running tests (`import.meta.env.MODE !== "test"`).
   - In `map/instance.ts`, compute the initial `center` from the sub-solar longitude (`sunState`, or 0° lon at noon UTC).
   - In `store/ui.ts`, make `timelineOpen` default to `false` until a project exists, and set it to `true` in `setProject`.
6. **Coach marks:** add `apps/ui/src/components/CoachMarks.tsx`, an absolutely positioned bubble anchored with `getBoundingClientRect()` on `[data-coach="layers"]` and similar attributes. Trigger it on the first `showWorld(…, "finished")`.
7. **Preset safety:** choosing a preset when the config has user-placed seeds asks "Replace your continents?" with Keep continents / Replace ([04](04-setup-modes.md)).

## Acceptance criteria
- A fresh install (empty `localStorage`, no projects) shows the welcome overlay.
- Pressing **Surprise me** leads to a finished, satellite-layer world with the camera on the largest continent within 30 s at Standard on the dev machine, with no other interaction.
- Each preset card shows a real thumbnail, and pressing it ends in a finished world.
- Esc or "Design from scratch" closes the overlay to Setup. The overlay can be reopened from the project menu ([12](12-project-home-library.md)).
- Two consecutive fresh launches have different default seeds. Tests still use `terraforge`.
- Coach marks appear once and never again after they are dismissed.

## Dependencies
Works better with [05](05-progress-and-reveal.md) (reveal) and [12](12-project-home-library.md) (recent projects), but is not blocked by them.
