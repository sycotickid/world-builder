# Application PM review, round 2

Findings carry IDs R2-P#, with evidence on master `0972cbf` and a proposal link. Severity as in round 1: **S1** blocks or loses work, **S2** major friction, **S3** polish. Round-1 findings P1–P44 that remain open are tracked through the proposal status table in [README.md](README.md), not repeated here.

## Civilisations

| # | Finding | Sev | Evidence | Proposal |
|---|---|---|---|---|
| R2-P1 | No list of civilisations anywhere; the only way to edit one is to find its link in the chronicle text | S2 | `ChroniclePanel.tsx:282` `EntryEditor` is the only civilisation UI | [19](../proposals/19-civilisations-first-class.md) |
| R2-P2 | Naming styles are shown as "Style 1…N", with no samples | S2 | `ChroniclePanel.tsx:352-357` | [19](../proposals/19-civilisations-first-class.md) |
| R2-P3 | Spawn points are anonymous; no way to name one's own peoples before the run | S2 | `sections.tsx:597-601` "Spawn #n"; `Spawn` in `config.ts:77` | [19](../proposals/19-civilisations-first-class.md) |
| R2-P4 | No import/export of civilisation edits across projects | S2 | `ChronicleEdits` lives only in the project file (`store.rs` `chronicle`) | [19](../proposals/19-civilisations-first-class.md) |
| R2-P5 | Civilisations have no colour; map regions and book parts aren't tied together visually | S3 | `regions` layer colours by region | [19](../proposals/19-civilisations-first-class.md), [11](../proposals/11-colour-blind-palettes.md) |
| R2-P6 | Merge without split or unmerge from a list | S3 | `CivilizationEdit.merge_into` only | [19](../proposals/19-civilisations-first-class.md) |

## Chronicle and book

| # | Finding | Sev | Evidence | Proposal |
|---|---|---|---|---|
| R2-P7 | Event templates are present tense inside past-tense prose | S2 | `chronicle/mod.rs:621,642,663,966`; `backdrop.rs:152`; mixed in `mod.rs:1188` | [20](../proposals/20-chronicle-voice-and-book-layout.md) |
| R2-P8 | Every region chapter starts a new page with a full-width map; short chapters leave half-empty pages | S2 | `book.rs:664-665` (`heading(.., true)`, `map(.., width(), ..)`), `ensure()` breaks on overflow | [20](../proposals/20-chronicle-voice-and-book-layout.md) |
| R2-P9 | Chronicle still opens only from the top bar, with a disabled tooltip that doesn't say why | S3 | `TopBar.tsx:56` | [14](../proposals/14-chronicle-polish.md) items 3, 5 |

## Spec parity

| # | Finding | Sev | Evidence | Proposal |
|---|---|---|---|---|
| R2-P10 | Wind, jet streams, ocean currents, slope, watersheds, boundary types and hotspots are in SPEC §7.2 but not in the layer list; Debug layers are | S2 | `lib/layers.ts` vs SPEC §7.2 | [21](../proposals/21-spec-layers-wind-slope-watersheds.md), [07](../proposals/07-layers-panel.md) |
| R2-P11 | Phase F progress has no stage previews (SPEC §9.3, §2.1) | S2 | `PhaseFProgress.tsx` | [22](../proposals/22-phase-f-stage-previews.md) |
| R2-P12 | Web: detail patches solve on the engine worker; tiles and inspector stall for seconds | S2 | `docs/WEB.md` known gaps; SPEC §7.4 "one patch per idle tick" | [23](../proposals/23-web-responsiveness.md) |

## Onboarding

| # | Finding | Sev | Evidence | Proposal |
|---|---|---|---|---|
| R2-P13 | The app still opens on Setup step 1 with a fixed seed | S2 | `config.ts:115` `seed: "terraforge"` | [24](../proposals/24-onboarding-first-world.md) |
| R2-P14 | Nothing explains the two-phase model (run history → pick → Finish world here) | S2 | No copy in `TimelinePanel.tsx` between history and finish | [24](../proposals/24-onboarding-first-world.md) |
| R2-P15 | Empty states don't teach (timeline "No history yet", disabled Chronicle) | S3 | `TimelinePanel.tsx`, `TopBar.tsx` | [24](../proposals/24-onboarding-first-world.md), [16](../proposals/16-glossary-and-help.md) |

## Data safety

| # | Finding | Sev | Evidence | Proposal |
|---|---|---|---|---|
| R2-P16 | **Saved projects are replayed by the current engine with no version check**; engine bumps silently change worlds and can detach renames, notes and pins | **S1** | `store.rs` `ProjectFile.engine_version` written, never read; `store::replay` | [25](../proposals/25-engine-upgrades-and-saved-worlds.md) |
| R2-P17 | Still no autosave or close guard (round-1 P1) | **S1** | only `workspace.ts` annotation flush on `beforeunload` | [02](../proposals/02-autosave.md) |

## Realism visibility

| # | Finding | Sev | Evidence | Proposal |
|---|---|---|---|---|
| R2-P18 | The R7 scorecard, shape metrics and Earth climate harness are invisible to users | S3 | `scorecard.rs` is examples/tests only and `cfg(not(wasm32))` | [26](../proposals/26-world-health-card.md) |

## Consistency

| # | Finding | Sev | Evidence | Proposal |
|---|---|---|---|---|
| R2-P19 | Inspector still shows codes ("Strahler n", "Soil class n") | S3 | `InspectorPanel.tsx:85,100` | [08](../proposals/08-inspector-plain-language.md) |
| R2-P20 | Engine version is shown in the top bar but nowhere explains what a version change means for a project | S3 | `TopBar.tsx:64` | [25](../proposals/25-engine-upgrades-and-saved-worlds.md) |

## Good changes since round 1 (keep)
- Race fixes around world switching, scrubbing and annotation saves, with regression tests (`timeline/race.test.ts`, `labels/race.test.ts`).
- Accessibility: labelled sliders and selects, keyboard-operable timeline, modal focus management, `aria-pressed` and progress bars.
- Persisted UI prefs (`lib/prefs.ts`) — the right place for the onboarding tour state (24) and future palette choice (11).
- An in-app confirm dialog (UI-28) — reuse it for preset replacement (04) and the engine-version prompt (25).
- Lazy-loaded heavy panels — follow the same pattern for the Peoples panel (19).
