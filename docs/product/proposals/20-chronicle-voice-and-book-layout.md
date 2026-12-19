# 20: Chronicle voice and history-book layout

**Perspectives:** Marketing (the book is the showpiece), Customer (Mara), PM R2-P7–P9
**Impact:** high · **Effort:** S–M (4–6 days) · **Tier:** Now

## Problem
Round 1's naming problem (proposal 14) is fixed: names are never numbered, look-alikes are rejected, eras carry summary prose and the full log moved to "Appendix: The Annals". Two quality issues remain, both called out in the handoff as known open issues.

### 1. Tense mixing
The chronicle is written as a historian's account in the past tense ("For 3,000 years the people lived well…"), but event titles and several fixed phrases are present tense. Examples from the source:

| Where | Text | Tense |
|---|---|---|
| `chronicle/mod.rs:621` | "{place} is founded {site}" | present |
| `chronicle/mod.rs:642` | "{place} is abandoned and falls to ruin" | present |
| `chronicle/mod.rs:663` | "A road is laid between {a} and {b}" | present |
| `chronicle/mod.rs:966` | "The {a} are absorbed into the {b}" | present |
| `chronicle/backdrop.rs:152` | "A continent is torn apart and a new sea opens" | present |
| `chronicle/mod.rs:1188` | "…is remembered as … For {dur} the people lived well" | mixed in one sentence |

Present tense is correct for statements about *today* ("Its chief city is Brashora", "of them there are 2 million today"), so the fix is not a global replace: it needs a rule.

### 2. Half-empty book pages
In `crates/worldexport/src/book.rs`, every region chapter starts a new page (`heading(&t, 15.0, 1, true)`, line 664) and is followed by a full-width map (`b.map(ch.bbox, 0.0, width(), …)`, line 665). `map()` calls `ensure(h_pt + 26)`, which starts a new page whenever the map doesn't fit in the space left. Short chapters therefore leave the lower half of a page empty, and a long intro followed by a map pushes the map onto its own page, leaving a gap above.

## Proposal

### Voice rule
- **Narrative of the past → simple past.** Events, era summaries, backdrop, migrations: "Brashora was founded on the river mouth", "A road was laid between…", "A continent was torn apart and a new sea opened".
- **The present day → present.** Only for the closing state: "today", "in our own day", chapter intros' current facts.
- **Event titles** on the ribbon and in lists use a noun phrase so tense never shows: "Founding of Brashora", "Fall of Kelvane", "Road from Durrow to Kelvane", "Rifting of the Old Land".

### Page flow
- Region chapters start a new page **only if** less than 40 % of the page remains; otherwise they continue after a rule and 18 pt gap.
- Maps shrink to fit: if a full-width map doesn't fit, try 75 % and then 60 % width in the remaining space before breaking the page.
- Small regions pair up: two consecutive chapters with short text get their maps **side by side** (two half-width maps on one row).
- A "widow" guard: never leave a heading as the last item on a page (already partly done by `ensure(size * 3.5)`).

```
Before                        After
┌──────────────┐              ┌──────────────┐
│ Region: Kel  │              │ Region: Kel  │
│ two lines…   │              │ two lines…   │
│              │              │ ┌────┐┌────┐ │
│   (empty)    │              │ │map ││map │ │
│              │              │ └────┘└────┘ │
└──────────────┘              │ Region: Dur  │
┌──────────────┐              │ three lines… │
│ ┌──────────┐ │              └──────────────┘
│ │  map     │ │
│ └──────────┘ │
│   (empty)    │
└──────────────┘
```

## Implementation steps
1. **Voice (2–3 days).**
   - Add a small `Tense` helper in `crates/worldcore/src/population/chronicle/prose.rs` with past forms of the fixed verbs used by templates; change the templates listed above plus any others found by `grep -nE '"[^"]*\b(is|are|falls|opens|rises)\b' crates/worldcore/src/population/chronicle/*.rs`.
   - Event titles: add `ChronEvent::title_noun()` used by the ribbon and lists; keep `text` (past tense) for prose.
   - Add a test in `chronicle/tests.rs` that scans all generated event text for a set of present-tense verb forms outside sentences containing "today"/"in our own day".
   - Output change: chronicle text is part of world output only through the chronicle docs, not goldens, but confirm with the golden suite; if any golden covers chronicle text, bump `ENGINE_VERSION` and re-bless as the engineering rules require.
2. **Book flow (2–3 days).**
   - `book.rs`: add `fn remaining(&self) -> f32`; `heading(.., new_page)` becomes `heading(.., PageRule::IfLessThan(0.4))` for region chapters.
   - `map()`: try widths `[1.0, 0.75, 0.6]` against `remaining()` before `new_page()`.
   - Pairing: when two consecutive chapters each have ≤ N lines of text, emit both texts then a two-map row (`map_pair`).
   - Test: the existing byte-identical book test keeps passing for the same input (update its fixture once); add a test that no page in the four-seed book (`examples/chronicle_book.rs`) is less than 50 % filled except part openers and the last page of each part.
3. **SPEC.** §8 Chronicle row: note the flow rules; §7.5: note noun-phrase event titles.

## Acceptance criteria
- No present-tense verb in past narrative across the four default seeds (test).
- The four default seeds' history books have no page under half full other than part openers and part ends.
- The book stays byte-identical for the same world and edits.
