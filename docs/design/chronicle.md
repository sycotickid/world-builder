# Chronicle view — design draft (for approval, not implemented)

Status: draft from Q&A with the user, 2026-12-18. Replaces the current ChronicleDrawer once approved.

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

## Open questions (next round)
1. Is the docked panel on the left (replacing the tool tabs while open) or right side?
2. Should era snapshots also show past **population density** as a heat layer, or only settlements/routes?
3. Animated migrations: play the whole human era as one animation, or per era?
4. Exports: is Markdown + JSON enough, or do you want a printable/PDF "history book" with era maps?
5. Should geological events in the backdrop link to the plate-history timeline (jump to that Myr frame)?
6. Language drift (older name forms) at Extreme: keep, or drop since cultures aren't a focus?
