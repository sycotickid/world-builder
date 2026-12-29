# Handoff: no lakes on ice sheets (`feature/lakes-on-ice`)

## Status

PR against `master` 2dac2a8 (0.16.24), engine 0.16.24-ice1, SPEC v0.4.39 (§6.7 item 7), goldens blessed.

- **Fault.** Where no month thaws, potential evapotranspiration is 0, so the water balance let all
  precipitation run off as water. Lake evaporation is 0 there too, so every low of the bed overflowed
  and became an open lake. The lake code never looked at `Climate::ice_thickness`. Biomes test for
  lakes before ice, so the maps, exports and labels showed these lakes too.
- **Fix.** `hydro/ice.rs`: what falls on ice leaves at its margin, as meltwater or as icebergs. Ice fills
  the lows of its bed, so lakes stand only on the ice-free part. Rivers that meet ice run beneath it.
- **Terrain and climate are left alone.** Outlet breaching works on the ground without ice, as before.
  An earlier version let the ice stop it: beds and ice then stood higher in the second climate pass,
  and small-ocean worlds cooled (six of seven, by up to 1.7 °C, and one fresh world by 1.95 °C).
- **Why the ice spreads over all lower neighbors.** With one steepest path per cell, single margin cells
  got up to 121,000 m³/s, more than all of Antarctica loses.

## What changed downstream

| Reads | Before | Now |
|---|---|---|
| Rivers, river lines, trunk valleys | ran over the ice | end at the ice and start again at its margin |
| `runoff_mm` | all precipitation on ice | 0 on ice; includes meltwater at the margin (`melt_mm` is that part) |
| Karst, denudation, relief | `runoff_mm` | the cell's own runoff (`local_runoff_mm`), so meltwater does not dissolve or grade the ground |
| Biomes, population, labels, exports | lakes on ice | ice |
| Fjords and ice troughs | stopped at lakes on the ice and their rims | cut through, so 0.01 to 0.1 % more of the planet is sea |

## Measured (Draft, 400 Myr, seeds frost301–312, not used before)

Lake share of the planet (%), and worlds above 1 %:

| Ocean share | Worlds | Before | After | Above 1 %, before | After |
|---|---|---|---|---|---|
| default | 12 | 0.309 | 0.306 | 0 | 0 |
| 0.42 | 6 | 0.962 | 0.914 | 4 | 2 |
| 0.2 | 6 | 0.975 | 0.807 | 3 | 1 |
| 0.05 | 6 | 1.215 | 1.089 | 5 | 2 |

Criteria, written before the code:

1. *No lake on ice or never-thawing ground:* met with a sea, 1,050 cells before and 0 now. Without a sea
   one cell of 47 is left (juniper, 200 Myr): water standing over thin ice.
2. *Closed budget:* met. Runoff on ice = meltwater + calving to 1e-9, and water given to the ground =
   flow to the sea + lake losses to 1e-7.
3. *Worlds without ice unchanged:* met, bit for bit, on five worlds with more sunlight (1,600 and
   1,800 W/m²).
4. *At most 30,000 m³/s at one margin cell:* **missed on 4 of 18 small-ocean worlds** (31,400 to
   58,500 m³/s). Their sheets cover 13 to 35 % of the planet, against 3 % for Antarctica. Default worlds
   reach 6,500 m³/s. The largest river mouth of default worlds changes by at most 2.2 % (limit 5 %).
5. *Lakes in front of the ice:* kept, 49 on 12 default worlds (54 before) and 1,130 on 18 small-ocean
   worlds (1,100 before).
6. *No climbing rivers or cycles:* `validate_hydro` passes on every world.
7. *Default worlds:* lakes −0.003 ± 0.002 points, temperature identical, land −0.014 ± 0.004 points,
   scorecard 0.942 → 0.941, 0.960, 0.848 → 0.866 and 0.866 (400 Myr, Standard).

± is one standard error. Earth validation: land runoff 285 → 273 mm/yr (observed about 270), runoff ratio
0.41 → 0.39 (observed 0.30–0.40), since Antarctica's icebergs are no longer rivers.

Worlds for the open decision on the 1 % lake limit (limit, seed and test unchanged):

| World | Before (%) | After (%) |
|---|---|---|
| ocean 0.05, 200 Myr: juniper (the test's world) | 0.941 | 0.748 |
| lark1, lark2, lark3 | 0.856, 0.445, 1.686 | 0.766, 0.241, 1.761 |
| lark4, lark5, lark6 | 1.428, 1.277, 0.829 | 1.211, 1.039, 0.694 |
| no ocean, normal sunlight, juniper, 60 Myr | 1.014 | 1.008 |
| no ocean, normal sunlight, juniper, 200 Myr | 1.266 | 1.212 |

lark3 gains lakes because the ice now sends its meltwater elsewhere: its largest closed lake receives 79,700
instead of 69,900 m³/s and grows by 232,000 km².

## Left out

- Melt ponds, lakes under the ice, and lakes that ice dams above the spill level of the ground.
- Melt over the whole ablation zone: all of it appears at the margin.
- Ice sublimation on planets with a sea.
- Rivers under the ice follow the bed, not the pressure of the ice.
- In the detail, the drainage weight of a cell stops at 6 (about 2,400 mm/yr), so rivers at a large ice
  margin are drawn narrower than their discharge.

## Checks

- Twenty-two deliberate faults in the new code are all caught, two of them (meltwater counted as local
  runoff in karst and in denudation) only by the golden hashes.
- `earth_climate` (ignored by default) passes. The change to `runoff_mm` moves only its runoff ratio.
- The helper `worst_climb` in `hydro/tests.rs` and `validate_hydro` compare the water going into the ice
  with the water coming out, as the bed under ice may rise and fall. No limit or seed changed.
