# R28: continents that gather again (`feature/r28-continent-regathering`)

Owner-approved follow-up 3 of 4 to R24 (§6, §10 and §11 of `r24-ridge-production.md`). Built on engine 0.16.18, version tag
`0.16.18-r28`. The first model of this branch, a flow toward the pattern of sunken slabs, did not gather continents
and is gone (§3, §9).

**In short:** the continents gather because the model imposes a one-sided mantle flow of tuned strength. Where the slabs sank only
chooses its direction, and any other direction gathers them as well (§5.1).

## 1. Problem

After a supercontinent breaks up, the continents never gather again. On 32 worlds over 2 Gyr with the earlier model of this branch
none did. Its continents lie more evenly over the globe than the same continents placed at random.

**The earlier supercontinent figures were measured wrongly.** R24, R25, R30 and the first versions of R28 counted a supercontinent
when the largest connected landmass held 75 % of the continental crust. Continents strung together by narrow necks, all around the
globe, pass that. So does today's Earth once its shelves count as land. "Assemblies per Gyr" and "time assembled" in those notes
therefore do not say how often supercontinents formed.

## 2. How gathering is measured (`tectonics/shape.rs::gathering`)

Two numbers, taken on the 112 km mesh:

- **Body share.** Strip about 225 km from the edge of all continental crust, find the connected pieces, give the edge back. The body share is
  the largest piece's part of all continental crust. Its parts are joined over at least about 500 km.
- **Clustering (R\*).** The length of the mean position vector of the continental crust, divided by that of one round continent of the
  same area. 1 is a single disk, 0 is evenly spread.

A gathering starts at a body share of 0.75 and a clustering of 0.70, and ends when either falls below 0.65. Gaps under 50 Myr are
joined.

A broad ring around a sea up to about 70° across passes as well (tested on drawn shapes). `enclosed_sea` therefore gives the sea that the continents cut off,
with straits under about 500 km counted as closed. In the model it is 4.3 million km² on average while gathered (median 2.4, a tenth of the time
over 10.9, at most 29), against 4.0 at other times. The five reconstructions of Pangaea enclose 7–17 on average. So the model's
supercontinents are not rings more often than Pangaea was.

The limits were fixed before any model world was judged, from five published plate reconstructions put on the same mesh
(Merdith et al. 2021; Scotese 2016; Matthews et al. 2016; Torsvik & Cocks 2016; Wright et al. 2013):

| Earth | Body share | Clustering |
|---|---|---|
| Today | 0.50–0.76 | 0.50–0.52 |
| Pangaea, 320–160 Ma | 0.86–0.98 | 0.73–0.81 |
| Mean of the last 540 Myr | | 0.66–0.69 |

The reconstructions disagree about older times: 20 % of the time is gathered in Merdith's (0–1000 Ma), about 50 % in those of the last
410 Myr and 68 % in Scotese's. Rodinia is gathered in Scotese's only.

## 3. Why continents did not gather

Tested one change at a time on worlds not used before.

- **The rules for motion, collision and breakup allow it.** A test pull of 5 cm/yr toward one point gathered 8 of 8 worlds.
- **The slab flow had no measurable effect.** It followed the pattern of sunken slabs, which is even because trenches ring continents that
  are spread out. It stayed near 0.7 cm/yr. Clustering was 0.22 with it and 0.25 ± 0.05 without. Three times as strong, it only strung continents into
  belts.
- **Plates welded at first touch.** Continents that did meet froze into rings and arms around trapped seas.
- **Not causes:** breakup, the dispersal flow, the random mantle drive, trenches that start inside plates, the step length.

## 4. Earth references

| Topic | Finding | Source |
|---|---|---|
| One-sided overturn | Mantle convection with a stiff lower mantle settles into one downwelling hemisphere when continents are dispersed. They drift there and collide. Under the supercontinent an upwelling forms and the pattern turns over | Zhong, Zhang, Li & Roberts 2007, *EPSL* 261:551, [doi:10.1016/j.epsl.2007.07.049](https://doi.org/10.1016/j.epsl.2007.07.049) (abstract); McNamara & Zhong 2005 |
| Continents drift to downwellings | A supercontinent forms over sinking mantle, insulates the mantle beneath it, and the flow then reverses | Gurnis 1988, *Nature* 332:695 |
| Plate speeds | Median ≈ 4 cm/yr over the last 200 Myr | Zahirovic et al. 2015, *EPSL* 418:40 (abstract) |
| Slab sinking | 12 ± 3 mm/yr through the lower mantle, so ≈ 180 Myr for its 2200 km (our arithmetic; the rate falls with depth). The oldest slabs seen sank ≈ 300 Myr ago | van der Meer et al. 2010, *Nat. Geosci.* 3:36; van der Meer et al. 2018, *Tectonophysics* 723:309 |
| Resistance of a collision | Raising the Himalaya and Tibet holds India back with ≈ 5–6·10¹² N/m; ridge push on India ≈ 2.5·10¹² | Copley, Avouac & Royer 2010, *JGR* 115:B03410 (abstract) |
| Ridge push | ≈ 3·10¹² N/m (2–4) for mature floor | Parsons & Richter 1980; Turcotte & Schubert 2014, §6.20 |
| Convergence after contact | India's approach fell from ≈ 15 to ≈ 4 cm/yr between 50 and 35 Ma and goes on today. 2860–3600 km since 52 Ma | Copley et al. 2010; van Hinsbergen et al. 2012, *PNAS* 109:7659 |
| Length of a collision | 50–85 Myr from collision to the collapse of the mountain belt | Review article, [doi:10.1007/s11430-015-5102-x](https://doi.org/10.1007/s11430-015-5102-x) (search summary only; the article could not be opened). The range ends with the collapse of the belt, which is later than the end of the closing |
| Basal drag | Deep continental roots raise the traction ≈ 2–5 times; the model uses 2.5 | Conrad & Lithgow-Bertelloni 2006, *GRL* 33:L05312 (abstract) |
| Cadence | Assemblies ≈ 600–650 Myr apart, tenure ≈ 100–250 Myr | Nance, Murphy & Santosh 2014; Mitchell et al. 2021 |

## 5. Change (`tectonics/sim.rs`)

1. **Slab record** (`slab_dipole`). Each trench adds the floor that sinks there (convergence × length × √age) at its place in the mantle. The sum
   of positions fades over 300 Myr / mantle heat. Only its direction is used: the side on which more floor sank.
2. **Overturn** (`overturn`, `update_overturn`). A one-sided flow, `sin θ` at angle θ from its downwelling. Without a
   supercontinent it grows toward the slab direction and away from the last supercontinent's upwelling; under one it dies down. Both take 100 Myr / mantle heat.
   At full strength it runs at 5 cm/yr × mantle heat and drags plates at their base, continents 2.5 times harder.
3. **What counts as a supercontinent** in the simulation. The largest landmass must still hold 65 % of the continental crust, and the clustering must now reach 0.55 (§5.2).
4. **Collisions** (`track_collisions`). Two continents press on each other for 70 Myr before their plates weld. The clock runs back while they
   do not, and goes on when one of the plates joins a third. The resistance is nominally 2.75 cm/yr in the model's units; it was 20.
5. **Unchanged:** the push on rift halves, the dispersal flow, slab pull, breakup.

| Number | Value | Where it comes from |
|---|---|---|
| Collision resistance | 2.75 cm/yr, nominal | published: 5.5·10¹² against 3·10¹² N/m for ridge push, which is 1.5 cm/yr in the model. Copley et al. take 2.5·10¹² for ridge push, which would give 3.3. Only about 70 % of the cells along a straight front count as convergent, so the resistance in effect is about 1.3 ridge pushes, not 1.8 |
| Time before welding | 70 Myr | **a modeling choice** inside a reported 50–85 (seen as a search summary only, and measured to the collapse of the belt, §4). 60, 70 and 80 give the same result within the errors, 30 gathers half as many worlds |
| Growth of the overturn | 100 Myr | **a modeling choice**: about half the time a slab takes through the lower mantle; no source gives the growth itself |
| Fading of the slab record | 300 Myr | **a modeling choice**, bounded by the oldest slabs seen |
| Speed of the overturn | 5 cm/yr | **tuned.** Near Earth's median plate speed; no published value for the overturn itself was found. 4 gathers for 9 % of the time, below the 10 % asked |
| Clustering limit | 0.55 | **tuned**, between today's Earth (0.52) and Pangaea (0.73) |
| Weight of the old upwelling | 2 | **a modeling choice**: a fully warmed upwelling outweighs the slabs |

So two numbers are tuned and four are modeling choices.

### 5.1 What gathers the continents

The slabs do not. A reviewer replaced the direction or the strength of the flow (ochre133–148, 2 Gyr; the last row on the first 8):

| Flow | Gather again | Time gathered (%) | Clustering |
|---|---|---|---|
| This model | 16 of 16 | 16.5 | 0.60 |
| Toward a fixed random point | 16 of 16 | 20.7 (+4.2 ± 3.5) | 0.64 |
| Toward the side opposite the slabs | 16 of 16 | 20.1 (+3.6 ± 3.6) | 0.65 |
| Without the push away from the last supercontinent | 16 of 16 | 16.8 (+0.3 ± 2.8) | 0.63 |
| No flow | 3 of 16 | 0.2 (−16.4 ± 2.3) | 0.32 |
| Strength in proportion to how one-sided the slabs are | 3 of 8 | 0.8 | 0.43 |

The one-sided part of the slab record is only 13 % of its total. The model uses its direction and ignores that it is small. Nothing
simulated here produces a flow of this strength by itself. That convection with a stiff lower mantle and dispersed continents becomes one-sided is taken from published models (§4),
and its speed is tuned. The slab direction stays because the flow should sink where floor sinks, not because the result needs it.

Longer collisions are needed as well: with welding at first touch and the old resistance, 1 of 16 worlds gathers again (0.4 % of the time).

### 5.2 The simulation's own supercontinent state

The simulation treats the continents as a supercontinent for 51 % of the time (ochre133–164), the measure of §2 for 14 %. In that state three things happen:
the overturn dies down, the upwelling under the landmass and with it the dispersal flow grow (both over 100 Myr), and the rifting clock runs. A spell lasts 139 Myr on average, and 43 % of the spells reach
the measure's limits. The state therefore covers assembly and breakup, not only the gathered time.

The same limits applied to the plate reconstructions:

| | Simulation's state (% of time) | Gathered (§2) |
|---|---|---|
| Model | 51 | 14 |
| Earth, 0–410 Ma, five reconstructions | 64–86 | about 50; Scotese 68 |
| Earth, 0–1000 Ma, Merdith / Scotese | 47–53 / 81–82 | 20 / about 60 |

On Earth the state holds for most of the time from about 350 to 60 Ma, before, during and well after Pangaea (320–160 Ma). A limit at the
measure's own 0.70 would switch the overturn off only once the continents are fully gathered and back on as soon as they loosen, which leaves the mantle no memory
of a supercontinent that is breaking up. So the loose limit is the more realistic one, and it stays.

### 5.3 Relation to the R19 design

[R19](r19-mantle-convection.md) §2–3 planned this process differently. R28 replaces its gathering phase and its switch between phases. The rest of R19 stays open.

| R19 | R28 | Why |
|---|---|---|
| Mantle term of 1–3 cm/yr, slab pull stays the main driver | 5 cm/yr at full strength; 2.3 on average, because the overturn stands at 0.47 of full strength over time | 3 cm/yr gathers 5 of 8 worlds for 6 % of the time, 4 gathers them for 9 %. While it is strong, the flow drives continents as much as slab pull does. That is a departure from Forsyth & Uyeda 1975 |
| Two-sided flow after assembly, one upwelling under the supercontinent and one opposite | one upwelling, under the supercontinent, whose flow runs away from it toward the far side | that dispersal flow existed before and is unchanged. The second upwelling is not modeled, so nothing pushes fragments off the far side |
| Next supercontinent about 90° from the last (Mitchell et al. 2012) | median 120°, middle half 92–151°, 30 % within 60–120° (56 pairs, ochre101–132) | the overturn grows away from the old upwelling and the dispersal flow converges opposite it. This misses R19's target of 90 ± 30° |
| Plumes and dynamic topography follow the mantle phase | not built | outside R28 |

## 6. Results (32 worlds used for nothing before, ochre101–132, 2 Gyr)

Criteria, seeds and settings were fixed before the runs. **All criteria are met.** ochre133–164 were left untouched. Before is this branch
with the slab-pattern flow (ffa8b3f). Means after 400 Myr, ± the standard error of the paired difference.

| | Before | Now | Limit | Met | Earth |
|---|---|---|---|---|---|
| Worlds that gather again after a breakup | 0 of 32 | 29 of 32 | at least half | yes | |
| Time gathered (%) | 0 | 14.1 ± 1.8 | 10–50 | yes | 20–68 |
| Core share | 0.737 | 0.802 ± 0.003 | at most 0.02 lower | yes | 0.74–0.76 |
| 99th-percentile seafloor age (Myr) | 239.1 | 222.9 ± 2.0 | at most 5 higher | yes | ≈ 180 |
| Median plate speed (cm/yr) | 3.18 | 3.69 ± 0.05 (+16 %) | within 20 % | yes | ≈ 4 |
| Clustering | 0.229 | 0.587 ± 0.011 | | | 0.66–0.69 |
| Body share | 0.409 | 0.591 ± 0.012 | | | |
| Mean seafloor age (Myr) | 56.1 | 59.5 ± 0.5 | | | 64 |
| Plates | 22.8 | 20.8 ± 0.4 | | | |
| Speed of continents (cm/yr) | 1.38 | 2.00 ± 0.03 | | | |
| Trapped seas over 0.25 million km², total (million km²) | 2.3 | 1.6 | | | 1–12 |
| Coast with trenches (%) | 48.3 | 48.3 | | | 14–19 |
| Trenches (thousand km) | 108.7 | 93.0 | | | 62.8 |

**Against master.** A reviewer ran master (a9cbf10) and this branch on ochre133–164, again unused before, with their own tools:

| | Master | Now | Difference |
|---|---|---|---|
| Worlds that gather again after a breakup | 0 of 32 (one gathers for the first time, at 160 Myr) | 32 of 32 | |
| Time gathered (%) | 0.0 | 14.4 | +14.4 ± 1.5 |
| Clustering | 0.247 | 0.591 | +0.343 ± 0.011 |
| Core share | 0.733 | 0.797 | +0.065 ± 0.002 |
| 99th-percentile seafloor age (Myr) | 235 | 222 | −13 ± 2 |
| Median plate speed (cm/yr) | 3.19 | 3.67 | +0.48 ± 0.05 (+15 %) |
| Plates | 24.1 | 20.9 | −3.3 ± 0.3 |
| Trapped seas over 0.25 million km², total (million km²) | 1.14 | 1.55 | +0.4 ± 0.3, **no improvement** |
| Land (% of globe) | 24.9 | 27.0 | +2.0 ± 0.1 |

Cycle on ochre101–132:

- **The starting supercontinent** ends after 154 Myr on average, between 100 and 220 Myr (19 worlds); before 162, between 40 and 280.
- **The next one** follows after a median of 380 Myr. In 3 of the 19 worlds none comes within 2 Gyr.
- **New gatherings:** 1.2 per Gyr, 113 Myr long on average, the longest 220 Myr.
- **Distances between continents** change by 4.1 / 16.8 / 25.8° over 20 / 100 / 190 Myr. Earth: 3.9–6.0 / 14–18 / 20–25°. Before: 2.8 / 10.4 / 15.6° (16 other worlds).

### Step length

Two continents weld after exactly 70 Myr at steps of 1, 2, 5 and 10 Myr (unit test). Whole worlds, ochre1–8:

| Step (Myr) | Clustering | Time gathered (%) | Gather again | Welds per world | p99 floor age (Myr) |
|---|---|---|---|---|---|
| 1 | **0.554 ± 0.010** | 11.6 ± 3.0 | 7 of 8 | 52.5 | 222 |
| 2 (default) | 0.594 | 16.4 | 8 of 8 | 46.3 | 222 |
| 5 | 0.604 ± 0.008 | 14.5 ± 2.4 | 7 of 8 | 45.4 | 225 |
| 10 | 0.587 ± 0.009 | 15.3 ± 3.2 | 8 of 8 | 42.4 | 242 |

**One miss:** every difference had to stay within 3 standard errors, and clustering at 1 Myr steps is 4 below. With eight more worlds it is 0.030 ± 0.013
lower, with 13 % more welds. The earlier model had a similar offset at 1 Myr, so the new welding rule is probably not the cause. Mean floor age
rises with the step (55 to 73 Myr).

### Finished worlds (Standard)

At 400 Myr on 16 worlds (terraforge, alpha, kepler, beta, ochre101–112), terrain only, paired:

| | Before | Now | Difference | Earth |
|---|---|---|---|---|
| Land (% of globe) | 25.1 (22–29) | 25.4 (19–30) | +0.3 ± 0.9 | 29 |
| Land above 2 km (% of land) | 5.7 | 7.9 | +2.3 ± 0.7 | ≈ 11 |
| Highest ground (km) | 4.7 (4.0–6.7) | 4.7 (4.2–5.5) | 0.0 ± 0.2 | |

**R7** on terraforge, alpha, kepler and beta, no hard failures: 0.871 at 400 Myr (earlier model 0.866) and 0.924 at 2000 Myr (0.827 with the earlier
model, 0.887 before R28). The land share now varies more: kepler has 19–20 % of land.

## 7. `continent_shape` and `seafloor_age`

`seafloor_age` passes: mean 60.8 Myr, 99th percentile 220.5 Myr, limit 245.

**`continent_shape` fails one check, and neither the test nor a limit was changed.** On terraforge the largest landmass holds 75 % of the crust for 47.5 % of
the time, limit 45 %. That is the old measure (§1), which joins continents over narrow necks. The other limits hold (table).

| Eight test worlds, 3 Gyr | Old measure | New measure (§2) | Limit |
|---|---|---|---|
| Assemblies per Gyr | 2.12 | 1.38 | 0.59–2.19 |
| Spacings under 200 Myr | 1 of 48 | 2 of 29 | ≤ 20 % |
| Time assembled, terraforge | **0.475** | 0.137 | < 0.45 |
| Time assembled, all eight | 0.45–0.62 | 0.14–0.24 | (terraforge only) |
| Longest, terraforge / all (Myr) | 280 / 640 | 210 / 250 | ≤ 600 (terraforge only) |
| Lowest / mean fatness while dispersed, terraforge | 0.42 / 0.63 | same | > 0.30 / > 0.45 |

Core share is 0.81 / 0.78 / 0.78 at 1 / 2 / 3 Gyr (limit 0.70).

Proposed, for the owner to decide: take the assemblies, spacings, tenures and share of time from `GatheringCycle`, and keep every limit, the seeds and the other
checks. With that change the test passes.

**`extreme_settings` fails one check too:** `the_smallest_planet_takes_the_longest_steps` (0.3 Earth radii, 10 Myr steps, 60 Myr) finds 48 km of sediment on one cell, limit 40 km. This
is the known fault that drops leftover sediment on one cell, which has its own change. Master breaks the same limit on all 12 seeds tried
within 200 Myr, and passes the test because it stops at 60 Myr. R28 makes these piles about twice as thick there (median of the 12 worst 98 → 195 km). At default settings
the thickest sediment is the same (13–15 km before, 13–18 km now, 10 worlds).

## 8. Open

- **Continents are still less clustered than Earth's** over the last 540 Myr (0.59 against 0.66–0.69).
- **Trenches still ring half of every coast.** On Earth it is 14–19 %. This belongs to the R25 follow-up.
- **The overturn's speed is tuned**, and one convection field is still written as separate terms (upwelling, dispersal flow, overturn).
- **A plate that splits during a collision** starts a new clock on the half that gets the new number.
- **Trench length in the slab record** is the square root of the cell's area. No test tells that from the mean cell spacing.

## 9. History

The earlier models of this branch dragged plates toward the one-sided and two-sided parts of the slab pattern: normalized by the amount of slab at 10 and 11 cm/yr,
then growing with that amount at 6 cm/yr. Each was tuned to the share of time in which the largest landmass held 75 % of the crust. Measured as in §2, the last one
left clustering unchanged. Its notes, tables and tuning are in this file's history up to ffa8b3f. The reviews also corrected its text: the weight
of the two-sided part, given as 2.7–4.4, depends on the lid and ranges from 1.4 to 4.9, and the false push beyond 108° was 40 % of the pull, not weak.

## 10. Commands

```
cargo run -p terraforge-worldcore --release --example supercontinent_cycle            # 8 seeds × 3 Gyr, both measures
CYCLE_TRACE=1 cargo run -p terraforge-worldcore --release --example supercontinent_cycle -- alpha 900 30  # overturn, body share and clustering over time
PREVIEW_TERRAIN_ONLY=1 cargo run -p terraforge-worldcore --release --example preview -- out/<seed> <seed> standard
```
