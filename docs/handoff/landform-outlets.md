# Handoff: rivers and lakes that agree with the finished ground (`feature/landform-outlets`)

## Status

PR against `master`, engine 0.16.17, SPEC v0.4.28 (§6.7 "Outlet breaching", §6.8b "Rivers and
lakes afterwards"). R25 (PR #21) takes 0.16.16.

- **Cause.** The landforms stage patched the flow graph it was given. Moraines and outwash buried
  the outlets of lakes, the lakes kept their old level, and the valley between lake and dam was
  filled up. Lake outflows were never updated.
- **Fix.** `landforms/rivers.rs::settle` routes the finished surface with the hydrology code
  (`hydro::reroute`). A dammed lake rises to its lowest spill point. `basins::resolve` leaves the
  valley behind a dam open instead of filling it. Rivers stay in their channels where these still
  run downhill (`lakes::route_in_channels`). The old repair pass (`edit::finalize`) is gone.
- **Glacial dams.** `cut_dams`: a river cuts moraine and outwash from the downstream end at the
  model's celerity for soft sediment (`K_SOFT`), for the time since the ice left. It gets through or
  the dam holds.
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

## Left to do

- **Long outwash trains on great rivers.** On 3 of 19 worlds, 70 m of outwash still holds back a
  river of 18,000–27,000 m³/s (lr-4, lr-5, basalt7), on two of them behind a lake of about
  130,000 km². The outwash model lays its load over up to 8 cells without asking whether the river
  could carry it away, and a cut from the far end takes longer than the ice has been gone.
- A lake dammed above another spill point sends its river there for good.
- Hollows shallower than 5 m hold no lake and rivers cross them, as in hydrology.
