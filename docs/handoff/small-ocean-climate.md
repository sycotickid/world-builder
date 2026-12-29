# Handoff: climate of planets with a small ocean (`feature/small-ocean-climate-pr1`)

## Status
Engine 0.16.22-ocean4 on master af97196 (0.16.22), SPEC v0.4.35, goldens blessed (30 of 50 hashes: climate and later stages).

**One test fails, on purpose, until the owner decides:** `the_smallest_ocean_stays_a_sea_and_does_not_flood_the_land` (`tests/extreme_settings.rs`). Lakes cover
1.15 % of its planet, over the limit of 1 %. The world was at −53 °C and is now at −10.0 °C, and part of it thaws. These lakes are:
- 31 %: one closed inland sea in the tropics, 1.85 million km², 397 m deep, without an outlet. Without it lakes cover 0.79 %.
- 18 %: lakes on ice sheets (0.21 % of the planet), such as 85,000 km² at −41 °C with 6,900 m³/s running through. **An older fault, for a follow-up:** the lake code
  does not look at ice sheets, and where no month thaws it lets all precipitation run off as water. Master has them too: 0.30 % of the planet in this world, and
  0.26–0.36 % on three worlds at ocean 0.2, where this change gives 0.13–0.25 %. In both they cover 0.5–0.8 % of the ice.

**The limit is exceeded in general, not only here.** Worlds with lakes on more than 1 % of the planet (Draft, 400 Myr; 9 of our own, 6 of each reviewer):

| Ocean | 0.05 | 0.2 | 0.42 | default |
|---|---|---|---|---|
| Worlds over 1 % | 12 of 21 | 9 of 21 | 11 of 21 | 0 of 24 |

Six other worlds with the settings of the test (ocean 0.05, 200 Myr):

| | lark1 | lark2 | lark3 | lark4 | lark5 | lark6 |
|---|---|---|---|---|---|---|
| Lakes, % of the planet | 0.93 | 0.54 | 1.22 | 0.95 | 1.12 | 0.76 |
| Lakes, % of land | 1.17 | 0.72 | 1.58 | 1.24 | 1.43 | 0.99 |
| Mean temperature (°C) | −4.7 | −9.8 | 4.6 | −2.2 | −7.8 | −7.4 |

**The frozen-planet test would have failed as it was.** `a_frozen_planet_without_an_ocean_is_not_flooded` now gets 80 % of the sunlight. At normal sunlight its worlds are no
longer frozen, and lakes cover 0.96 % (60 Myr, −14.3 °C) and 1.34 % (200 Myr, −6.1 °C), so the second breaks the limit of 1 %. Whether to add a case at normal sunlight is
the owner's decision (open).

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
  0.0001 °C on their own worlds; the solver stops within 0.003 °C. Heights with fractions are rounded when they are raised (32-bit numbers), which moves
  fully frozen planets by up to 0.44 °C, because the second pass stops after 8 years, before they settle. After 60 years the same worlds agree within 0.09 °C.
- **All-ocean planet:** 16.64 °C at 4, 9.81, 20 and 30 m/s² (first version: 17.4 to 14.0 °C).

## Result
Criteria, seeds and settings were fixed before the runs. Draft, 400 Myr. sorrel101–112 were used for nothing before; the dune worlds were used while designing the change.
Before → after (°C):

| Ocean | 0.05 | 0.2 | 0.3 | 0.42 | 0.5 | 0.6 | 0.86 | default (12) |
|---|---|---|---|---|---|---|---|---|
| sorrel101–106 | −51 → −4.1 | −25 → 0.0 | −24 → 4.1 | −18 → 1.8 | −12 → 8.4 | −2 → 10.7 | 16.3 → 15.6 | 14.1 → 14.5 |
| of these below 0 °C | 4 of 6 | 3 of 6 | 0 | 2 of 6 | 0 | 0 | 0 | 0 |
| dune-1–3 | −51 → −8.5 | −25 → −3.6 | −19 → −1.7 | −16 → 1.0 | −16 → 1.5 | −10 → 8.1 | 16.6 → 15.8 | 14.8 → 14.9 |

- **The temperature target is missed** (mean 5–15 °C, no world below 0 °C): only 0.5 and 0.6 reach it on the sorrel worlds. Nothing was adjusted to come closer.
- Earth validation: global mean 14.23 → 14.24 °C (observed 14.20), zonal error 1.26 → 1.25 K, on land 1.97 → 1.96 K, rain 291 and 162 mm as before. The step comes from the
  temperature behind the first pass's rain. Scorecard on four Standard worlds: 0.907, 0.921, 0.888 and 0.924, no hard failures.
- Default worlds change by +0.35 ± 0.20 °C (−0.75 to +1.17; ± is one standard error everywhere here). At 0.86 the change is −0.72 °C.
- The start of the second pass gives +0.06 °C of that by default and 0.1–0.5 °C at small oceans (single worlds up to 0.9 °C); Earth stays the same to the last digit.
- Arid with aerosol 0.1: 13.1 °C on six Draft worlds, 26 % of land under ice or tundra, just over the limit of 25 %. With 0.2: −3.5 °C, 71 %.

**Arid is not arid.** Standard, 400 Myr, sorrel21–26, share of land (%), mean of six. Land is 48 % of the planet, against 23 % in default worlds:

| | Forest | Grassland, savanna | Shrubland, woodland | Desert | Ice, tundra, alpine | Lakes, wetland, mangrove |
|---|---|---|---|---|---|---|
| Arid, all land | 38 | 17 | 10 | 6 (5–8) | 25 | 5 |
| Arid, over 500 km from the sea | 35 | 17 | 6 | 4 | 34 | 4 |
| Default, all land | 38 | 15 | 14 | 10 (5–13) | 12 | 10 |
| Default, over 500 km from the sea | 30 | 22 | 15 | 12 | 9 | 12 |

The six worlds are at 12.5–14.1 °C; 15 Draft worlds, six of them from the second review, are at 11.1–15.7 °C. The ice lies at the poles and on mountains. Rain on their land is 940 mm a year, against 1030 mm in default worlds. Three other
worlds of the second review have 9.5–10.2 % desert, so Arid has about as much desert as default worlds. A preset that is dry needs another change (open).

## R28 and small oceans
The 8 and 4 °C of warming reported for 12 worlds at ocean 0.2 and 0.3 were not reproduced on fresh worlds. Pooled, 0.16.20 against 0.16.21, the change is
+0.7 ± 1.5 °C at 0.2 (44 worlds) and +0.5 ± 1.4 °C at 0.3 (36 worlds). With the climate of this change the same seeds come out colder with R28's terrain, by 2.4 ± 0.9 °C at 0.2 and
3.8 ± 0.9 °C at 0.3. The cause is not known.

## Known limits
- **Dry planets freeze too early.** With engine 0.16.19 a planet with a small ocean froze at 10 % less sunlight; published climate models of land planets hold to about 77 % of
  Earth's sunlight (Abe et al. 2011, *Astrobiology* 11, 443–460: with little axial tilt a land planet freezes
  at 77 %, an ocean planet at 90 %; read only as an extract of the abstract, not checked in the paper). This is its own research task.
- **Strong gravity:** ocean 0.3 stays frozen at 20 and 30 m/s² (−34 → −11, −33 → −12 °C). At the default ocean 20 and 30 m/s² warm by 2 °C to 12.4 and 11.7 °C, and 3 m/s²
  cools by 0.4 °C. Two worlds each.
- **The quick climate is mostly too warm at small oceans, and how much depends on the worlds.** Its error, quick minus full (°C), on the finished worlds, all with this engine:

  | Ocean | 9 of our own | 6 of the first review | 6 of the second | all 21 |
  |---|---|---|---|---|
  | 0.05 | 12.0 (−0.4 to 21.6) | 9.5 (2.6 to 16.9) | 7.8 (4.6 to 11.6) | 10.1 |
  | 0.2 | 8.7 (4.0 to 14.9) | 5.7 (3.1 to 11.3) | 6.1 (−5.4 to 15.2) | 7.1 |
  | 0.42 | 8.0 (2.1 to 17.2) | 5.2 (−2.8 to 14.7) | 2.8 (−2.9 to 7.8) | 5.7 |

  All three measured the same quantity; only the worlds differ, and the error is largest on cold ones. It can also be too cold: on 4 of these 63 worlds, by up to
  5.4 °C, and by 0.3 to 2.9 °C on all 24 default worlds. The tectonic carbon cycle uses it for weathering: where it is too warm, it weathers rock that is really frozen, so CO₂ settles too low, and the
  rise of CO₂ that would thaw a cold planet does not come. With tectonic CO₂ three worlds each end at −9 to +2 °C (0.2; 206–302 ppm) and −8 to +3 °C (0.3;
  150–236 ppm); default worlds change by at most 0.2 °C. With tectonic CO₂ the timeline
  shows the quick climate as its "Temperature" and sets the snowball marker by it (below −5 °C), so a frozen small-ocean world may get no marker. Fixed CO₂, the default,
  is not affected.
- Snow lines in the epoch, biomes and rivers use Earth's 6.5 K/km at any gravity, as before.

## Tests
`air_column_stands_on_the_ground`, `high_ground_warms_the_air_at_the_sea_by_its_lapse`, `air_over_a_planet_of_water_is_the_same_at_any_gravity`,
`raised_continents_stay_about_as_warm`, `a_planet_without_a_sea_is_the_same_at_any_height`, `ice_sheets_cover_the_same_ground_at_any_height`,
`only_ground_above_the_air_columns_foot_has_plateau_warming`, `an_ice_planet_keeps_its_energy_balance`, `earth_column_foot`. `ice_sheets_on_high_ground_cool_with_height_like_free_air`, `snow_height_is_where_free_air_is_as_cold_as_the_ground`,
`ground_rises_out_of_the_winter_cold_between_500_and_3500_m_above_earths_sea`, `a_cell_has_the_temperature_of_the_tile_that_covers_most_of_it`,
`air_on_higher_ground_starts_with_the_same_radiation`. Twenty-six deliberate
faults are all caught: sign, zero missing or wrong, the planet's own lapse rate on Earth's height, sea floor counted, no cell areas, exponent, first pass off, second pass on bare
ground, quick climate off, the sea's temperature behind the first rain everywhere, no floor under the plateau warming, and one for each term that counts
from the foot, with plateau warming tested before the ice sheets, in both snow lines and in the final temperature.
The last six: plateau warming on ice, twice its share in the snow line, the winter cold moved by 300 m, land temperature in the first rain pass for any cell with land,
and the start of the second pass not moved or moved the wrong way. The first four passed the climate tests of the second review, but the golden hashes caught them; that the start is moved at all is
still caught only by the golden hashes.

## Next
1. The owner's decision on the failing test.
2. The freezing of dry planets, and the quick climate at small oceans.
3. Finishing keeps the area of a small sea and adds water to it: a separate change.
4. Lakes and rivers on ice sheets, and the heights in biomes and population (table above).
5. The carbon references, a preset that is dry.
