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
  sediment (`K_SOFT`), for the time since the ice left. Every dam cell counts as 20 km wide
  (`DAM_WIDTH_M`), whatever the mesh, so the threshold is 100-400 m³/s at Draft, Standard and High.
  `Trace::preglacial_bed` is the ground under the deposits; a cut never goes below it, also where
  a megaflood already took the deposit. `Trace::moraine` and `outwash` stay as laid, because the
  valley is narrower than a cell; `Trace::cut_dam` holds the depth of the cut.
- **Order.** Rivers cut right after the ice (so no sediment piles up behind a dam that will go),
  and again on the finished ground. `basins::resolve` fills pits only after that. It leaves the
  valley open where a deposit dams an existing lake and on former ice-sheet beds, and fills the
  others to their spill level: 1,127 cells on 14 worlds, 45 of them by more than 30 m, at most
  132 m.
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

## Dams, final rule (14 worlds nobody had used, on R25)

Eight Standard at 400 Myr, two Standard at 1500 Myr, one High, three Draft.

- Largest river held back by a deposit: 424 m³/s. Largest lake behind one: 18,700 km².
  On Earth the Santa Cruz (about 300-1,200 m³/s) leaves Lago Argentino through moraines.
- Rivers above 1,000 m³/s at nine lakes still cross 20 m or more of deposit, but a rock sill
  directly downstream sets their level, so the river has nothing left to cut.
- Lakes cover 1.99 % of land (master 2.30 %).
- Master → branch: terminal moraines 21 → 21, outwash plains 91 → 87, braided rivers 144 → 144,
  fjords 102 → 103, finger lakes 267 → 223.

## Left to do

- A lake dammed above another spill point sends its river there for good.
- Hollows shallower than 5 m hold no lake and rivers cross them, as in hydrology.
- The 20 km are one width for all dams; real moraines range from hundreds of meters to 30 km.
- Steps of up to 60 m where river sediment ends (`rivers::sediment`, at most 60 m): 16 on
  the 14 worlds, 14 of them on master too. One lies behind a dam that was cut only in the last pass.
