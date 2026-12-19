# Game producer review, round 2: pipeline, pacing and version churn

## The loop, updated
```
 Setup ──► Run history ──► Pick ──► Finish (stage previews: 22) ──► Reveal + World health (26)
   ▲  homelands (19)                                                    │
   └── Fork / Continue ◄── Explore (layers incl. wind/slope/watersheds: 21)
                              │        Peoples roster (19) · Chronicle (20)
                              └──► Export / Book / Save (autosave: 02; version-safe: 25)
```
The compute beats got faster (Ultra perf pass) and richer (volcanism, detail rivers, chronicle). The *staging* beats are still missing: anticipation (24), spectacle during finish (22), payoff (reveal, 26), and "next thing to try" (tour, 24).

## Feel and juice: status of round-1 table
| Moment | Round 1 proposal | Status |
|---|---|---|
| Place a seed | ripple, animated plate preview | not started |
| Run history | event "pop" and toasts | not started |
| Finish world | stage previews, glide, world card | not started → [22](../proposals/22-phase-f-stage-previews.md) |
| Scrub timeline | snap to markers | not started (keyboard scrub shipped) |
| Detail tiles | "refining terrain" signal | not started → [23](../proposals/23-web-responsiveness.md) step 5 |
| Chronicle play | era title card | not started |
| Export done | Open file / Show in folder | not started |

## Pipeline: the research cycle creates a release-management problem
Research PRs each bump the engine version (0.14.0, 0.14.1, 0.15.x). That is the right engineering rule, but from a producer's chair it is a live-ops change to every saved project:
- **Treat an engine bump like a content patch.** Each merge carries a player-facing note ("Continents now stay compact over billions of years. Projects saved before 0.14.0 will look different when reopened."). Add a `docs/CHANGELOG-USER.md` and show the latest note once after an update.
- **Ship the open-time version check first** ([25](../proposals/25-engine-upgrades-and-saved-worlds.md) stage 1). It's small and decouples science progress from user trust.
- **Batch engine bumps into releases** rather than shipping each merge: 0.14 (continent + audit), then a 0.15 "climate and rivers" release (R12/R14 when the owner approves), so users see two changes, not six.

## Scope triage for the next cycle
| Keep (in scope) | Defer | Cut or park |
|---|---|---|
| 25 stage 1, 02, 19 roster, 20, 24 defaults, 03, 07 | 06 recipes, 17 navigation, 12 home, 13 identity | 15 touch-up brushes (L; revisit after 22/24) |
| 22, 24 tour, 21, 23 | 18 photo mode (after 26) | Debug layers in production |

## Risks
- **Two big UI efforts colliding:** 17 (workflow navigation) restructures the left panel; 19 adds a Peoples panel and 24 adds tour anchors. Build 19/24 with `data-tour` anchors and lazy panels that can move when 17 lands, rather than waiting for 17.
- **Web parity:** stage previews (22) and wind (21) add worker traffic; schedule 23 before or with them for the web build.
- **Determinism:** 19 and 20 must stay display-only or bump the version deliberately; 21 and 22 are pure functions of the world and need tile parity tests.
