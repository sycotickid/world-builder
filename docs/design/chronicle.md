# Chronicle view — design

Status: **implemented** (engine 0.12.x, SPEC v0.4.4 §6.10.1, §7.5, §8). Replaced the ChronicleDrawer.

## Decisions so far
| Topic | Decision |
|---|---|
| Purpose | Written history and map-driven era explorer, **equal weight, kept in sync** |
| Layout | **Docked panel** beside the normal map (resizable; collapses to a strip) |
| Depth | Own **chronicle detail** setting Low / Medium / High / Extreme, independent of the population tier |
| Content focus | **Settlements & ruins**, **migrations & routes**, **geology & climate events** tied to the human story. Cultures/peoples are background only (used for naming, not a focus) |
| Voice | **In-world historian** prose |
| Span | **Human era**, opened by a short **geological backdrop** preface (how the continents, ranges, seas and ice ages came to be, from the plate history) |
| Map sync | **Era snapshots** (settlements, ruins, routes, coastline at that sea level, ice extent), **fly-to** on event click, **animated migrations** |
| Editing | **Rename & annotate**: renames of places, eras, events and migrations propagate to map labels, inspector and exports; free-text notes per entry. Prose itself is regenerated from the data, not hand-edited |

## Proposed panel layout
1. **Era ribbon** (top): human-scale axis (kyr BP → present), eras as coloured bands, event ticks (climate, geology, founding/abandonment, migration). Scrubbing sets the map to that moment.
2. **Chronicle text** (body): preface, then one chapter per era. Each chapter: historian prose, then a compact "Events" list. Place/event names are links.
3. **Footer controls**: play/pause migration animation, speed, "follow text" toggle (map follows the chapter being read), export (Markdown / JSON).

## Detail tiers (chronicle detail setting)
| Tier | Content |
|---|---|
| Low | Preface + 3–6 global eras, a paragraph each; era snapshots |
| Medium | + settlement founding/abandonment, ruins, major routes; climate/geology events linked to them |
| High | + regional chapters, named migrations with paths, route rise and fall, event log |
| Extreme | + settlement lineages (colony-of), per-event causes chains, era-appropriate older name forms |

Higher tiers need richer population output; a tier above the population tier would run the extra bookkeeping it needs (cost noted in setup).

## Answers (round 3)
1. Panel docks on the **right**.
2. Era snapshots include past **population density as a heat map**.
3. Migrations animate **era by era**.
4. Export a **printable history book** (PDF) with era maps, **grouped by region / civilization** (plus Markdown + JSON).
5. Geological backdrop events **link to the plate-history timeline** (jump to that Myr frame).
6. **Keep language drift**: older eras use older name forms (Extreme).

Status: approved for implementation.

## Civilizations are user-replaceable (clarification, 2026-12-19)
Cultures/civilizations are not a *content* focus because the user will mostly replace them with their own. They are therefore first-class, replaceable entities:
- Stable id per civilization; it is the grouping key for regional chapters and the history book.
- Rename a civilization and supply its own name list or naming style; names attributed to it (settlements, routes, eras) regenerate from those names deterministically. Stored as project overrides; simulation output never changes.
- Free-text description/notes per civilization, quoted by the prose and the book.
- Merge two generated civilizations (split is a nice-to-have).
- The (renamed) name is used everywhere: prose, PDF book, map labels, inspector, exports.

Implemented: stable key `c:<root culture id>`; rename, description (quoted as “Of them it is written”), own place-name list (a letter chain trained on it generates further names) or a built-in naming style, and merge. Route names follow their settlements; era and migration names that contain the people’s name are rewritten. Split is not implemented.

## Polish pass (2026-12-19)
- **Names are never numbered.** Generated names come from a letter chain trained on the civilization's list *blended* with its built-in language (more syllable variety), plus head/tail compounds of the user's names; look-alikes (shared 5-letter prefix, or small edit distance) are rejected first, and only in a pinch does a sparing "Upper/Nether/High/Little" qualifier appear. The same holds for region names.
- **Events are summarised.** Each era and chapter section carries `summary` (prose: where and from where the lesser towns rose, ruins, droughts and pestilences, drowned land bridges, lineages, peoples spreading) and `notable` (at most 10 per era, 5 per section: collapses, migrations, landfalls, the world's turns of climate, the first land bridge, a few lineages, ruins and ills). The full log is the book's and Markdown's **Appendix: The Annals**, per civilization, and a collapsible list in the panel. Causes are folded into prose ("…, in the wake of the cold"; `ChronEvent.after`).
- **Backdrop** events of one kind that follow each other are merged; the book and Markdown tell the backdrop as three short prose sections (gathering and sundering, mountains, freezes) instead of a dated list; the last million years read "in the recent past".
- "The Age of the X" is lowercased inside a sentence (engine plain text and the panel alike).
- The era heat map colours each density by its rank among the snapshot's populated cells (an equalised log scale, lighter alpha), so dense present-day land no longer saturates; the per-pixel snapshot lookup is cached per sampler, and the book renders maps in 32-row bands.
