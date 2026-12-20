# 27: Release notes and "what changed" for engine updates

**Perspectives:** Producer (live-ops), Customer (the owner reopening old worlds), CEO (trust) · **Impact:** high · **Effort:** S (2–3 days) · **Tier:** Now, with [25](25-engine-upgrades-and-saved-worlds.md) stage 1

## Problem
Engine bumps are now frequent (0.14.0 and 0.14.1 reached master in one merge; twelve research PRs waiting, ten of them output-changing). Each one changes how saved and new worlds look, and the app says nothing beyond a version string in the top bar. A user who notices smaller ice caps or lower mountains cannot tell whether it is a bug, a setting or an update. 25 stage 1 warns *that* a project will change; nothing says *how*.

## Users
The owner (long-lived worlds with renamed civilizations), writers who return to a world months later, anyone comparing screenshots across versions.

## Sketch
- `docs/CHANGELOG-USER.md`: one short, plain entry per engine release, written at merge time. Example: "0.16 Rivers and climate: big rivers meander at close zoom; cold coasts grow fog deserts; polar ice is smaller on most planets."
- The UI bundles the entries (build-time import) and shows the newest once after an update: a dismissible card, "What's new in this engine".
- 25's open-time dialog quotes every entry between the file's version and the running one, so "this will change" comes with "here is what changes".
- The top-bar version opens the full list.
- Engineering rule (handoff README): an output-changing merge must add a user note, or state "no visible change".

```
┌ This project was made with engine 0.14.1 ───────────────┐
│ Since then:                                             │
│  • 0.16 Rivers and climate: fog deserts, smaller ice…   │
│  • 0.17 Oceans and deep time: shelves, lower mountains… │
│ [Open a copy with the new engine]   [Cancel]            │
└─────────────────────────────────────────────────────────┘
```

## Effort
S: the file, a build-time import, one card, one list in the 25 dialog, a UI test. About 2–3 days alongside 25 stage 1.

## Risks
- Notes rot if not enforced; make the rule part of the merge checklist.
- Notes for research PRs tend toward jargon; one sentence per change, in reader terms, reviewed by the owner.
- Works best with batched releases (decision 3); per-PR notes would be noisy.
