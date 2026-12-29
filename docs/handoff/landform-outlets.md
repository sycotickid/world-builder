# Handoff: rivers and lakes that agree with the finished ground (`feature/landform-outlets`)

## Status

PR against `master`, engine 0.16.17, SPEC v0.4.28 (§6.7 "Outlet breaching", §6.8b "Rivers and
lakes afterwards"). Based on master 8a72e6b with R25 (engine 0.16.16).

- **Cause.** The landforms stage patched the flow graph it was given. Moraines and outwash buried
  the outlets of lakes, the lakes kept their old level, and the valley between lake and dam was
  filled up. Lake outflows were never updated.
- **Fix.** `landforms/rivers.rs::settle` routes the finished surface with the hydrology code
  (`hydro::reroute`). A dammed lake rises to its lowest spill point. Rivers stay in their
  channels where these still run downhill (`lakes::route_in_channels`). The old repair pass
  (`edit::finalize`) is gone.
- **Glacial dams.** `cut_dams`: a river cuts moraine and outwash at the model's celerity for soft
  sediment (`K_SOFT`), for the time since the ice left. Every dam cell counts as 20 km
  (`DAM_WIDTH_M`), whatever the mesh, so the threshold is 100-400 m³/s at Draft, Standard and High.
  `Trace::preglacial_bed` is the ground under the deposits; a cut never goes below it, also where
  a megaflood already took the deposit. `Trace::moraine` and `outwash` stay as laid, because the
  valley is narrower than a cell; `Trace::cut_dam` holds the depth of the cut.
- **Order.** Rivers cut right after the ice (so no sediment piles up behind a dam that will go),
  and again on the finished ground. `basins::resolve` fills pits only after that. It leaves the
  valley open where a deposit dams an existing lake and on former ice-sheet beds, and fills the
  others to their spill level: 1,420 cells on 18 worlds, 69 of them by more than 30 m, at most
  134 m.
- **Hydrology.** Cutting and re-routing run until nothing is left to cut
  (`MAX_BREACH_PASSES = 20`; 65 worlds needed at most 8 rounds).
- `validate_hydro` now also checks the climb limit and every lake's outlet and outflow.

## Which steps raised outlets (master, 19 Standard worlds)

136 open lakes had an outlet raised by more than 0.5 m. Share of the raised meters: moraines 67 %,
outwash 21 %, the pass that fills pits 12 %. River deposits: 0.1 % of the crests rivers climbed.

## Options compared (16 Standard seeds, 400 Myr)

| | Master | Lake rises, no cut | Equilibrium depth cut again | Chosen |
|---|---|---|---|---|
| Hollows > 5 m without a lake, per world | 4.3 | 0 | 0 | 0 |
| Lakes per world | 312 | 312 | 251 | 312 |
| Lakes, share of land | 2.05 % | 2.08 % | 1.44 % | 2.02 % |

The third option uses the rule for old lakes and drains 30 % of the lake area. The second
lets a moraine hold back rivers of up to 59,000 m³/s.

The table is from the first version of this PR, whose cut took longer on larger cells.

## Dams, final rule (18 worlds on R25)

14 worlds that nobody had used (ten Standard, one High, three Draft), plus marsh, gannet, condor and
pelican at Standard from the review.
Deposits that rose out of the sea are included.

- Largest river held back by a deposit: 424 m³/s. The threshold is right only to an order of
  magnitude. Lago Argentino lies on the other side of it: moraines still hold the lake although the
  Santa Cruz carries about 730 m³/s on average (23 km³/yr; from a search summary, source not opened),
  and the model would cut through them. 300-1,200 m³/s is the river's seasonal range.
- Largest lake behind a deposit on these worlds: 18,700 km². This is no limit: plover has one of
  56,700 km² behind 70 m of outwash, with 5 m³/s leaving it.
- Rivers above 1,000 m³/s at twelve lakes still cross 20 m or more of deposit, but a rock sill
  downstream sets their level, so the river has nothing left to cut.
- Lakes cover 1.91 % of land (master 2.22 %).
- Master → branch: terminal moraines 29 → 28, outwash plains 117 → 68, braided rivers 176 → 193,
  fjords 133 → 134, finger lakes 330 → 276. 43 of the 49 lost outwash plains go because
  rivers cut more than nine tenths of their cells to the old bed (`detect.rs`).
- Rivers leave buried mouths. In the review's worlds, moraines buried 122 of 136 mouths of at least
  500 m³/s by 20 m or more. The river then reaches the sea elsewhere, mostly 50-130 km away (longest
  308 km), and never over ground higher than the moraine it avoided. It moves at once and for good,
  and the moraine stays.

## Still open

- Material that rivers cut from dams never reaches the sediment budget: 20-45 % of the glacial
  deposits. The review measured 125,600 km³ on sextant and 302,272 km³ on hazel (Standard), against
  13,514 and 25,388 km³ of river deposits (engine 0.16.17; SPEC §6.8b has newer figures). The volume is overstated, because `cut_dams` lowers the
  whole cell although the valley is narrower. Fix it together with the fine drainage surface.
- A lake dammed above another spill point sends its river there for good.
- Hollows shallower than 5 m hold no lake and rivers cross them, as in hydrology.
- Not calibrated: the 20 km of deposit (one width for all dams, while real moraines range from
  hundreds of meters to 30 km, and counted once per cell, so a long outwash train is cut like a single
  ridge), `K_SOFT` for moraine, the 500 mm/yr of runoff that turn discharge into an area (`area_of`),
  and the nine tenths above which an outwash plain is dropped.
- Steep drops where river sediment ends (`rivers::sediment`). A drop is the difference between the
  water surfaces of a river cell and the next cell downstream, both on land. Counted are rivers of
  at least 1,000 m³/s with a drop of 30 m or more that is at least 30 m larger than between the same
  two cells before the stage, on a cell the stage raised by 20 m or more. The 18 worlds have 23
  (master: 573). 19 are as steep on master, within 2 m. Four are new or steeper (master in
  brackets): umber cell 156464, 104 m (1 m), 1,535 m³/s; condor 17316, 71 m (1 m), 2,060 m³/s;
  condor 17693, 65 m (32 m, into another cell), 3,306 m³/s; thistle Standard 115534, 41 m (21 m),
  2,922 m³/s. The first three lie directly above a dam that was cut. The count leaves out 14 drops
  with 20 m or more of sediment on cells the stage did not raise that much, mostly because glaciers
  lowered them. Three of these are steeper than between the same two
  cells on master: gannet 3234, 59 m (0 m), 3,749 m³/s;
  umber Draft 6498, 61 m (28 m), 12,862 m³/s; isthmus 28900, 465 m (272 m), 1,315 m³/s.
  Five more rivers now go down a glacial step that they avoided on master (isthmus 140312, 165 m;
  caraway 13512, 184 m; marsh 15856, 173 m; thistle Standard 18723, 56 m; bramble High 596800, 84 m).
- A dam width of 30 km instead of 20 also passes every test, because the test allows a threshold
  anywhere between 100 and 400 m³/s.
- Umber Draft 6498 and isthmus 28900 are glacial steps in rock, not routing or cutting faults. Isthmus 28900 stands at 562 m
  on both (bed 530 m plus 32 m of sediment) above a trough the ice carved to 56 m. On master, 194 m of
  moraine and outwash held a lake in the trough at 291 m; a river of 1,927 m³/s now cuts them, and the
  lake stands at 97 m, the height of the rock below. Umber Draft 6498 is cut 40 m, down to its bed at
  804 m. The lake below it falls from 813 to 743 m, because 70 m of outwash at its outlet are cut to
  the rock.
