# What shipped since round 2

Round 2 reviewed `0972cbf`. Master is now `6e11e49`, engine 0.14.1.

| Change | Commit | What a user notices |
|---|---|---|
| Continent coherence (engine 0.14.0) | `cfce228` | Long runs keep compact continents |
| Engine audit fixes (0.14.1) | `58e3501` | Small output changes; another engine bump |
| Host audit 1–2 and UI audit 2 | `71786b6`, `6bc3a20` | The web build recovers from a crash cleanly |
| R7 Earth-likeness scorecard | `2c16794` | Nothing yet (developer tool) |
| zip 9 upgrade | `1a6c203` | Nothing |
| Host audit 3 | `6d74a3f` | A responsive web map; host-opened dialogs; clear export limits |

## Continent fix and audit fixes (0.14.0, 0.14.1)

**Better:** worlds run past about 1 Gyr no longer "spaghettify" into thin ribbons. Cratons survive, rifts no longer shave slivers, and idle mountain belts relax. Continent fatness on a 3 Gyr test run went from about 0.33 to 0.50–0.62. Long runs are now worth doing, which makes the deep-time work in the research PRs (#2, #8, #17) meaningful to users.

**Worse, through no fault of the fix:** both bumps change world output, and nothing reads the stored `engineVersion`. A project saved under 0.13.x reopens as a different planet: coastlines, rivers, towns and regions move, and chronicle renames and notes keyed to settlements or regions can attach to other places or vanish. Nobody is told. This is the scenario [25](../proposals/25-engine-upgrades-and-saved-worlds.md) was written to prevent; it is now live for any project saved before December 19.

## Interruptible detail solve (UI2-03, UI2-11, HOST3-05)

On the web, a detail patch used to solve in one block of up to several seconds; pans got no tiles and inspect clicks waited. Now:
- a solve never starts mid-gesture (400 ms quiet window after each map move);
- a request that arrives mid-solve waits at most one solver iteration, then the patch resumes later;
- visible tiles are served first (LIFO), on desktop as well;
- turning "Detailed mountains" off, or switching worlds, stops the running solve at once.

**Experience:** the map feels like a map again while mountains refine. This delivers the core of [23](../proposals/23-web-responsiveness.md) without a second worker. **Caveats:** the fast path needs cross-origin isolation (a shared buffer); without it the old behavior remains. Detail still competes with tiles on one worker, there is still no "refining terrain" signal, and each detail update reloads every visible tile of five sources (HOST-26), which shows as a brief flicker.

## Host-opened dialogs and path grants (HOST-35)

The desktop host now opens save, open and folder dialogs itself and only writes or reads paths the user picked. **Experience:** the dialogs look the same; the app is safer to distribute. **Side effects:**
- grants are in memory only, so after a restart any remembered path (a future "recent projects" list, "re-export to the same place" in [06](../proposals/06-export-presets.md)) must be picked again unless it is inside the library folder ([31](../proposals/31-remembered-places.md));
- the desktop dialogs have not been exercised in a GUI; **check export and open once before the next release.**

## Web crash recovery and save safety (UI2-01, -02, -05, -06)

After a web engine crash the UI now resets cleanly, shows a message, and no longer overwrites an older library entry when saving. Save waits for pending annotation edits. Repeated crashes stop with "Reload the page" instead of looping. **Experience:** fewer ways to lose work on the web, though autosave ([02](../proposals/02-autosave.md)) is still missing.

## Bounded exports (HOST3-01, HOST-13, HOST-20)

A very large history frame or animation on the web now fails with the standard "too large" message instead of crashing the engine. Posters and heightmaps use less memory. **Experience:** fewer crashes on big exports; the error should say what size would work (a small follow-up for [06](../proposals/06-export-presets.md)).

## zip 9 upgrade

Clears six RustSec advisories. `.world` bundles and tile archives are byte-identical. No user-visible change; it matters only for distributing the app.

## R7 scorecard

Measures Earth-likeness in about 50 metrics with an aggregate (master mean 0.872 at 400 Myr). Developer-only. It unblocks [26](../proposals/26-world-health-card.md), and it is now the yardstick every research PR reports against.
