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

- Largest river held back by a deposit: 424 m³/s. On Earth the Santa Cruz (about
  300-1,200 m³/s) leaves Lago Argentino through moraines.
- Largest lake behind a deposit on these worlds: 18,700 km². This is no limit: plover has one of
  56,700 km² behind 70 m of outwash, with 5 m³/s leaving it.
- Rivers above 1,000 m³/s at twelve lakes still cross 20 m or more of deposit, but a rock sill
  downstream sets their level, so the river has nothing left to cut.
- Lakes cover 1.91 % of land (master 2.22 %).
- Master → branch: terminal moraines 29 → 28, outwash plains 117 → 68, braided rivers 176 → 193,
  fjords 133 → 134, finger lakes 330 → 276. 43 of the 49 lost outwash plains go because
  rivers cut more than nine tenths of their cells to the old bed (`detect.rs`).
- A river whose mouth a moraine buried usually reaches the sea beside it, so such moraines stay.

## Left to do

- A lake dammed above another spill point sends its river there for good.
- Hollows shallower than 5 m hold no lake and rivers cross them, as in hydrology.
- The 20 km are one width for all dams; real moraines range from hundreds of meters to 30 km.
- Steps of 30 to about 70 m where river sediment ends (`rivers::sediment`): 23 on the 18 worlds,
  20 of them on master too. One lies behind a dam that was cut only in the last pass.
