# Handoff: no lakes on ice sheets (`feature/lakes-on-ice`)

## Status

PR against `master` ca8903b (0.16.25), engine 0.16.25-ice2, SPEC v0.4.38 (§6.7 item 7), goldens blessed.

- **Fault.** Where no month thaws, potential evapotranspiration is 0, so the water balance let all
  precipitation run off as water. Lake evaporation is 0 there too, so every low of the bed overflowed
  and became an open lake. The lake code never looked at `Climate::ice_thickness`. Biomes test for
  lakes before ice, so the maps, exports and labels showed these lakes too.
- **Fix.** `hydro/ice.rs`: the runoff of iced ground (precipitation after evaporation) leaves at the
  margin, as meltwater or as icebergs. Ice fills the lows of its bed, so lakes stand only on the
  ice-free part. Rivers that meet ice run beneath it.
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
| Detailed river tiles and high-detail regions | channels on the ice | none on the ice; a river below it carries its meltwater |
| Exported lines, former rivers, karst towers | ran to the center of an iced cell; counted iced cells; counted meltwater | end at the edge of the ice; skip iced cells; count local runoff |
| Fjords and ice troughs | stopped at lakes on the ice and their rims | cut through, so 0.01 to 0.1 % more of the planet is sea |

## Measured (0.16.25, Draft, 400 Myr, seeds frost301–312, not used for the design)

Lake share of the planet (%), and worlds above 1 %:

| Ocean share | Worlds | Before | After | Above 1 %, before | After |
|---|---|---|---|---|---|
| default | 12 | 0.505 | 0.492 | 1 | 1 |
| 0.42 | 6 | 0.957 | 0.890 | 2 | 2 |
| 0.2 | 6 | 1.069 | 0.905 | 3 | 3 |
| 0.05 | 6 | 1.301 | 1.224 | 5 | 4 |

Criteria, written before the code:

1. *No lake on ice or never-thawing ground:* met with a sea, 927 cells on ice sheets before and 0 now.
   Without a sea 6 cells of 49 are left (juniper, 200 Myr): water standing over thin ice.
2. *Closed budget:* met. Water given to the ground = flow to the sea + lake losses to 1e-7.
3. *Worlds without ice unchanged:* met, bit for bit, on five worlds with more sunlight (1,600 and
   1,800 W/m²).
4. *At most 30,000 m³/s at one margin cell:* **missed on 4 of 18 small-ocean worlds** (30,300, 31,800,
   38,000 and 93,000 m³/s, the last with ice on 36 % of the planet against 3 % for Antarctica) and on 4 of
   the 7 worlds in the next table (up to 75,700 m³/s). These 12 default worlds reach 6,900 m³/s; the review
   found 15,900 on another.
5. *Lakes in front of the ice:* cells beside the ice go from 40 to 43 on the 12 default worlds and from 945
   to 966 on the 18 small-ocean worlds.
6. *No climbing rivers or cycles:* `validate_hydro` passes on every world.
7. *Default worlds:* lakes −0.013 ± 0.008 points, temperature identical, land −0.016 ± 0.003 points,
   largest river mouth within 2 % (limit 5 %). Scorecard, measured on 0.16.24: 0.942 → 0.941, 0.960,
   0.848 → 0.866 and 0.866 (400 Myr, Standard).

± is one standard error. Earth validation (0.16.24): land runoff 285 → 273 mm/yr (observed about 270), runoff
ratio 0.41 → 0.39 (observed 0.30–0.40), since Antarctica's icebergs are no longer rivers.

Worlds for the open decision on the 1 % lake limit (limit, seed and test unchanged):

| World | Before (%) | After (%) |
|---|---|---|
| ocean 0.05, 200 Myr: juniper (the test's world) | 0.952 | 0.716 |
| lark1, lark2, lark3 | 0.492, 1.048, 1.047 | 0.406, 0.942, 0.995 |
| lark4, lark5, lark6 | 1.575, 0.861, 0.956 | 1.596, 0.711, 0.718 |
| no ocean, normal sunlight, juniper, 60 Myr | 1.029 | 1.015 |
| no ocean, normal sunlight, juniper, 200 Myr | 1.514 | 1.448 |

### Rivers in the detail (cobalt1, ocean 0.2, 0.16.24)

Eight zoom-7 tiles on the ice held 76 river lines (2,191 km) and now hold none. For the 847 river cells that
carry over 2,000 m³/s, at least 30 % of it meltwater, the detail's discharge over the world's went from a
median of 0.96 (5th to 95th percentile 0.37 to 1.80) to 1.07 (1.01 to 1.62). Rivers without meltwater are at
1.21 (1.03 to 2.19) before and after, because the detail neither lets lakes evaporate nor drops the 50 mm/yr
it adds to every cell's runoff.

## Left out

- Melt ponds, lakes under the ice, and lakes that ice dams above the spill level of the ground.
- Melt over the whole ablation zone: all of it appears at the margin.
- Ice sublimation on planets with a sea.
- Rivers under the ice follow the bed, not the pressure of the ice.
- Lowstand incision starts only at ice-free mouths, but can still cut up to five cells upstream under
  today's ice, as on master.

## Checks

- Thirty-three deliberate faults in the new code are all caught, one of them (meltwater counted as local
  runoff in denudation) only by the golden hashes.
- The test that dams lakes (`a_dammed_lake_rises_to_its_new_spill_point`) needs more than five lakes, and
  one of the six on 0.16.25 lay on frozen ground. Its world now gets no ice and a summer thaw everywhere;
  seed and limit are unchanged.
- `earth_climate` (ignored by default) passes. The change to `runoff_mm` moves only its runoff ratio.
- The helper `worst_climb` in `hydro/tests.rs` and `validate_hydro` compare the water going into the ice
  with the water coming out, as the bed under ice may rise and fall. No limit or seed changed.
