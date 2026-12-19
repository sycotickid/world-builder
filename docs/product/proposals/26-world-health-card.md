# 26: World health card: show the realism the engine now measures

**Perspectives:** CEO (differentiation you can see), Marketing (a claim you can prove), Customer (Ana), Producer
**Impact:** medium-high · **Effort:** S–M (4–6 days, after R7 merges) · **Tier:** Next

## Problem
The research cycle has built real measures of Earth-likeness:
- the **R7 scorecard** (PR #1, merging now): hypsometry, landmasses, distance to coast, coastline dimension, relief, rivers (Hack's law, sinuosity), climate (Köppen shares), people and crust, each with an Earth band, plus an aggregate (terraforge 0.884, alpha 0.856, kepler 0.789, beta 0.894 at Standard);
- **continent shape metrics** (`tectonics/shape.rs` on `wip/continent-fix`: fatness, core fraction, thin fraction);
- the **Earth climate harness** (`docs/earth-validation.md`).

None of it reaches users. "Scientifically grounded" is the core of the CEO and marketing story in round 1, yet the app offers no evidence, and a user who sets odd parameters gets no hint that their world is unusual (which is fine, but should be visible).

## Proposal
A **World health** card in the world summary (and the planet card of proposal 18): a short, friendly read of how this planet compares with Earth, never a grade that implies "wrong".

```
┌ How Earth-like is Ostara? ───────────────────── 0.88 ┐
│ Land and sea     ■■■■■■■■■□  31 % land (Earth 29 %)   │
│ Continents       ■■■■■■■■□□  3 large, compact         │
│ Mountains        ■■■■■■■□□□  peaks 8.7 km, more high  │
│                                ground than Earth      │
│ Rivers           ■■■■■■■■■□  Hack's law holds         │
│ Climate zones    ■■■■■■□□□□  more ice, less temperate │
│ Oceans           ■■■■■□□□□□  shallower than Earth     │
│ [What does this mean?]          [Full report (Markdown)]│
└────────────────────────────────────────────────────────┘
```

- Six groups, each a bar and one plain-language sentence generated from the metric's band (above/below/within Earth's range).
- "Full report" exports the scorecard Markdown already produced by `scorecard.rs`.
- For deliberately alien presets (Water world, Snowball) the card title switches to "How this planet compares with Earth" and drops the aggregate.
- Educators' mode (later): the same card per history frame, plotted over time (shows continents staying compact over billions of years after the continent fix).

See [world-health.svg](world-health.svg).

## Implementation steps
1. **wasm gate (1 day).** `scorecard` is `#[cfg(not(target_arch = "wasm32"))]` on PR #1 because it needs the ETOPO fixture. Split it: metrics computed on the world (no fixture) build everywhere; Earth references come from a small baked table (the literature and Earth-on-mesh values per quality level) instead of the fixture at runtime.
2. **Host call (1 day).** `EngineAPI.worldHealth(worldId) -> { aggregate, groups: [{ id, score, sentence, metrics[] }] }` in `worldhost`; cached per world.
3. **Sentences (1 day).** A table mapping each metric id and its side (low/high) to a phrase; keep it in the host so the book and Markdown can reuse it.
4. **UI (1–2 days).** `features/explore/WorldHealthCard.tsx` in the world summary area; link from the finish reveal (proposal 22) and the planet card (18).
5. **Docs.** `docs/scorecard.md` (link to the in-app card), SPEC §7 (new summary element).

## Acceptance criteria
- Every finished world shows the card in under 200 ms after finishing (cached), on desktop and web.
- Sentences never contradict the bars, and alien presets are not labelled "unhealthy".

## Decision for the owner
- **Show the aggregate number?** A single number is shareable but invites "chasing the score". Recommended: show bars and sentences by default; the number only in the full report.
