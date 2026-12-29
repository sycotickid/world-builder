# Handoff: climate of planets with a small ocean (`feature/small-ocean-climate-pr1`)

## Status
Engine 0.16.23-ocean5 on master f44a4c0 (0.16.23), SPEC v0.4.36, goldens blessed (30 of 50 hashes differ from master: climate and later stages; tectonics and terrain are the same).
Unless a figure names another engine, it was measured on this one, and "before" is master 0.16.23.

**For the owner: the limit of 1 % for lakes.** `the_smallest_ocean_stays_a_sea_and_does_not_flood_the_land` (`tests/extreme_settings.rs`) failed with 1.15 to 1.23 % on earlier
versions. On the merged engine its world has other terrain and lakes cover **0.94 %** (−4.9 °C), so the unchanged test passes. That is one world: with the same settings
three of seven worlds are over 1 % (ocean 0.05, 200 Myr):

| | juniper (the test) | lark1 | lark2 | lark3 | lark4 | lark5 | lark6 |
|---|---|---|---|---|---|---|---|
| Lakes, % of the planet | 0.94 | 0.86 | 0.45 | 1.69 | 1.43 | 1.28 | 0.83 |
| Lakes, % of land | 1.23 | 1.10 | 0.64 | 2.06 | 1.84 | 1.66 | 1.06 |
| Mean temperature (°C) | −4.9 | −5.6 | −13.0 | 2.3 | 3.9 | −6.3 | −7.4 |

After 400 Myr (Draft; 9 of our own worlds, 6 of each reviewer) lakes cover more than 1 % of the planet on many worlds with a small ocean and on none by default:

| Ocean | 0.05 | 0.2 | 0.42 | default |
|---|---|---|---|---|
| Worlds over 1 % | 14 of 21 | 10 of 21 | 14 of 21 | 0 of 24 |
| Most lakes, % of the planet | 1.54 | 1.67 | 1.42 | 0.70 |

- **Lakes on ice sheets are an older fault, for a follow-up.** The lake code does not look at ice sheets, and where no month thaws it lets all precipitation run off as water.
  In the test's world 20 % of the lake area lies on ice (0.19 % of the planet), for example 117,000 km² at −50 °C with 2,400 m³/s running through. Master has more: 0.32 % of the
  planet there, and 0.31–0.51 % on three worlds at ocean 0.2, where this change gives 0.20–0.25 %.
- The large inland sea of earlier versions (31 % of the lakes) is not on the merged engine's world.

**The frozen-planet test would have failed as it was.** `a_frozen_planet_without_an_ocean_is_not_flooded` now gets 80 % of the sunlight. At normal sunlight its worlds are no
longer frozen, and lakes cover **1.01 %** (60 Myr, −14.1 °C) and **1.27 %** (200 Myr, −10.2 °C), both over the limit of 1 %. Whether to add a case at normal sunlight is the
owner's decision (open).

## What
- `climate/atmosphere.rs`: `column_foot` is the height where a standard atmosphere has its mean pressure over the ground. `Radiative::standing_at` turns it
  into forcing: lapse rate × foot − Earth's lapse rate × 213.7 m. `Radiative::earth_height` gives the height at which the same ground would stand on Earth.
- `climate/mod.rs`: the first pass takes bare ground, the second the surface of the ice sheets and starts
  as much warmer as that moves the radiation term. `climate/quick.rs` (carbon cycle): bare ground.
- Arid preset: aerosol 0.2 → 0.1, and a description that fits the result.
- `a_frozen_planet_without_an_ocean_is_not_flooded` now gets 80 % of the sunlight and checks that it is below −20 °C. Limit and seed as before.

### Every height in the climate, and what it counts from
Foot = the foot of the air column, with Earth's 213.7 m as zero.

| Term | Counts from | Why |
|---|---|---|
| Radiation to space (`standing_at`) | foot | the radiating level lies a fixed height above the column |
| Surface temperature `T − Γz` | sea | `T` is the air at sea level, and the radiation term moves it by the same `Γ` × foot, so both cancel |
| First guess of both energy balances | foot | otherwise the same planet starts colder and can end in another state |
| Plateau warming, full climate | foot (was sea) | it compares broad high ground with the planet's other ground |
| Snow line on plateaus (`surf.zland`, both passes) | foot (was sea) | uses the plateau warming |
| Damped winter cold of high ground (500–3500 m) | foot (was sea) | high ground stands above the cold pool over the lowland |
| Rain capped by the marine inversion (`INV_PER_KM`) | sea | the inversion lies on the cold sea that makes it; without a sea it is zero |
| Temperature behind the rain of the first pass | none | sea-level air of the land tile in cells that are mostly land, of the sea tile elsewhere, as in the second pass |
| Rain from rising air, rain shadows, barriers, deflected wind | none | only slopes and height differences count |
| Ice-sheet thickness and the cooling on top of it | local ground | a height difference |
| Alpine biome (`biome/mod.rs:165`, above 1500 m), farmland and settlement (`population/capacity.rs:308`, 150–900 m, and `:406`, above 2500 m) | sea | not changed here; a follow-up, since over a small sea ordinary lowland counts as high |
| Snow lines in the epoch, biomes and rivers | none | the surface temperature is carried from one height to another |
| Quick climate: `Γz` and snow on land | sea | as for the full climate, cancels with the radiation term; it has no plateau warming |

## Invariance
- **Planet without a sea, all ground raised by 1.5 and 3 km** (four worlds, relief ×0.2 to ×1, sunlight 1250–1361 W/m², heights in whole meters): the mean changes by at most
  0.02 °C (0.019 °C on one frozen world of the second review, 0.0006 °C or less on all others) and the quick climate not at all. The first version of this change gave 10.1 → 15.2 → 19.6 °C. The tests allow 0.02 °C and move by less than
  0.0001 °C on their own worlds; the solver stops within 0.003 °C. Heights with fractions are rounded when they are raised (32-bit numbers), which
  moves the mean by at most 0.006 °C on these worlds. With the second pass stopped at 8 years it moved a fully frozen planet by up to 0.44 °C (0.16.22-ocean4).
- **All-ocean planet:** 16.64 °C at 4, 9.81, 20 and 30 m/s² (first version: 17.4 to 14.0 °C).

## The second pass runs until it has settled
The second pass may take 60 years instead of 8 (`SECOND_PASS_MAX_YEARS`) and ends as soon as it has settled; `Climate::second_pass_years` says when. It starts at the
temperatures of the first pass, shifted by the raised air column, and then has to cool because the ice sheets are bright. With 8 years, worlds at ocean 0.2 and 0.42 stayed
0.2 °C too warm on average (up to 0.5 °C, second review; engine 0.16.22-ocean4). Before the shift they were within 0.1 °C of the settled climate on average, so they had
not been too cold: the shift is right, but it needs the longer run.

Settled after (years):

| Worlds | Runs | Most years |
|---|---|---|
| All 175 worlds measured below, normal sunlight | 175 | 20 (median 11) |
| Four Draft worlds, 400 Myr, four ocean shares, 70–100 % of the sunlight | 176 | 45 |
| Two Standard worlds, 400 Myr, four ocean shares, 80–100 % of the sunlight | 40 | 25 |
| Three worlds after 2 Gyr | 36 | 16 |
| Planets without an ocean, 60 and 200 Myr, 70–100 % of the sunlight, 18 of them frozen all over | 22 | 25 |
| Fine scan of the freezing threshold, steps of 0.2 % of the sunlight, seven worlds | 106 | **60** |

**One world reaches the limit:** dune-2 with the default ocean at 92.2 % of the sunlight, exactly on its freezing threshold. It stops at −23.5 °C; with more time it freezes
over after 72 years, at −38.7 °C. At 92.0 % it freezes within 41 years, and at 92.4 % it settles at 0.0 °C after 10. The limit stays at 60.

## Result
Criteria, seeds and settings were fixed before the runs. Draft, 400 Myr. sorrel101–112 were used for nothing before; the dune worlds were used while designing the change.
Before → after (°C):

| Ocean | 0.05 | 0.2 | 0.3 | 0.42 | 0.5 | 0.6 | 0.86 | default (12) |
|---|---|---|---|---|---|---|---|---|
| sorrel101–106 | −51 → −3.2 | −25 → −0.6 | −24 → 2.3 | −18 → 5.1 | −14 → 8.2 | −2 → 9.9 | 16.5 → 15.7 | 14.7 → 14.8 |
| of these below 0 °C | 4 of 6 | 2 of 6 | 1 of 6 | 0 | 0 | 0 | 0 | 0 |
| dune-1–3 | −51 → −6.0 | −24 → −1.5 | −21 → −2.3 | −23 → 0.3 | −14 → 4.4 | −2 → 9.1 | 16.5 → 15.7 | 14.9 → 14.9 |

- **The temperature target is missed** (mean 5–15 °C, no world below 0 °C): 0.42, 0.5 and 0.6 reach it on the sorrel worlds, and only 0.6 on the dune worlds. Nothing was
  adjusted to come closer.
- Earth validation, unchanged by the longer second pass: global mean 14.23 → 14.24 °C (observed 14.20), zonal error 1.26 → 1.25 K, on land 1.97 → 1.96 K, rain 291 and 162 mm as before.
- Scorecard on four Standard worlds: 0.942 → 0.942, 0.959 → 0.960, 0.859 → 0.848 and 0.866 → 0.866, no hard failures. The lower one is kepler: its
  river branching ratio goes from 6.5 to 7.1 and now fails its range.
- Default worlds change by +0.08 ± 0.12 °C on 24 worlds (−0.75 to +1.15; ± is one standard error everywhere here). At 0.86 the change is −0.84 °C.
- Arid with aerosol 0.1: 13.8 °C on six Draft worlds, 21 % of land under ice or tundra. With 0.2: −1.6 °C, 68 %.

**Arid is not arid.** Standard, 400 Myr, sorrel21–26, share of land (%), mean of six. Land is 48 % of the planet, against 22 % in default worlds:

| | Forest | Grassland, savanna | Shrubland, woodland | Desert | Ice, tundra, alpine | Lakes, wetland, mangrove |
|---|---|---|---|---|---|---|
| Arid, all land | 36 | 21 | 10 | 8 (6–12) | 20 | 5 |
| Arid, over 500 km from the sea | 35 | 23 | 6 | 6 | 26 | 4 |
| Default, all land | 40 | 13 | 12 | 8 (6–11) | 16 | 10 |
| Default, over 500 km from the sea | 39 | 17 | 10 | 10 | 12 | 12 |

The six worlds are at 13.0–15.2 °C; 15 Draft worlds, six of them from the second review, are at 9.8–15.7 °C. The ice lies at the poles and on mountains. Rain on their land is
870 mm a year, against 1100 mm in default worlds. Arid has as much desert as default worlds. A preset that is dry needs another change (open).

## R28 and small oceans
The 8 and 4 °C of warming reported for 12 worlds at ocean 0.2 and 0.3 were not reproduced on fresh worlds. Pooled, 0.16.20 against 0.16.21, the change is
+0.7 ± 1.5 °C at 0.2 (44 worlds) and +0.5 ± 1.4 °C at 0.3 (36 worlds). With the climate of this change the same seeds come out colder with R28's terrain, by 2.3 ± 0.9 °C at 0.2 and
3.7 ± 0.9 °C at 0.3 (terrain of 0.16.20 and 0.16.21). The cause is not known.

## Known limits
- **Dry planets freeze too early.** With engine 0.16.19 a planet with a small ocean froze at 10 % less sunlight; published climate models of land planets hold to about 77 % of
  Earth's sunlight (Abe et al. 2011, *Astrobiology* 11, 443–460: with little axial tilt a land planet freezes
  at 77 %, an ocean planet at 90 %; read only as an extract of the abstract, not checked in the paper). This is its own research task.
- **Strong gravity:** ocean 0.3 stays frozen at 20 and 30 m/s² (−31 → −10, −35 → −13 °C). At the default ocean 20 and 30 m/s² warm by 1 °C to 13.2 and 12.6 °C, and 3 m/s²
  cools by 0.4 °C. Two worlds each.
- **The quick climate is mostly too warm at small oceans, and how much depends on the worlds.** Its error, quick minus full (°C), on the finished worlds, all with this engine:

  | Ocean | 9 of our own | 6 of the first review | 6 of the second | all 21 |
  |---|---|---|---|---|
  | 0.05 | 10.7 (−0.8 to 21.5) | 6.7 (0.9 to 10.6) | 6.2 (−5.5 to 13.0) | 8.3 |
  | 0.2 | 8.1 (−0.8 to 20.7) | 6.0 (−0.5 to 10.6) | 3.4 (−1.5 to 6.9) | 6.2 |
  | 0.42 | 6.0 (−0.4 to 15.5) | 2.6 (−1.4 to 7.9) | 3.8 (−3.0 to 10.8) | 4.4 |

  All three measured the same quantity; only the worlds differ, and the error is largest on cold ones. It can also be too cold: on 9 of these 63 worlds, by up to
  5.5 °C, and by 0.9 to 2.8 °C on all 24 default worlds. The tectonic carbon cycle uses it for weathering: where it is too warm, it weathers rock that is really frozen, so CO₂ settles too low, and the
  rise of CO₂ that would thaw a cold planet does not come. With tectonic CO₂ three worlds each end at −9 to +6 °C (0.2; 196–258 ppm) and −9 to 0 °C (0.3;
  170–204 ppm); default worlds change by at most 0.6 °C. With tectonic CO₂ the timeline
  shows the quick climate as its "Temperature" and sets the snowball marker by it (below −5 °C), so a frozen small-ocean world may get no marker. Fixed CO₂, the default,
  is not affected.
- Snow lines in the epoch, biomes and rivers use Earth's 6.5 K/km at any gravity, as before.

## Tests
`air_column_stands_on_the_ground`, `high_ground_warms_the_air_at_the_sea_by_its_lapse`, `air_over_a_planet_of_water_is_the_same_at_any_gravity`,
`raised_continents_stay_about_as_warm`, `a_planet_without_a_sea_is_the_same_at_any_height`, `ice_sheets_cover_the_same_ground_at_any_height`,
`only_ground_above_the_air_columns_foot_has_plateau_warming`, `an_ice_planet_keeps_its_energy_balance`, `earth_column_foot`. `ice_sheets_on_high_ground_cool_with_height_like_free_air`, `snow_height_is_where_free_air_is_as_cold_as_the_ground`,
`ground_rises_out_of_the_winter_cold_between_500_and_3500_m_above_earths_sea`, `a_cell_has_the_temperature_of_the_tile_that_covers_most_of_it`,
`air_on_higher_ground_starts_with_the_same_radiation`,
`the_second_pass_settles_on_a_small_ocean_and_on_a_frozen_planet`. Twenty-nine deliberate faults are all caught: sign, zero missing or wrong, the planet's own lapse rate on
Earth's height, sea floor counted, no cell areas, exponent, first pass off, second pass on bare ground, quick climate off, the sea's temperature behind the first rain
everywhere, no floor under the plateau warming, one for each term that counts from the foot (plateau warming before the ice sheets, in both snow lines and in the final
temperature), plateau warming on ice, twice its share in the snow line or none in the second pass, the winter cold moved by 300 m, land temperature behind the first rain for
any cell with land, the start of the second pass not moved or moved the wrong way, and the second pass stopped after 8 years.

**Two of them are caught only by the golden hashes:** a wrong land share passed to the first rain pass, and the start of the second pass not moved at all. Both reach the finished
climate only through where the first pass puts deserts and ice, or through a start that the longer run forgets, so a direct test is not cheap: it would have to
expose the inner state of the passes.

## Next
1. The owner's decision on the limit of 1 % for lakes, and on a test case without an ocean at normal sunlight.
2. The freezing of dry planets, and the quick climate at small oceans.
3. Finishing keeps the area of a small sea and adds water to it: a separate change.
4. Lakes and rivers on ice sheets, and the heights in biomes and population (table above).
5. The carbon references, a preset that is dry.
