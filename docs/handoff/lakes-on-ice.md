# Handoff: no lakes on ice sheets (`feature/lakes-on-ice`)

## Status

PR #44, engine 0.16.28, SPEC v0.4.40 (§6.7 item 7), goldens blessed.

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
| Karst, relief | `runoff_mm` | the cell's own runoff (`local_runoff_mm`), so meltwater does not dissolve or grade the ground |
| Sediment from hillslopes | `runoff_mm`, four times as much under ice | the runoff without ice (`ground_runoff_mm`), still four times as much under ice |
| Biomes, population, labels, exports | lakes on ice | ice |
| Detailed river tiles and high-detail regions | channels on the ice | none on the ice; a river below it carries its meltwater |
| Detailed ground under the ice | shaped by the runoff of all precipitation | the same (`ground_runoff_mm`), apart from the main river valleys, which end at the ice |
| Solved patches | one drainage area in 4 bytes | near ice two, in 2 bytes each (rounded by at most 0.05 %), so 9 bytes a cell everywhere; patch cache format 4 |
| Exported lines, former rivers, karst towers | ran to the center of an iced cell; counted iced cells; counted meltwater | end at the edge of the ice, toward the cell the water flows to; skip iced cells; count local runoff |
| Fjords and ice troughs | stopped at lakes on the ice and their rims | cut through |

## Measured (0.16.26, Draft, 400 Myr, seeds frost301–312, not used for the design)

Lake share of the planet (%), and worlds above 1 %; before is master 0a42edc, after is 0.16.26-ice5:

| Ocean share | Worlds | Before | After | Above 1 %, before | After |
|---|---|---|---|---|---|
| default | 12 | 0.447 | 0.445 | 0 | 0 |
| 0.42 | 6 | 1.117 | 1.064 | 4 | 4 |
| 0.2 | 6 | 1.087 | 0.944 | 4 | 2 |
| 0.05 | 6 | 1.243 | 1.063 | 6 | 4 |

Criteria, written before the code:

1. *No lake on ice or never-thawing ground:* met with a sea, 1,118 cells on ice sheets before and 0 now.
   Without a sea 4 cells of 45 are left (juniper, 200 Myr): water standing over thin ice.
2. *Closed budget:* met. Water given to the ground = flow to the sea + lake losses to 1e-7.
3. *Worlds without ice unchanged:* met, bit for bit, on four worlds without any ice (1,600 and
   1,800 W/m²), and on five more on 0.16.25.
4. *At most 30,000 m³/s at one margin cell:* **missed on 3 of 18 small-ocean worlds** (31,600, 31,900 and
   40,600 m³/s), on 3 of the 7 worlds in the next table (up to 72,500 m³/s) and on two cold worlds (ocean
   0.42 at 1,250 W/m² and at radius 1.6, up to 54,700 m³/s). On 0.16.25 one world reached 93,000 m³/s, with
   ice on 36 % of the planet against 3 % for Antarctica. These 12 default worlds reach 7,300 m³/s; the
   review found 15,900 on another.
5. *Lakes in front of the ice:* cells beside the ice stay at 76 on the 12 default worlds and stay at 1,100 on the 18 small-ocean worlds.
6. *No climbing rivers or cycles:* `validate_hydro` passes on every world.
7. *Default worlds:* lakes −0.002 ± 0.003 points, temperature identical, land +0.002 ± 0.001 points,
   largest river mouth within 4 % (limit 5 %). Scorecard, measured on 0.16.24 and not repeated: 0.942 → 0.941,
   0.960, 0.848 → 0.866 and 0.866 (400 Myr, Standard).

± is one standard error. Earth validation (0.16.24): land runoff 285 → 273 mm/yr (observed about 270), runoff
ratio 0.41 → 0.39 (observed 0.30–0.40), since Antarctica's icebergs are no longer rivers.

The owner has since raised the limit for the smallest ocean from 1 to 2 % and added the case without an ocean at
normal sunlight with the same limit (0.16.26). These worlds were the basis, on 0.16.25; the last
two columns are 0.16.26 and this branch:

| World | 0.16.25 (%) | Branch then (%) | 0.16.26 (%) | Now (%) |
|---|---|---|---|---|
| ocean 0.05, 200 Myr: juniper (the test's world) | 0.952 | 0.716 | 1.468 | 1.028 |
| lark1 | 0.492 | 0.406 | 0.987 | 0.864 |
| lark2 | 1.048 | 0.942 | 0.923 | 0.696 |
| lark3 | 1.047 | 0.995 | 1.381 | 1.340 |
| lark4 | 1.575 | 1.596 | 1.446 | 1.247 |
| lark5 | 0.861 | 0.711 | 0.781 | 0.522 |
| lark6 | 0.956 | 0.718 | 1.253 | 1.113 |
| no ocean, normal sunlight, juniper, 60 Myr | 1.029 | 1.015 | 1.025 | 1.013 |
| no ocean, normal sunlight, juniper, 200 Myr | 1.514 | 1.448 | 1.400 | 1.373 |

### Sediment from under the ice, and the land it builds (0.16.26-ice5)

Hillslopes under an ice sheet shed four times as much sediment as open ones. Up to 0.16.26-ice4 the runoff in
that term was 0 on ice, so they shed about half of what they do on master, and less of it reached the
coasts. Land shrank by up to 0.27 % of the planet on cold worlds (ocean 0.42 at 1,250 W/m²; ocean 0.42 at
radius 1.6), by 0.02 % by default and by about 0.1 % on small oceans. This document used to blame fjords
for it. With the runoff the ground has without ice, land is back:

| Worlds | Land, 0.16.26 (%) | Change, ice4 | Change, now |
|---|---|---|---|
| 12 default | 26.570 | −0.019 | +0.002 |
| 18 small oceans | 58.628 | −0.105 | +0.001 |
| 7 with ocean 0.05, 200 Myr | 75.845 | −0.135 | +0.005 |
| stork5, ocean 0.42, 1,250 W/m² | 46.511 | −0.270 | +0.004 |
| teal11, ocean 0.42, radius 1.6 | 44.476 | −0.269 | +0.021 |
| teal9, ocean 0.42, 1,000 W/m² | 45.706 | −0.038 | +0.023 |

Single worlds lie between −0.03 and +0.04 points. The lakes barely change (by at most 0.02 points).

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
worlds at 4 km cells, 400 Myr, Draft, master 0.16.26 → 0.16.26-ice5, ice-free ground:

| World | Largest step (m) | Patches with a step of 5,000 m or more | Cells with a step over 3,000 m |
|---|---|---|---|
| cobalt1, ocean 0.2 | 11,980 → 2,421 | 10 → 0 | 232 → 0 |
| feldspar7, ocean 0.2 | 9,716 → 2,920 | 11 → 0 | 240 → 0 |
| frost301, ocean 0.2 | 8,499 → 4,284 | 10 → 0 | 315 → 22 |
| basalt6, default ocean | 4,572 → 2,154 | 0 → 0 | 50 → 0 |
| frost302, default ocean | 7,259 → 1,605 | 2 → 0 | 114 → 0 |

Under the ice the largest step on these five worlds is 4,014 m (frost301; master 2,949 m there and 12,048 m on
cobalt1). On marble5 (ocean 0.2) the review found 4,157 m on 0.16.26-ice4 and 4,080 m on master. Cells over
3,000 m, without the fix → 0.16.26-ice4 → now: cobalt1 9 → 0 → 0, frost301 36 → 39 → 14, frost302 0 → 3 → 0; master
has 156, 0 and 0. So ice4 **narrowly missed the second criterion on two worlds**; now only the largest step on
frost301 is above the version without the fix (3,904 m), which also lacked the sediment from under the ice. The
review traced such steps: they are escarpments between a deep valley and a high plateau, not thin walls.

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
fifth of the 4 km patches of basalt6 (0.16.26-ice4), 77 of the 106 without ice upstream are identical to
0.16.26-ice4 without the fix; over all their land the heights differ by 21 m on average (median 4 m, 99th percentile 243 m)
with no shift of the mean. On cobalt1 it is 28 of 50 patches and 6 m.

### Ice-free land that differs in the world itself

On cobalt1 the elevation of 437 of 13,783 ice-free land cells differs from 0.16.26 before any detail, 546 before
the sediment under the ice was put right. On the 12 default worlds it is 65 to 235 of about 10,000. The review
traced 484 such cells on 0.16.25 to changed river discharge: 206 through cuts in moraine and sediment dams, 189
through river sediment and 60 through incision. Of the 498 cells it checked, 456 lie on a path that carries
meltwater, crosses ice or passes a changed lake.

### Two areas in the space of one (0.16.26-ice5)

Up to ice4 a patch near ice took 13 bytes a cell, and the region size check counted 13 everywhere. At 99 km the
median region went from 140 to 202 MiB, and the review saw 23 of 28 sites refused at the web's 192 MiB,
also far from any ice. Regions beside ice really needed that much. Now both areas near ice take 2 bytes each,
and every patch is 9 bytes a cell, as on master. The size check counts exactly what is stored.

The rounding changes the finer levels near ice once, as random noise of the same size would: small valleys settle
elsewhere, and rivers that are not trunks can move with them. Slopes, steps between patches and the water of the
large rivers stay within the figures in
`docs/design/detail-erosion.md`, "Cost".

### River lines on the map (0.16.26-ice6)

Up to ice5 a line went from each cell to the neighbor with the largest greater area. In two bytes, neighbors often
share a value once a river drains some hundred cells, so its line ended there, and each piece got its own straight
connector to the coarse river. Lines now follow the receivers the solver stores, in the patch with the cell in its
core. Where the next patch has the channel elsewhere, a line goes on in the first patch for half a blend band and
then with the water of the next one until it meets a channel there. This also mends the dashes that master draws
where patches overlap. Lines of ten tiles per zoom near ice (straight: single segments over six cells):

| World | Zoom | Lines master / ice5 / ice6 | Of at most three points | Straight |
|---|---|---|---|---|
| rook8 | 8 | 398 / 652 / 183 | 35 / 61 / 15 % | 16 / 130 / 1 |
| rook8 | 9 | 121 / 247 / 119 | 36 / 54 / 33 % | 6 / 24 / 0 |
| rook8 | 10 | 420 / 1,132 / 117 | 65 / 83 / 31 % | 14 / 111 / 0 |
| finch2 | 8 | 308 / 394 / 180 | 31 / 48 / 22 % | 5 / 66 / 0 |
| finch2 | 9 | 144 / 230 / 155 | 33 / 44 / 29 % | 0 / 38 / 0 |
| finch2 | 10 | 115 / 305 / 79 | 54 / 63 / 30 % | 0 / 0 / 0 |
| cobalt1 | 8 | 344 / 462 / 255 | 28 / 37 / 13 % | 9 / 49 / 0 |
| cobalt1 | 9 | 115 / 195 / 99 | 52 / 52 / 32 % | 4 / 34 / 0 |
| cobalt1 | 10 | 413 / 666 / 110 | 75 / 74 / 33 % | 5 / 0 / 0 |
| larch1 | 8 | 166 / 400 / 133 | 36 / 63 / 23 % | 3 / 70 / 0 |
| larch1 | 9 | 119 / 250 / 110 | 50 / 59 / 34 % | 0 / 42 / 1 |
| larch1 | 10 | 283 / 1,007 / 66 | 66 / 87 / 44 % | 0 / 397 / 0 |
| larch2 | 8 | 531 / 368 / 239 | 39 / 36 / 14 % | 2 / 3 / 0 |
| larch2 | 9 | 108 / 118 / 102 | 42 / 43 / 36 % | 5 / 2 / 0 |
| larch2 | 10 | 212 / 433 / 72 | 68 / 81 / 32 % | 0 / 83 / 0 |

rook8, cobalt1 and larch1 have ocean 0.2, finch2 and larch2 the default (Draft, 200 to 400 Myr).

Nothing else infers a direction from areas: finer levels take the rivers of the level above along its receivers,
the trunks compare exact areas of the coarse world, and exports draw the coarse rivers. The example
`river_stats` sorted cells by area and now walks along the receivers.

## Left out

- Melt ponds, lakes under the ice, and lakes that ice dams above the spill level of the ground.
- Melt over the whole ablation zone: all of it appears at the margin.
- Ice sublimation on planets with a sea.
- Some large meltwater rivers are drawn almost entirely in the sea, because their course lies below sea level on
  the detailed ground: the review found them on rook8 (ocean 0.2) and stork5 (ocean 0.42, 1,250 W/m²; three
  rivers of 2,200 to 9,300 m³/s), and the new test on serac (11,600 m³/s).
- A trunk river can count twice in a detail patch, as on master, in two cases. `Trunks::rasterize` extends
  each piece by 2.5 cells into the next one, and where that joint lies just outside the rim, the extension and the
  next piece both bring the river in. And a trunk that starts just inside the rim can enter once more from the
  coarser level, which places its start outside. On the five worlds above, 1.0 to 5.4 % of the rivers over
  5,000 m³/s carry 1.8 to 2.3 times their water, on master 1.0 to 7.7 %, and single ones up to 3.6 times (master
  3.5). Most ratios above 1.8 are not double counts: lakes upstream evaporate water that the detail does not take off.
- Rivers under the ice follow the bed, not the pressure of the ice.
- A river line ends where two patches have its channel in different places and the two do not meet within one
  blend band (64 cells). Longer ways would need more patches around each tile. The last review found
  this at zooms 5 to 7 and almost never from zoom 8 on.
- Looking that far makes map views need more patches, so rivers appear later. For three neighboring tiles, summed
  over five worlds: +6 % at zoom 5, +2 % at zoom 7, +28 % at zoom 8 on the web's 1 km level, +24 % at zoom 10.
- The line counts above use the 1 km level at zooms 8 and 9. The desktop map draws 250 m patches there.
- Lowstand incision starts only at ice-free mouths, but can still cut up to five cells upstream under
  today's ice, as on master.

## Checks

- Deliberate faults in the new code: 33 from the earlier rounds and 11 of 12 for the ground, the water and the
  patch cache in this one are caught, one of them (meltwater counted as local runoff in denudation) only by
  the golden hashes. The one not caught removed `melt_mm` from the cache key, which the upstream area in the
  key already covers; the field was dropped from the key. All five for the river heads are caught.
- `finished_worlds_have_no_running_water_on_their_ice` keeps its limit of 5,000 m for a step on 8 km cells and now
  covers ice-free ground and the ten smallest meltwater trunks too. Without the fix it fails with 5,873 m.
- The six faults of the second review (which of the two areas is read) survived the tests of ice4. Each is now
  caught, and so are two more: the sediment supply, and a trunk that starts again below a lake without its water
  (in ice6 by a test of its own, as the earlier ones missed one form of it). The third review found one more, a finer level
  that takes the water of the level above for the area that shapes the ground; it is caught too.
- `the_largest_web_region_fits_with_and_without_ice` plans regions of 99.9 km at 40 rugged sites with the
  web's limit, on a world without ice and on one with ice on every other cell, and compares the count with
  what a solved region holds.
- The test that dams lakes (`a_dammed_lake_rises_to_its_new_spill_point`) needs more than five lakes, and
  one of the six on 0.16.25 lay on frozen ground. Its world now gets no ice and a summer thaw everywhere;
  seed and limit are unchanged.
- The test `water_may_climb_out_of_shallow_hollows_only` looks for a source above a river of its own, and now
  skips cells under ice in that search, so it can pick another place. Its seed and limits are unchanged.
- `worst_climb`, used by two tests in `hydro/tests.rs`, does not count a climb into a cell under ice.
- `earth_climate` (ignored by default) passes. The change to `runoff_mm` moves only its runoff ratio.
- `worst_climb` and `validate_hydro` compare the water going into the ice
  with the water coming out, as the bed under ice may rise and fall. This branch changes no limit or seed.
