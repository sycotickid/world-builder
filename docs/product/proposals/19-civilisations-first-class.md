# 19: Civilisations as first-class, user-replaceable entities

**Perspectives:** CEO (the owner's own use case), Customer (Mara, Dev), PM R2-P1–P6, Producer
**Impact:** very high (for the owner and every writer) · **Effort:** M–L (2–3 weeks in four slices) · **Tier:** Next

## Problem
The owner has said they will replace the generated civilisations with their own. The engine already supports this (`ChronicleEdits` in `crates/worldcore/src/population/chronicle/edits.rs`: rename, description note, own name list, built-in naming style, merge), but the product hides it:

- **No roster.** Civilisations can only be edited one at a time, by finding a civilisation link inside the chronicle text and opening its editor (`ChroniclePanel.tsx` `EntryEditor`, line 282). There is no list of "the peoples of this world" anywhere in the app.
- **Replacement happens after the fact.** Spawn points in Setup → People (`sections.tsx:585`) are anonymous (`Spawn #1 · 12.3°, 45.6°`); the `Spawn` type (`config.ts:77`) has only `lat`, `lon`, `startKyrBp`, `initialSize`. A writer who knows "the Varn come from the northern fjords" cannot say so before the run; they must run, find which generated culture landed there, and rename it.
- **Opaque naming styles.** The style picker shows "Style 1 … Style N", with no sample names.
- **Nothing carries across worlds.** A writer's peoples (names, place-name lists, description, colour) must be re-typed for every world and every fork. There is no import/export.
- **Only partly visible on the map.** Regions and settlements are coloured by region, not civilisation; there is no civilisation colour or emblem to tie map, chronicle and book together.
- **Merge without split.** Merging is supported; splitting one generated culture into two of the user's peoples is not.

## Proposal

### A. Civilisations panel (roster)
A new **Peoples** section, reachable from the top bar (next to Chronicle) and from the inspector's "Part of …" line.

```
┌ Peoples of Ostara ─────────────────────────────── [Import pack] [Export pack] ┐
│ ● The Varn          (was: the Riverfolk)   3 regions · 41 towns · 2.1 M   [Edit] │
│   "Fjord-raiders turned traders…"                     names: your list (24)     │
│ ● The Selzaren      generated                5 regions · 66 towns · 3.4 M  [Edit] │
│   naming: Style "Hard coast" — Brashora, Kelvane, Durrow                         │
│ ● Hollow Kin        merged into The Selzaren                          [Unmerge] │
│ ○ + Add your own people (place a homeland)                                      │
└──────────────────────────────────────────────────────────────────────────────────┘
```

- One row per root culture (`c:<id>`), sorted by population. Swatch colour, name, "was: …" when renamed, counts, and the first line of the description.
- **Edit** opens a side sheet (the existing editor, promoted): name, description, colour, place-name list, naming style with **three sample names per style**, merge target, and "Show on map" (highlights its regions and settlements, as chronicle links already do).
- A **Replace all** wizard for the owner's flow: step through every generated civilisation largest first, with the map framed on its lands, and either give it one of *your* peoples (from a pack), merge it, or keep it.

### B. Your own peoples before the run
Spawn points become **homelands**: optional identity on each spawn.

```
Setup › People › Homelands
┌───────────────────────────────────────────────────────────┐
│ ◉ The Varn        62.1°N, 8.4°E   from 14 000 years ago   │
│    size 200 · colour ■ · names: Varn pack (24)   [Edit]   │
│ ◉ Unnamed people  12.0°S, 31.5°E  from 9 000 years ago    │
│    [Give it a name…]                                       │
│ [+ Place homeland]   [Use a people pack…]                  │
└───────────────────────────────────────────────────────────┘
```

- `Spawn` gains an optional `people?: { key: string; name: string; names?: string[]; style?: number; colour?: string; note?: string }`.
- **Names only, no simulation effect (default).** The culture that grows from that spawn is pre-labelled with the given identity. This is applied through the same `ChronicleEdits` path (a seeded `civilizations` entry keyed by the culture that the spawn founds), so the simulation output and goldens are unchanged; only display names differ. The project stores it with the recipe.
- Generated cultures that don't descend from a named homeland stay generated and appear in the roster for replacement.

### C. People packs (carry your peoples across worlds)
- A **people pack** is a small JSON file (`*.terracana-peoples.json`): `{ format: 1, peoples: [{ key, name, colour, note, names[], style }] }`. Export from the roster; import into any project or onto homelands.
- The app keeps a personal pack library in the app data directory (not in the project library, and never containing test data), so "my peoples" are one click away in every new world.

### D. Split (stretch)
Split a generated civilisation by region: pick regions in the roster sheet → "Make these a separate people". Stored as an edit (`split: [regionIds]`), resolved at display time like merges.

## Mock-up
See [civilisations.svg](civilisations.svg) (roster, edit sheet with style samples, homeland list).

## Implementation steps
1. **Roster (UI only, 3–4 days).**
   - `packages/engine-api/src/index.ts`: add `ChronicleCivilization { key, title, population, regions, settlements, colour }` to `ChronicleDoc` (`civilizations: ChronicleCivilization[]`), filled in `crates/worldhost/src/chronicle.rs` from `People` root cultures. Display data only.
   - New `apps/ui/src/features/peoples/PeoplesPanel.tsx` (lazy, like Chronicle) using the existing `saveEdits` from `features/chronicle/actions.ts`; move `EntryEditor`'s civilisation fields into a shared `CivilizationForm.tsx`.
   - Top-bar **Peoples** button (same enable rule as Chronicle; disabled reason as in proposal 16).
2. **Style samples (1 day).** New host call `namingStyleSamples(worldId, style, n=3)` in `worldhost` using `population::names::Language` with a fixed key, so samples are deterministic. Show them in the style `<select>` labels.
3. **Colours (1–2 days).** Add an optional `colour` to `CivilizationEdit` (`edits.rs`, display only). The `regions` layer and the book's era maps take the civilisation colour when set. Default colours come from a colour-vision-safe categorical palette (proposal 11).
4. **Homelands (4–5 days).**
   - `config.ts` / `worldcore` config: `Spawn.people` optional, `#[serde(default, skip_serializing_if = "Option::is_none")]`, so old recipes and goldens are untouched.
   - In `crates/worldhost/src/chronicle.rs`, when building edits, map each named spawn to the root culture it founded (the population stage already records the founding spawn per culture; expose it if not) and inject a `CivilizationEdit` plus rename and note, unless the user has an explicit edit for that key.
   - `sections.tsx` People step: replace "Spawn #n" rows with homeland rows and an edit sheet.
   - Test: a world with a named homeland gets that name in the chronicle, Markdown and book; generation output is byte-identical with and without `people`.
5. **People packs (2–3 days).** `features/peoples/packs.ts`: validate, import, export; desktop file dialogs through the existing `engine.pickOpenPath`/save path; web uses download/upload. Pack library under the app data dir via a new `worldhost` store function. Unit tests for parse/validate.
6. **Replace-all wizard (2 days).** A stepper in `PeoplesPanel.tsx` reusing "Show on map" framing.
7. **Split (stretch, 3 days).** `CivilizationEdit.split: Vec<u32>` (region ids) resolved in `ChronicleEdits::resolve_derived` and in `mergedParts` (`ChroniclePanel.tsx:615`).
8. **Docs.** SPEC §6.10.1, §7.5 and a new §7.6 "Peoples"; `docs/design/chronicle.md` "Civilizations are user-replaceable" section.

## Acceptance criteria
- From a finished world, the owner can rename every civilisation, give each its own name list and colour, and see the changes in map labels, inspector, chronicle, Markdown and PDF without opening the chronicle text.
- A homeland named in Setup appears by that name in the first finished world, with no change to generated terrain, population or golden output.
- A people pack exported from one project imports into another and applies in one step.
- Each naming style shows three sample names.

## Decisions for the owner
1. **Names-only or simulation traits?** Should a user's people be able to change the simulation (for example seafaring, growth, tech mobility per people)? Names-only keeps every world reproducible from the same recipe and is the default here; traits would be a config change and a new engine version.
2. **Where should the personal pack library live** (app data folder, or alongside projects so it syncs with the owner's own backup)?
