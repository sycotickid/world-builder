# Product review, round 3 (December 2026)

*Reviewed against master `6e11e49` (engine 0.14.1, SPEC v0.4.8) and the twelve open research PRs. Round 2 reviewed `0972cbf`; see [../round-2/README.md](../round-2/README.md). Docs only: nothing here is implemented.*

**Method:** read rounds 1–2 and proposals 19–26, `docs/audit/ui-audit-2.md`, `docs/audit/host-audit-3.md`, `docs/research/open-prs-review-guide.md`, the bodies of PRs #16 (R24) and #17 (R23), the continent-fix handoff, and the current `apps/ui` code where a claim needed checking. No app runs or screenshots this round.

| File | Covers |
|---|---|
| [shipped.md](shipped.md) | What shipped since round 2 and how it changes the experience |
| [research-prs.md](research-prs.md) | What each open research PR changes on screen, and a user-facing priority order |
| [../proposals/27-…](../proposals/27-release-notes-and-what-changed.md) to [31](../proposals/31-remembered-places.md) | New proposals 27–31 |

## Executive summary

**The engine moved again; the frame around it still has not.**

- **Shipped:** the continent fix (0.14.0) and the engine audit fixes (0.14.1), the R7 scorecard (developer-only), web crash recovery, an interruptible detail solve, host-opened file dialogs with path grants, bounded in-memory exports, and the zip 9 upgrade. Most of this is invisible or protective. The two changes a user can feel are **compact continents on long runs** (the owner's "spaghetti" complaint) and **a web map that no longer freezes for seconds** while a detail patch solves.
- **The risk round 2 named has happened.** Two engine bumps (0.13.1 → 0.14.0 → 0.14.1) reached master with no open-time version check ([25](../proposals/25-engine-upgrades-and-saved-worlds.md) stage 1). Every project saved before 0.14.0 now reopens as a different planet, silently. Twelve research PRs wait behind it; ten of them change world output again.
- **No experience proposal has started.** Of round 1's "Now" batch and round 2's 19–26, only 23 moved (partly, through the host audit). The default seed is still `terraforge`, the Debug layer group still ships, and the inspector still says "Strahler n".
- **The research PRs are mostly climate and ocean realism.** The most visible to users are rivers-first detail (#4) and the climate stack (#3 → #5 → #13). The tectonic group (#6, #8, #11, #12, #16, #17) makes long runs more Earth-like but lowers high ground at 400 Myr; that trade needs an owner decision, not just a gate check.
- **Two research PRs are safe for saved worlds:** #4 leaves world output unchanged and #2 is bit-identical by default. Everything else should wait for 25 stage 1 and ship as batched releases with notes ([27](../proposals/27-release-notes-and-what-changed.md)).

## Status of proposals

Legend: ✅ done · 🟡 partial · ⬜ not started.

| # | Proposal | Status | Note |
|---|---|---|---|
| 02 | Autosave, close guard | ⬜ | Unchanged. Still S1. |
| 03, 07, 08, 16 | Legend, layers, inspector, glossary | ⬜ | Debug group still in `lib/layers.ts:69`; "Strahler" at `InspectorPanel.tsx:85`. |
| 24 step 0 / 01a | Random seed, lit globe | ⬜ | `config.ts:115` still `seed: "terraforge"`. |
| 19 | Civilizations first-class | ⬜ | — |
| 20 | Chronicle voice and book layout | ⬜ | — |
| 21 | Wind, slope, watersheds | ⬜ | — |
| 22 | Phase F stage previews | ⬜ | — |
| 23 | Web responsiveness | 🟡 | The freeze is mostly gone (UI2-03, UI2-11). Left: a "refining terrain" signal, detail throughput on one worker, five-source reloads on every detail bump (HOST-26). |
| 25 | Engine upgrades and saved worlds | ⬜ | **Overdue**: 0.14.0 and 0.14.1 shipped without it. |
| 26 | World health card | ⬜, unblocked | R7 is on master. The open PRs move the aggregate down by up to 0.05 (see [research-prs.md](research-prs.md)). |

## New proposals (round 3)

| # | Proposal | Impact | Effort |
|---|---|---|---|
| 27 | [Release notes and "what changed" for engine updates](../proposals/27-release-notes-and-what-changed.md) | H | S |
| 28 | [Planet vital signs over time](../proposals/28-planet-vital-signs.md) | H | M |
| 29 | [An ocean view worth looking at](../proposals/29-ocean-view.md) | M | S–M |
| 30 | [Deep-time planets: age and climate-regime presets](../proposals/30-deep-time-presets.md) | M | S |
| 31 | [Remembered places: folders, recent projects, re-export](../proposals/31-remembered-places.md) | M | S–M |

## Roadmap (round 3)

### Now (about 2 weeks): stop the silent changes
| Order | Item | Why now |
|---|---|---|
| 1 | **25 stage 1** (version check, open a copy) + **27** (release notes) | Must land before any further world-changing merge |
| 2 | **02** autosave and close guard | Still the worst failure mode |
| 3 | **24 step 0, 07, 08** (defaults, hide Debug, plain inspector) | About three days together, first-impression wins |
| 4 | Merge **#4** (rivers-first detail) | Visible, and safe for saved worlds |

### Next (about 4–6 weeks): release A "Rivers and climate", then the frame
| Order | Item |
|---|---|
| 5 | Climate stack **#3 → #5 → #13** as one engine release with a note (27) |
| 6 | **03** legends (needed by 28, 29 and every new layer) |
| 7 | **19 slices 1–3, 20** (civilization roster; chronicle voice) |
| 8 | **28** vital signs; **30** deep-time presets; merge **#2** with them |
| 9 | **22, 24** stage previews and onboarding |

### Later: release B "Oceans and deep time", larger bets
- Tectonic group in the review guide's order (#12, #9, #8, #17, #11, #16, #6) as **one** engine release, after the owner decides the relief trade (decision 4).
- **29** ocean view with that release; **26** World health card once the baseline settles.
- **31** remembered places; 25 stages 2–3; 06, 17, 12, 13, 18, 15 as in round 2.

## Decisions only the owner can make

1. **Green-light the "Now" batch?** Still pending since round 2. Recommended: yes, starting with 25 stage 1 and 27.
2. **Hold world-changing research merges until 25 stage 1 ships?** Recommended: yes. #4 and #2 can merge any time.
3. **Batch research merges into two user releases** (A: rivers and climate; B: oceans and deep time) instead of one engine bump per PR? Recommended: yes; users see two changes, not twelve.
4. **Realism vs. dramatic mountains.** R23 alone cuts land above 2 km at 400 Myr from about 9 % to about 5 % and finished peaks to 4.8–6.3 km on the four test seeds; R24 and R9 lower high ground further. Accept as the default, or keep today's relief as the default and offer realism as an option? Recommended: accept realism, and add an "Alpine" preset (30) for users who want drama.
5. **Familiar seeds will look different** (for example beta's northern ice 62 → 7 %, terraforge's dry coasts). Accept, and refresh any screenshots and preset descriptions? Recommended: accept.
6. **Large igneous province markers** (#9 adds about 20 per 400 Myr): show by default, or hide behind a timeline filter? Recommended: hidden by default until 09's filters exist.
7. **Deep-time settings** (#2's tectonic CO₂, planet age, secular cooling): expert-only, or also as presets (30)? Recommended: both.
8. **Remember chosen folders across launches** (31)? It loosens the new path grants slightly. Recommended: remember folders the user picked, with a list to forget them; never remember single files outside the library.
9. **The scorecard as a guide, not a goal.** Several PRs lower the R7 aggregate while improving the physics. Judge PRs on the gates and the named targets rather than the aggregate? Recommended: yes; and in the app, World health shows bars and sentences, no aggregate (round-2 decision 5).
10. **Carried from round 2, still open:** civilizations names-only vs. traits (recommended names-only); snapshots of finished worlds by default (recommended for worlds with edits); where people packs live; whether the web build is a public front door (if yes, finish 23 next).
