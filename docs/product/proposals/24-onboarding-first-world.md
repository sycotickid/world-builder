# 24: Onboarding: your first world in 60 seconds, then a guided tour of it

**Perspectives:** CEO, Marketing, Customer (all personas), PM R2-P13–P15
**Impact:** very high · **Effort:** M (6–8 days; builds on 01, 04, 16) · **Tier:** Next (start with the S-sized defaults now)

## Problem
Round 1 proposed a welcome screen (01) and setup modes (04). Neither has shipped, and the first-run path is unchanged:
- The app opens on Setup step 1 (Planet), with seven steps and about 44 controls before anything happens.
- The default seed is still `terraforge` (`packages/engine-api/src/config.ts:115`), so every first world is identical.
- The two-phase model (run history, then **Finish world here**) is the product's most original idea and its biggest comprehension hurdle. Nothing explains why the globe shows plates and grey crust after "Create & run history", or that the user must pick a moment and finish.
- After the first world, nothing points at the best features: the chronicle, the inspector's climograph, forking, the history book.

Since round 1 the app has grown (chronicle with playback and book, detail rivers, volcanism, better climate), so the cost of not explaining it has grown too.

## Proposal

### Step 0: defaults (ship now, about 1 day)
- Random seed per new project (a short readable word pair, for example `amber-fjord`), shown and copyable.
- Timeline collapsed until history exists; lit globe on launch (round 1, 01a).

### Step 1: one-click first world
Welcome screen (01) with a single primary action, **Make a world**: Earth-like preset, random seed, Standard quality, eras on, history 400 Myr. It runs history, auto-picks the present, and finishes, with the stage previews of proposal 22. Advanced users keep "Start from setup".

### Step 2: the guided tour (coach marks, skippable, once)
After the first finish, five short coach marks, each pointing at a real control and each completable by doing the thing:

```
 1/5  ┌──────────────────────────────────────────────┐
      │ This world grew over 400 million years.       │
      │ Drag the timeline to watch the continents     │──► timeline
      │ move. [Show me]                    Skip tour  │
      └──────────────────────────────────────────────┘
 2/5  "Click anywhere to see its climate."            ──► map (inspector opens)
 3/5  "Layers show what made this place."              ──► layer switcher (Köppen)
 4/5  "Its people wrote a history. Read it."           ──► Chronicle button
 5/5  "Make it yours: rename peoples and places,       ──► Peoples (proposal 19)
       or go back in time and fork a new future."
```

- Progress lives in UI prefs (`lib/prefs.ts`), so it never shows again once done or skipped; "Replay tour" in Help.
- Each step has an "explain" link into the glossary (16).

### Step 3: empty states that teach
- Timeline before history: "Run history to fill this with your planet's past."
- Chronicle disabled: "Finish a world with Historical eras on to get its chronicle" (round 1, 14 item 5), clickable.
- After history, before finishing: a banner on the timeline, "Pick a moment, then Finish world here", with the button pulsing once.

### Step 4: a sample project (optional)
Bundle one small finished project ("Ostara") so the first launch can open a complete world instantly, even on slow machines or the web. It must be regenerated when the engine version changes (see proposal 25).

## Implementation steps
1. Defaults: `defaultConfig()` seed from a word-pair generator in `apps/ui/src/store/setup.ts` at project creation (not in `config.ts`, so tests keep a fixed seed); collapse the timeline when `history` is empty in `App.tsx`.
2. Welcome: implement proposal 01 steps 1–3; "Make a world" calls a new `quickWorld()` in `features/timeline/actions.ts` that chains `createAndRun` → finish at the head.
3. Tour: `apps/ui/src/features/onboarding/Tour.tsx` with anchored popovers (Radix Popover) targeting `data-tour="…"` attributes on timeline, map, layer switcher, Chronicle and Peoples buttons; step completion listens to the store (scrub happened, cell inspected, layer changed, chronicle opened).
4. Empty states: copy in `TimelinePanel.tsx`, `TopBar.tsx` (disabled reason), Chronicle and Peoples.
5. Sample project: a build step writes `apps/ui/public/samples/ostara.terracana` from a fixed recipe; desktop copies it into a read-only samples folder (never the user's library).
6. E2E: extend the existing walkthrough to run Make a world → tour → chronicle and assert each coach mark advances.

## Acceptance criteria
- A new user reaches a finished, explorable world in one click, in under 30 s at Standard on the reference laptop.
- The tour completes by doing, can be skipped, and never reappears unless replayed.
- Two new projects in a row have different seeds.
