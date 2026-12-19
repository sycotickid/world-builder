# 16: Terminology, glossary and in-context help

**Perspectives:** PM P34–P35, Customer (Mara, Dev, Ana), Marketing (voice)
**Impact:** medium · **Effort:** S–M (3 days) · **Tier:** Quick win

## Problem
- Users meet unexplained jargon throughout:
  - Myr, kyr BP, R⊕
  - "Phase F" (the button title in `TimelinePanel.tsx:195`)
  - NPP, Köppen, Strahler, craton, isostasy, aridity index, insolation
  - "fork", "branch", "Finished world" vs "History frame" vs "Plate preview" (`TopBar.tsx` chip)
  - "rebuilt on open", "recipe".
- `?` tips exist on most setup fields (`components/controls.tsx` `Tip`), which is good, but not on layers, inspector rows, timeline metrics or library states.

## Proposal
1. **One vocabulary.** Adopt user-facing terms and use them everywhere (UI, SPEC §9, the chronicle):

| Concept (internal) | User-facing term |
|---|---|
| Phase H / history run | **Build history** |
| Phase F / finishWorld | **Finish world** (never "Phase F" in the UI) |
| History frame | **Moment** ("Moment · 236 million years ago") |
| Plate preview | **Plate sketch** |
| Branch / fork | **Timeline branch** / **Branch from here** |
| Finished world | **World** |
| Recipe | **Recipe** (keep it, but always with the "recreate this exact world" hint) |
| Myr / kyr BP | "236 million years" in sentences. "236 Myr" only in dense axes, with a hover showing the long form |

2. **Glossary** (about 40 terms), each with 1–2 sentences and an optional "why it matters here". For example: *Craton: the old, stable core of a continent. In Terracana, the continents you place start as cratons; older ones are thicker and resist being torn apart.*
3. **Surfaces:**
   - Dotted-underline terms in tooltips, inspector rows, layer tips and legends ([03](03-map-legend.md)) open a glossary popover.
   - **Help panel** (F1, or ⋯ → Help): glossary search, the shortcut sheet ([10](10-keyboard-and-command-palette.md)), "How Terracana makes a world" (a 6-step illustrated explainer of the pipeline from SPEC §6, in plain language) and the coach-mark replay.
   - The command palette indexes glossary entries.
4. **Empty and disabled states always say why and what to do next:**
   - Chronicle disabled → "Finish a world with Historical eras on to read its chronicle. [Go to setting]"
   - Inspector empty → "Click the map to inspect a place." (exists)
   - Export with no world → "Finish a world first, or export the current moment's plates."
   - Regions unavailable → "Needs population detail High+" ([07](07-layers-panel.md)).

## Implementation steps
1. Add `apps/ui/src/content/glossary.ts`: `{ id, term, aliases, short, long?, seeAlso? }[]`, unit-tested for unique ids and aliases.
2. Add `components/Term.tsx`: `<Term id="craton">cratons</Term>` renders the dotted underline and a popover (accessible: `button` + `aria-describedby`).
3. Replace strings:
   - `TopBar.tsx` chip names
   - `TimelinePanel.tsx` titles ("Run Phase F…" → "Finish the world at this moment: terrain, climate, rivers, life and people")
   - `LibraryPanel.tsx` ("saved, rebuilt on open")
   - `PhaseFProgress.tsx` header
   - Setup tips: wrap terms with `Term`.
4. Add `features/help/HelpPanel.tsx`, with the pipeline explainer reusing `PHASE_F_STAGES` names and small illustrations (SVG).
5. Add a "Copy and terminology" section to SPEC §9 listing the vocabulary table.

## Acceptance criteria
- No "Phase F/H" strings are visible in the UI (`grep` the bundle).
- Every layer tip, inspector label and timeline metric has a glossary entry or tip.
- Every disabled primary control explains why on hover *and* on click.
- The glossary is searchable from F1 and Ctrl+K.
