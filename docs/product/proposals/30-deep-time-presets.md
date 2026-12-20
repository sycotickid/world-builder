# 30: Deep-time planets: age and climate-regime presets

**Perspectives:** Customer (worldbuilders who want "an ancient world" without knowing what secular cooling is), CEO (a capability no competitor has), PM (Setup is already 44 controls) · **Impact:** medium · **Effort:** S (2–3 days) · **Tier:** Next, with #2

## Problem
After the continent fix, long runs work, and #2 adds tectonic CO₂, "Planet age" and "Secular cooling" (off / Sluggish past (Korenaga) / Vigorous past). These are expert controls inside Tectonics and Atmosphere. The presets today are Earth-like, Supercontinent, Archipelago, Arid, Snowball, Water world, Hothouse and Random; none is about *time*. Users who want a young volcanic world or an old worn-down one have to know which five knobs to turn. Decision 4 (realism vs. dramatic mountains) also needs a home for "drama".

## Users
Worldbuilders and writers choosing a mood, educators contrasting young and old planets, the owner running 1–3 Gyr worlds.

## Sketch
New preset cards (they become part of 01/24's gallery):

| Preset | What it sets | Shown expectation |
|---|---|---|
| Young world | 1 Gyr age, vigorous past, tectonic CO₂, more hotspots | "Hot, volcanic, many small continents" |
| Old world | 4 Gyr history, sluggish past, tectonic CO₂ | "Big worn continents, broad lowlands" |
| Icehouse | tectonic CO₂ with low start, high-latitude land | "Ice ages and polar caps likely" |
| Alpine | lower `erosionStrength`, more plates and convergence (values to tune on 8 seeds) | "More and higher mountains than Earth" |

- Each card says what to expect and how long it takes ("Old world: about 3× longer to simulate").
- Choosing a preset over edits asks first (the in-app confirm, as in [04](04-setup-modes.md)).
- The existing "Hothouse" preset switches to tectonic CO₂ once #2 merges.

## Effort
S: four entries in `features/setup/presets.ts`, expectation text, a duration estimate from history length and quality, a UI test. Presets need #2 for the CO₂ and cooling fields; "Alpine" depends on decision 4.

## Risks
- A preset that promises "ice ages likely" and delivers none disappoints: phrase expectations as tendencies and check each on 8 seeds.
- Long histories are slow on the web; show the time estimate before Run.
- Preset values must be revisited after each research release (they are tuned on a moving engine).
