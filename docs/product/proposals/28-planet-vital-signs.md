# 28: Planet vital signs over time

**Perspectives:** CEO (show the causes), Customer (educators, worldbuilders who want a backstory), Producer (history playback needs a beat) · **Impact:** high · **Effort:** M (5–7 days) · **Tier:** Next

## Problem
The history simulation now tracks how the planet itself changes: land fraction and supercontinents today; with the research PRs, CO₂ and temperature (#2), sea level under eustasy (#6), large igneous provinces (#9), and ice (climate stack). The timeline shows only event glyphs. A user cannot see that a supercontinent dried the interior and drew CO₂ down, or that a burst of eruptions warmed the planet: the story the engine tells best.

## Users
Educators (cause and effect over deep time), worldbuilders choosing a moment to finish ("pick a warm, high-sea-level age"), the owner checking long runs.

## Sketch
Collapsible sparkline lanes under the timeline axis, sharing the scrub cursor:

```
 Events     ◆      ▲  ◆◆        ▲          ◆
 Land %     ▁▂▃▅▆▇▆▅▃▃▂▂▃▄▅▅▄▃
 CO₂ ppm    ▃▃▄▆▅▃▂▂▂▃▅▆▄▃▃▂▂▃      (tectonic CO₂ only)
 Temp °C    ▄▄▅▆▅▄▃▃▃▄▅▆▅▄▄▃▃▄
 Sea level  ▅▅▆▇▆▄▃▃▃▄▅▆▅▄▃▃▃▄      (eustasy on)
            0 ──────────── 400 Myr ──────────── now ▲ cursor
```

- Hovering a lane shows the value and the nearest event ("CO₂ 410 ppm, 6 Myr after a large igneous province").
- Lanes appear only when the history has that series; the user picks which to show (persisted in `lib/prefs.ts`).
- "Find the warmest age" / "lowest sea level" jump the cursor (joins 09's moment finder).
- Data: per-frame series already in `history.rs` `Frame` (#2 adds CO₂ and temperature; #6 sea level). Return them in the timeline payload; fix HOST-38 (incremental timeline) at the same time so long runs stay cheap.

## Effort
M: payload fields and an incremental `get_timeline` in `worldhost` (2 days), lanes component with hover and scrub sync (3 days), tests (1–2 days). Lanes for land % and events can ship before any research PR.

## Risks
- Timeline height on small screens: lanes collapse to one by default.
- Series depend on research PRs merging; design the payload as optional fields.
- Quick-climate temperature differs from the finished climate (#13 notes about 1 K); label it "history estimate".
