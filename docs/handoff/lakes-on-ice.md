# Handoff: no lakes on ice sheets (`feature/lakes-on-ice`)

## Status

PR against `master` 0a42edc (0.16.26), engine 0.16.26-ice4, SPEC v0.4.39 (§6.7 item 7), goldens blessed.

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
| Detailed ground under the ice | shaped by the runoff of all precipitation | the same (`ground_runoff_mm`), apart from the main river valleys, which end at the ice |
| Patch cache | one drainage area | a second one near ice (13 instead of 9 bytes a cell), format 3 |
| Exported lines, former rivers, karst towers | ran to the center of an iced cell; counted iced cells; counted meltwater | end at the edge of the ice, toward the cell the water flows to; skip iced cells; count local runoff |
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

The owner has since raised the limit for the smallest ocean from 1 to 2 % and added the case without an ocean at
normal sunlight with the same limit (0.16.26). These worlds, measured on 0.16.25, were the basis:

| World | Before (%) | After (%) |
|---|---|---|
| ocean 0.05, 200 Myr: juniper (the test's world) | 0.952 | 0.716 |
| lark1, lark2, lark3 | 0.492, 1.048, 1.047 | 0.406, 0.942, 0.995 |
| lark4, lark5, lark6 | 1.575, 0.861, 0.956 | 1.596, 0.711, 0.718 |
| no ocean, normal sunlight, juniper, 60 Myr | 1.029 | 1.015 |
| no ocean, normal sunlight, juniper, 200 Myr | 1.514 | 1.448 |

### Rivers in the detail (400 Myr, Draft)

Eight zoom-7 tiles on the ice of cobalt1 (ocean 0.2) held 76 river lines (2,191 km) on 0.16.24 and now hold
none. Discharge in the detail over the world's, for river cells with at least 30 % meltwater (5th to 95th
percentile in brackets):

| World | Main river network, over 2,000 m³/s | Solved ground at 4 km, 40 largest | At 250 m, 20 largest |
|---|---|---|---|
| cobalt1, ocean 0.2 | 1.07 (1.01–1.60), 641 cells | 1.11, lowest 1.00 | 1.12, lowest 1.01 |
| basalt6, default ocean | 1.05 (1.01–1.18), 86 cells | 1.08, lowest 0.33 | 1.18, lowest 0.85 |

This table is from 0.16.25-ice3, before the fix of the river heads below, which removes the low values. The
ratio is mostly above 1 because the detail neither lets lakes evaporate nor drops the 50 mm/yr it
adds to every cell's runoff. Before meltwater entered in full it was 0.96 (0.37–1.80; 0.16.24, 847 cells by a
slightly wider choice).

### Ground under the ice

The relief solver shapes the ground from drainage area. A version of this branch (0.16.25-ice2) gave iced
ground no drainage weight, which left plateaus with straight cliffs. The detail now keeps two areas: one from
the runoff as if no ice covered the ground, which shapes the relief, and one of today's water. Largest step
between neighboring pixels under the ice, zoom 7:

| World | 0.16.25-ice2 | Now | Open ground now |
|---|---|---|---|
| cobalt1, ocean 0.2 (804 m pixels) | 18,873 m | 938 m | 1,626 m |
| basalt6, default ocean (494 m pixels) | 19,870 m | 1,111 m | 614 m |

This table is from 0.16.25-ice3. Beside and under the ice the ground differs from master: the main river valleys
that crossed the ice are gone, lakes are gone, and small streams fed by meltwater are added.

### River heads (0.16.26-ice4)

A trunk channel climbs at a slope set by its drainage area. At a head only the ground around it supplied that
area. Where the ground did not drain in, the area was almost 0 and the channel climbed at the steepest slope,
which left a narrow wall. Master has the fault too; the meltwater rivers, many of them first-order heads with
little ground of their own, doubled it. Now every channel cell reads the larger of the drained area and the
river's own, for its slope and for its discharge. The excess is not passed downstream, so nothing counts twice.
At one place (cobalt1, cell 6593) an attempt that injected the area at heads without inflow failed, because a
rounding residue of 1e-5 m² of meltwater looked like inflow.

Criteria, written before the first run: no measure of the steps on ice-free ground worse than on master, steps
under the ice as before the fix, fewer weak rivers, and the median of large rivers moved by at most 0.05. Whole
worlds at 4 km cells, 400 Myr, Draft, master 0.16.26 → this branch, ice-free ground:

| World | Largest step (m) | Patches with a step of 5,000 m or more | Cells with a step over 3,000 m |
|---|---|---|---|
| cobalt1, ocean 0.2 | 11,980 → 2,422 | 10 → 0 | 232 → 0 |
| feldspar7, ocean 0.2 | 9,716 → 2,922 | 11 → 0 | 240 → 0 |
| frost301, ocean 0.2 | 8,499 → 4,278 | 10 → 0 | 315 → 22 |
| basalt6, default ocean | 4,572 → 2,154 | 0 → 0 | 50 → 0 |
| frost302, default ocean | 7,259 → 2,816 | 2 → 0 | 114 → 0 |

Under the ice nothing reaches 4,000 m. Against the same code without the fix, the cells over 3,000 m go from 9 to 0 on
cobalt1, from 36 to 39 on frost301 and from 0 to 3 on frost302 (largest step 3,470 → 2,861, 3,904 → 3,982 and
2,110 → 3,198 m), so the second criterion is **narrowly missed on two worlds**. Master has 156, 0 and 0.

Trunk rivers with less than half of the world's discharge in the detail (small: under 2,000 m³/s, large: over
5,000 m³/s):

| World | Small rivers on master | Before the fix | Now | Large on master | Now |
|---|---|---|---|---|---|
| cobalt1 | 17.9 % | 27.3 % | 0.5 % | 7.2 % | 0 |
| frost301 | 17.1 % | 19.0 % | 0.6 % | 4.1 % | 0 |
| frost302 | 21.1 % | 23.2 % | 1.6 % | 6.0 % | 0.7 % |
| feldspar7 | 16.3 % | 18.2 % | 0.2 % | 5.0 % | 0 |
| basalt6 | 17.1 % | 17.1 % | 0.5 % | 1.9 % | 0 |

The median of large rivers moves by at most 0.04 (cobalt1 1.12 → 1.16). Of the weak ones left on frost302, 19 are
meltwater rivers one cell long at sea level, whose course lies below the detailed coastline.

**Ground without ice no longer matches master bit for bit**, since ordinary river heads change as well. On a
fifth of the 4 km patches of basalt6, 77 of the 106 without ice upstream are still identical to the version
without the fix; over all their land the heights differ by 21 m on average (median 4 m, 99th percentile 243 m)
with no shift of the mean. On cobalt1 it is 28 of 50 patches and 6 m.

### Ice-free land that differs in the world itself (0.16.25)

On cobalt1 the elevation of 484 of 13,742 ice-free land cells differs from master before any detail. The review
traced them to changed river discharge: 206 through cuts in moraine and sediment dams, 189 through river
sediment and 60 through incision. Of the 498 cells it checked, 456 lie on a path that carries meltwater,
crosses ice or passes a
changed lake. Lakes and fjords are not the main cause.

## Left out

- Melt ponds, lakes under the ice, and lakes that ice dams above the spill level of the ground.
- Melt over the whole ablation zone: all of it appears at the margin.
- Ice sublimation on planets with a sea.
- Rivers under the ice follow the bed, not the pressure of the ice.
- Lines of small streams break into dashes where detail patches overlap, as on master. About 70 % of the line
  pieces at zoom 10 have at most three points, on ice-free ground (68 % on cobalt1, 64 % on basalt6) as at the
  ice margin (71 and 66 %).
- Lowstand incision starts only at ice-free mouths, but can still cut up to five cells upstream under
  today's ice, as on master.

## Checks

- Deliberate faults in the new code: 33 from the earlier rounds and 11 of 12 for the ground, the water and the
  patch cache in this one are caught, one of them (meltwater counted as local runoff in denudation) only by
  the golden hashes. The one not caught removed `melt_mm` from the cache key, which the upstream area in the
  key already covers; the field was dropped from the key. All five for the river heads are caught.
- `finished_worlds_have_no_running_water_on_their_ice` keeps its limit of 5,000 m for a step on 8 km cells and now
  covers ice-free ground and the ten smallest meltwater trunks too. Without the fix it fails with 5,873 m.
- The region size check counts 13 bytes a cell, the most a patch can take.
- The test that dams lakes (`a_dammed_lake_rises_to_its_new_spill_point`) needs more than five lakes, and
  one of the six on 0.16.25 lay on frozen ground. Its world now gets no ice and a summer thaw everywhere;
  seed and limit are unchanged.
- The test `water_may_climb_out_of_shallow_hollows_only` looks for a source above a river of its own, and now
  skips cells under ice in that search, so it can pick another place. Its seed and limits are unchanged.
- `worst_climb`, used by two tests in `hydro/tests.rs`, does not count a climb into a cell under ice.
- `earth_climate` (ignored by default) passes. The change to `runoff_mm` moves only its runoff ratio.
- `worst_climb` and `validate_hydro` compare the water going into the ice
  with the water coming out, as the bed under ice may rise and fall. This branch changes no limit or seed.
