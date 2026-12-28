# Handoff: climate of planets with a small ocean (`feature/small-ocean-climate-pr1`)

## Status
Engine 0.16.21-ocean1 on master c90018f (0.16.21), SPEC entry under the same tag, goldens blessed (30 of 50 hashes: climate and later stages).

**One test fails, on purpose, until the owner decides:** `the_smallest_ocean_stays_a_sea_and_does_not_flood_the_land` (`tests/extreme_settings.rs`). Its
world was frozen (−53 °C) and is now at −0.8 °C, so it has running water: lakes cover 1.7 % of the planet, over the limit of 1 %. Six
fresh worlds (lark1–6, ocean 0.05, 200 Myr):

| | lark1 | lark2 | lark3 | lark4 | lark5 | lark6 |
|---|---|---|---|---|---|---|
| Lakes, % of the planet | 0.91 | 0.90 | 1.36 | 1.23 | 1.34 | 1.61 |
| Lakes, % of land | 1.16 | 1.22 | 1.77 | 1.61 | 1.71 | 2.09 |
| Mean temperature (°C) | 10.9 | 10.4 | 13.0 | 9.6 | 0.2 | 8.8 |

## What
- `climate/atmosphere.rs`: `column_foot` is the height where a standard atmosphere has its mean pressure over the ground. `Radiative::standing_at` turns it
  into forcing, with Earth's 213.6 m (`EARTH_COLUMN_FOOT_M`) as zero. Nothing is tuned.
- `climate/mod.rs`: the first pass takes bare ground, the second the surface of the ice sheets. `climate/quick.rs` (carbon cycle): bare ground.
- Arid preset: aerosol 0.2 → 0.1, and a description that fits the result.
- `a_frozen_planet_without_an_ocean_is_not_flooded` now gets 80 % of the sunlight and checks that it is below −20 °C. Limit and seed as before.

## Result
Criteria, seeds and settings were fixed before the runs. Draft, 400 Myr; tern101–112 were kept back for one final run. Before → after (°C):

| Ocean | 0.05 | 0.2 | 0.3 | 0.42 | 0.5 | 0.6 | 0.86 | default (12) |
|---|---|---|---|---|---|---|---|---|
| tern101–106 | −49 → 7.3 | −27 → 8.7 | −26 → 9.5 | −21 → 10.9 | −18 → 10.1 | −6 → 11.7 | 16.1 → 15.4 | 14.7 → 14.8 |
| dune-1–3 | −51 → 3.4 | −25 → 2.8 | −19 → 4.8 | −16 → 8.7 | −16 → 9.0 | −10 → 11.1 | 16.6 → 15.7 | 14.8 → 14.9 |

- Earth validation: every figure as before. Scorecard on four Standard worlds: +0.002 to +0.006, no hard failures.
- Default worlds change by +0.13 ± 0.14 °C (−0.62 to +0.90); the dune worlds by up to +1.23. Low worlds cool, high worlds warm.
- Arid with aerosol 0.1: 15.8 °C, 11 % of land under ice or tundra (0.2: 3.2 °C, 51 %).
- Climate time: the rule takes 1–3 ms of about 4.6 s.

**Arid is not arid.** Standard, 400 Myr, lark1–3, share of land (%), mean of three:

| | Forest | Grassland, savanna | Shrubland | Desert | Ice, tundra, alpine | Lakes, wetland |
|---|---|---|---|---|---|---|
| Arid, all land | 48 | 21 | 8 | 7 | 13 | 3 |
| Arid, over 500 km from the sea | 50 | 21 | 3 | 4 | 18 | 4 |
| Default, all land | 38 | 20 | 11 | 10 | 12 | 8 |
| Default, over 500 km from the sea | 28 | 28 | 14 | 13 | 6 | 10 |

Rain on its land is 950 mm a year, against 860 mm in default worlds. A preset that is dry needs another change (open).

## R28 did not warm small oceans
The 8 and 4 °C reported for 12 worlds at ocean 0.2 and 0.3 were chance. On 24 fresh worlds (wren1–24), 0.16.20 against 0.16.21, the change is −2.4 ± 2.0 and
−1.1 ± 1.6 °C. Swapping one factor at a time at 0.2, the reviewer's 12 gain 7.4 ± 2.0 °C from where land and high ground lie, 12 fresh worlds −0.8 ± 1.6.
Without snow and ice the change is +0.3 ± 0.3 °C on these 24. With this change it is −1.7 ± 1.1 °C.

## Known limits
- **"No small-ocean world below 0 °C" is missed:** 2 of 9 worlds at 0.05 (tern101 −7.3, dune-2 −10.7 °C) and 3 of 33 at 0.2 (dune-2 −6.1, wren5 −3.2, wren9
  −6.3 °C). The dune means at 0.05, 0.2 and 0.3 also miss the target of 5–15 °C.
- **Strong gravity:** ocean 0.3 stays frozen at 20 and 30 m/s² (−34 → −14, −33 → −17 °C). At the default ocean 30 m/s² cools by 2.1 °C. Two worlds each.
- **The quick climate misses such freezing.** At 0.2 it is 13–14 °C too warm in two of ten worlds (wren5, wren9), 7 and 4 °C too cold in two others. The
  tectonic carbon cycle uses it for weathering. Where it is too warm, it weathers rock that is really frozen, so CO₂ settles too low, and the rise of CO₂
  that would thaw a cold planet does not come. Where it is too cold, CO₂ settles too high. With tectonic CO₂ three worlds each end at −8 to
  +8 °C (0.2; 208–304 ppm) and −6 to +7 °C (0.3; 150–237 ppm); default worlds change by at most 0.2 °C. Fixed CO₂, the default, is not affected.
- A planet with a small ocean freezes at 10 % less sunlight in this model (measured on engine 0.16.19); published climate models of land planets hold to about 77 % of
  Earth's sunlight (read only as extracts, not in the papers).

## Tests
`air_column_stands_on_the_ground`, `high_ground_warms_the_air_at_the_sea_by_its_lapse`, `raised_continents_stay_about_as_warm`, `earth_column_foot`. Eight deliberate
changes to the code (sign, zero missing or wrong, sea floor counted, each pass off, both off, quick climate off) are all caught.

## Next
1. The owner's decision on the failing test.
2. Finishing keeps the area of a small sea and adds water to it: a separate change.
3. The freezing of dry planets, the quick climate at small oceans, the carbon references, a preset that is dry.
