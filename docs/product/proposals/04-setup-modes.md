# 04: Setup modes (Quick / Guided / Expert) and a safer preset flow

**Perspectives:** CEO C3, Customer (Mara vs Ana), PM P6–P8/P11
**Impact:** high · **Effort:** M (5–6 days) · **Tier:** Larger quick-win

## Problem
- Setup exposes 7 steps and about 44 controls (`apps/ui/src/features/setup/sections.tsx`): radius, ocean fraction, tilt, rotation, eccentricity, perihelion, solar constant, density, gravity, pressure, CO₂, CH₄, O₂, aerosols, CO₂ evolution, seeds with size/age/drift, oceanic plate count, crust fraction, mantle heat, hotspots, duration, step, frame and checkpoint intervals, climate, hydrology, landform caps, population detail, eras, chronicle detail, spawns, sim years, tech mobility and quality.
- The SPEC rule ("a few high-level controls; Advanced drawer for the rest", §5) is only half followed.
- The most engaging step, placing continents, is step 3.
- Presets silently replace everything (P8).

## Proposal
A **mode switch** at the top of Setup: `Quick · Guided · Expert`. The mode is remembered per user and the default is **Guided**.

| Mode | What you see | For |
|---|---|---|
| **Quick** | One screen: preset cards (from [01](01-first-run-welcome.md)), seed with 🎲, five *intent* sliders, and **Create world** (express path: run + finish) | Mara, Dev |
| **Guided** | Reordered steps: **1 Continents** (map placement first) → 2 World (planet + atmosphere essentials) → 3 History (duration) → 4 Climate & water → 5 People → Review. Each step shows only essentials. "Show all settings" reveals the Expert fields inline | Most users |
| **Expert** | Today's full editor with all fields, plus a JSON view of the config with copy/paste | Ana, power users |

**Intent sliders** (Quick mode) are *macros* that map to several physical parameters, and are shown with the values they set:

| Slider | Maps to |
|---|---|
| Land ↔ Water | `planet.oceanFraction` |
| Few big continents ↔ Many islands | seed count and sizes (`randomSeeds` n/size), `tectonics.continentalCrustFraction` |
| Ice age ↔ Hothouse | `atmosphere.co2Ppm` (log), `planet.solarConstant` ±3 %, `climate.iceAgeCycles` |
| Calm ↔ Restless geology | `tectonics.mantleHeat`, `hotspotCount`, drift speeds |
| Empty ↔ Populated | `population.detail`, `eras` |

**Preset safety:** choosing a preset when the user has edited the config opens a small diff: "This will change: ocean fraction 0.71 → 0.85, CO₂ 280 → 900, and replace your 4 placed continents." The choices are **Apply** / **Apply but keep my continents** / Cancel. The change is undoable ([10](10-keyboard-and-command-palette.md)).

**Review step:**
- a plain-language summary ("An Earth-sized world, 71 % ocean, 4 continents drifting for 400 million years; mild climate; medium population with history")
- an estimated build time from the quality and detail tiers (derived from SPEC §10 measurements)
- one big **Create world** button (express), with "Run history only" as a secondary choice.

## Mock-up
See `setup-modes.svg`.

```
┌ Setup ────────────────────────────────┐
│ [ Quick | Guided | Expert ]           │
│───────────────────────────────────────│
│ Preset   [Earth-like ▾]  Seed amber-  │
│                          fjord-42 🎲  │
│ Land ●━━━━━━━━○━━━━━━ Water   (71 %)  │
│ Big continents ━━○━━━━━━━━ Islands    │
│ Ice age ━━━━━━━○━━━━━━━━ Hothouse     │
│ Calm ━━━━━━━○━━━━━━━━━━━ Restless     │
│ Empty ━━━━━━━━━━○━━━━━━━ Populated    │
│                                       │
│ ≈ 15 s · Standard quality             │
│ [ Preview plates ]  [ ✦ Create world ]│
└───────────────────────────────────────┘
```

## Implementation steps
1. **Mode state:** add `setupMode: "quick" | "guided" | "expert"` to `SetupSlice` (`store/types.ts`, `store/setup.ts`) and persist it in `localStorage`.
2. **Section split:** refactor each `*Section` in `features/setup/sections.tsx` to take a `level: "essential" | "all"` prop. Essential fields:
   - Planet: radius, ocean fraction, tilt
   - Atmosphere: CO₂
   - Continents: the seed list
   - Timeline: duration
   - Climate: ice-age cycles
   - People: detail, eras
   - Quality: quality

   Everything else renders only when `level === "all"` or inside `<Advanced>`.
3. **Quick panel:** add `features/setup/QuickSetup.tsx` with the intent sliders. Add the macro mappings in `features/setup/intents.ts` (pure functions `applyIntent(cfg, intent, v)` with unit tests next to `presets.test.ts`, if present). Show the derived values under each slider in muted text.
4. **Reorder Guided steps** in `SetupPanel.tsx` `STEPS`: Continents, World, History, Climate & water, People, Review. Merge Planet and Atmosphere essentials into a "World" step. Fix SPEC §9.1 to match.
5. **Preset diff:** add `diffConfig(a, b): {path, from, to}[]` in `presets.ts`. Show a `Modal` before `replaceConfig` when `diff` is non-empty and the user has edited the config. Track a `configDirty` flag in `SetupSlice`.
6. **Review step:** add `features/setup/ReviewStep.tsx`. It generates the summary sentence from the config and estimates time from a small table keyed by `quality × population.detail` (constants copied from SPEC §10 with a note to refresh them).
7. **Expert JSON view:** a `<textarea>` with the JSON config. Validation goes through `packages/engine-api` `WorldConfig` type guards (or the engine's config validation) before `replaceConfig`.

## Acceptance criteria
- Quick mode makes a finished world with ≤ 2 clicks after launch.
- Guided mode shows ≤ 12 controls total across steps until "Show all settings" is pressed.
- Every intent slider move updates the displayed physical values. The resulting config round-trips through Expert JSON unchanged.
- Applying a preset over edits always shows the diff, and "keep my continents" preserves `tectonics.continentalSeeds` exactly.
- Switching modes never changes the config.
