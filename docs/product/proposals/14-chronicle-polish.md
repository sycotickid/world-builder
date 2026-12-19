# 14: Chronicle polish: unique region names, entry points from the map, readable ribbon

**Perspectives:** Marketing (the book is a showpiece), Customer (Mara), PM P31–P33
**Impact:** medium-high · **Effort:** S–M (3–4 days) · **Tier:** Quick win (names) + polish

## Problem
- **Region name collisions.** The history book contents (`chronicle/extreme-pdf-p-002.png`) lists 15 region chapters under "The Riverfolk", named almost only *Dunmordora* / *Dunmorora* (plus *Dunmorearora*, *Dunmoreisora*). Settlement names are made unique world-wide (`unique_settlement_names`, `crates/worldcore/src/population/mod.rs:371`, with a test at `population/tests.rs:198`), but region names are not. Near-duplicates that differ by one letter are just as confusing. This single issue makes the best artifact in the app look machine-generated.
- **Entry points.** The chronicle opens only from the top-bar button (`TopBar.tsx`). Clicking a settlement, ruin or region on the map doesn't offer its history.
- **Ribbon readability.** The era ribbon (`chronicle/extreme-03-era-snapshot.png`) shows dense unlabeled ticks. The "Snapshot / Heat map / Follow text" checkboxes are terse, and "map shows 2,500 years ago" wraps awkwardly.
- **A disabled button with no reason.** Chronicle is greyed unless the world is finished with eras, and nothing says why.

## Proposal
1. **Unique, distinct names per civilization:**
   - Region, civilization and era names are unique world-wide, *and* any two names within one civilization differ by an edit distance of at least 3 (normalised Damerau–Levenshtein), or by their first two letters.
   - When the name generator collides, it re-rolls with a deterministic salt. After N tries it falls back to a qualified form ("Upper Dunmora", "Dunmora-by-the-Sea", "West Dunmora") using the region's geography (river, coast, highland, compass direction relative to the civilization centroid).
2. **Merge tiny regions in the book:** regions below a size or population threshold fold into a "Lesser lands of …" chapter, so a civilization has 3–8 chapters, not 15.
3. **Map entry points:**
   - The settlement/ruin/region popup and the inspector ([08](08-inspector-plain-language.md)) get a **"History ›"** link that opens the chronicle and scrolls to the entry, highlighting it.
   - Region polygons on the map get a hover name. Clicking shows "Region of Brashora · The Selzaren · founded 9,200 years ago".
4. **Ribbon:**
   - Era names are written inside the bands when they fit, and tick colours get a mini legend (settlement founded, migration, disaster, climate).
   - Hovering a tick shows the event title. The current position is labelled "2,500 years ago" on the ribbon itself.
   - The checkboxes become icon toggles with labels in tooltips: 🗺 Era map · 🔥 Population heat · ⇣ Follow text.
5. **Disabled reason:** the Chronicle button's tooltip and click show "Finish a world with Historical eras on (Setup → People) to get its chronicle". The click jumps there.

## Implementation steps
1. **Names:**
   - In `crates/worldcore/src/population/names.rs`, add `fn too_similar(a, b) -> bool` (normalised Damerau–Levenshtein ≤ 2, or a shared stem ≥ 5 chars plus the same ending).
   - In `regions.rs` / `chronicle/mod.rs`, keep a `HashSet` of used names per civilization plus the world-wide set (reuse the set described at `population/mod.rs:360`). Re-roll with `rng` salted by `(region id, attempt)`. Use the geographic qualifiers as the fallback.
   - Deterministic: this is a pure function of the world. It changes the golden chronicle output, so bump the engine minor version and note it in the SPEC changelog.
2. **Test:** extend `population/tests.rs`: for 5 seeds at Extreme, no two region names in a civilization are `too_similar`, and all region names are unique world-wide.
3. **Book chapter merge:** in `crates/worldexport/src/book.rs`, group regions below `min_pop_share` (e.g. 3 % of the civilization) into one chapter.
4. **Entry points:** in `map/interactions.ts` click handling for settlement and region features, plus `InspectorPanel.tsx`, call a new `openChronicleAt(entryId)` in `features/chronicle/actions.ts` (the scroll and highlight already exist for name links in `ChroniclePanel.tsx`).
5. **Ribbon:** update the ribbon SVG in `ChroniclePanel.tsx`: text labels in bands (measure them with `getComputedTextLength`, hide them when they don't fit), a tick legend, and hover tooltips.
6. **Disabled reason:** add the reason and jump in `TopBar.tsx` (uses `setSetupStep("people")` from [07](07-layers-panel.md)).

## Acceptance criteria
- For seeds `terraforge`, `alpha` and 3 random seeds at Extreme, the history book contents has no duplicate or near-duplicate region names within a civilization.
- No civilization has more than 10 region chapters in the book.
- Clicking a settlement on the map then "History ›" opens the chronicle scrolled to that settlement.
- Era names are visible on the ribbon at the default panel width for worlds with ≤ 6 eras.
