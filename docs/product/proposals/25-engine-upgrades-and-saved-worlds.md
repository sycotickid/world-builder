# 25: Engine upgrades must not silently change saved worlds

**Perspectives:** CEO (trust), Customer (Mara: "let me keep it"), PM R2-P16 (S1), Producer (live-ops)
**Impact:** very high · **Effort:** S for the warning, M–L for keeping worlds · **Tier:** Now (warning), Next (keep)

## Problem
A `.terracana` project is a recipe: config, seed and branch operations (`crates/worldhost/src/store.rs`, `ProjectFile`). Reopening **replays** the history and re-finishes worlds with the *current* engine (`store::replay`; `docs/WEB.md`: "Reopening a project replays its history"). The file records `engine_version`, but nothing reads it: there is no check, warning or migration.

Every output change bumps `ENGINE_VERSION` by design (the determinism rule), and several are about to land: 0.14.0 (continent coherence), 0.14.1 (engine audit fixes), and 0.15.x feature PRs (R12 climate, R13 carbon cycle, R14 rivers). After each, a saved project reopens as a *different planet*:
- coastlines, mountains and rivers move;
- settlements and regions change, so chronicle renames and notes keyed by `s:<id>` / `r:<id>` can attach to different places or vanish;
- user annotations (pins, polygons) stay put while the land under them moves;
- the owner's replaced civilisations (proposal 19) are keyed to cultures that may no longer exist.

This is the round-1 "never lose a world" problem (proposal 02) in a new form, and the most likely way the owner loses work in the next month.

## Proposal

### Stage 1: detect and warn (S, now)
On open, compare the file's `engineVersion` with the running engine:

```
┌ This project was made with an older engine ───────────────────────┐
│ "Ostara" was created with engine 0.13.1. This app has 0.14.0.      │
│ Opening it re-simulates the planet: coastlines, rivers, towns and  │
│ history may differ, and some renames or pins may no longer match.  │
│                                                                    │
│ [Open a copy with the new engine]  [Open read-only snapshot]*      │
│ [Cancel]                          *when the project has one        │
└────────────────────────────────────────────────────────────────────┘
```

- "Open a copy" saves as `Ostara (engine 0.14.0)`, never overwriting the original.
- Renames and notes whose keys no longer resolve are listed in a "Needs attention" list in the chronicle editor, rather than dropped silently.
- The Library shows an "older engine" badge.

### Stage 2: keep finished worlds (M–L, next)
- Save a **snapshot** of each finished world inside the project: the fields the explorer and exports read (Tier B baked fields, rivers, people, chronicle), compressed. The desktop already has an on-disk patch cache format and the export pipeline knows how to stream fields.
- A project opened with a newer engine shows its snapshots as-is (read-only for re-runs that need the old engine; exports, labels, chronicle edits and books all work). New finishes use the new engine.
- Size budget: target ≤ 30–60 MB per Standard finished world; make snapshots optional per world ("Keep this world exactly").

### Stage 3: anchor user edits geographically (M)
Store a lat/lon with every rename and note key so a re-simulated world can re-attach edits to the nearest matching settlement/region (same civilisation, within N km), and report what could not be matched.

## Implementation steps
1. **Warn (2 days).** `worldhost` open path: return `{ engineVersion }` with the project; UI `features/library/LibraryPanel.tsx` open flow shows the dialog (reuse the in-app confirm from the UI audit, UI-28); "Open a copy" uses the existing save-as path. Unit test in `worldhost` for the version comparison; UI test for the dialog.
2. **Unresolved edits (1–2 days).** `ChronicleEdits` resolution reports keys with no target; the chronicle editor lists them.
3. **Snapshots (1–2 weeks).** New `snapshot.rs` in `worldhost`: serialise the finished world's display fields (versioned, deflated); `ProjectFile.finished[].snapshot` points at an entry in a sidecar file or ZIP part (`.world` export already uses ZIP). Load path constructs a `World` that the tile server and exports accept. Tests: tiles and exports from a snapshot equal those from the live world.
4. **Geo-anchored edits (3–4 days).** Add `anchors: BTreeMap<String, [f32; 2]>` to `ChronicleEdits`, filled on save; a re-attach pass on mismatch.
5. **Docs.** SPEC §6.3 (history, replay) and §9.5 (Library): the version policy. The engineering rules in `docs/handoff/README.md` gain "an ENGINE_VERSION bump is user-visible: release notes say what changes in reopened projects".

## Acceptance criteria
- Opening a project saved by an older engine never silently changes it; the original file is untouched unless the user chooses otherwise.
- With snapshots on, a world saved under 0.13.1 opens under 0.14.x looking identical, and its book exports byte-identically.

## Decisions for the owner
1. **Snapshot by default?** Keeping finished worlds costs disk (tens of MB each) but makes them permanent. Recommended: on by default for finished worlds that have user edits, off otherwise.
2. **Before the 0.14.0 merge:** should Stage 1 (the warning) land *first*, so the owner's existing saved projects are protected from the continent-fix change? Recommended: yes; it is small and UI/host only.
