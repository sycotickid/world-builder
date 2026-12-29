# R28: continents that gather again (`feature/r28-continent-regathering`)

Owner-approved follow-up 3 of 4 to R24 (§6, §10 and §11 of `r24-ridge-production.md`). Released as engine 0.16.21 (SPEC v0.4.33).
Most figures were measured on engine 0.16.19 with this change; 0.16.20 changed only the landforms stage, so the plates move the same. The first model of this branch, a flow toward the pattern of sunken slabs, did not gather continents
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
joined. A world **gathers again** if one of its gatherings follows an earlier one.

A broad ring around a sea up to about 70° across passes as well (tested on drawn shapes). `enclosed_sea` therefore gives the sea that the continents cut off,
with straits under about 500 km counted as closed. In the model it is 4.8 million km² on average while gathered (median 2.8, a tenth of the time
over 13.5, at most 29; ochre181–204), against 4.2 at other times. The five reconstructions of Pangaea enclose 7–17 on average. So the model's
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

The figures in this section come from engines before 0.16.19 unless it says otherwise.

1. **Slab record** (`slab_dipole`). Each trench adds the floor that sinks there (convergence × length × √age) at its place in the mantle. The sum
   of positions fades over 300 Myr / mantle heat. Only its direction is used: the side on which more floor sank.
2. **Overturn** (`overturn`, `update_overturn`). A one-sided flow, `sin θ` at angle θ from its downwelling. Without a
   supercontinent it grows toward the slab direction and away from the last supercontinent's upwelling; under one it dies down. Both take 100 Myr / mantle heat.
   At full strength it runs at 5 cm/yr × mantle heat and drags plates at their base, continents 2.5 times harder.
3. **What counts as a supercontinent** in the simulation. The largest landmass must still hold 65 % of the continental crust, and the clustering must now reach 0.55 (§5.2).
4. **Collisions** (`track_collisions`). Two continents press on each other for 70 Myr before their plates weld. The clock runs back while they
   do not, stops at 70 Myr and goes on when one of the plates joins a third. The resistance is nominally 2.75 cm/yr in the model's units; it was 20.
   Both follow mantle heat, and the clock follows the size of the planet (§5.4).
5. **Shortening** thickens the crust with the convergence rate only, not with mantle heat a second time (§5.4).
6. **Unchanged:** the push on rift halves, the dispersal flow, slab pull, breakup.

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
| This model | 15 of 16 | 16.5 | 0.60 |
| Toward a fixed random point | 16 of 16 | 20.7 (+4.2 ± 3.5) | 0.64 |
| Toward the side opposite the slabs | 15 of 16 | 20.1 (+3.6 ± 3.6) | 0.65 |
| Without the push away from the last supercontinent | 15 of 16 | 16.8 (+0.3 ± 2.8) | 0.63 |
| No flow | 3 of 16 | 0.2 (−16.4 ± 2.3) | 0.32 |
| Strength in proportion to how one-sided the slabs are | 3 of 8 | 0.8 | 0.43 |

The one-sided part of the slab record is only 13 % of its total. The model uses its direction and ignores that it is small. Nothing
simulated here produces a flow of this strength by itself. That convection with a stiff lower mantle and dispersed continents becomes one-sided is taken from published models (§4),
and its speed is tuned. The slab direction stays because the flow should sink where floor sinks, not because the result needs it.

Longer collisions are needed as well: with welding at first touch and the old resistance, 1 of 16 worlds gathers again (0.4 % of the time).

### 5.2 The simulation's own supercontinent state

On engine 0.16.19 the simulation treats the continents as a supercontinent for 48 % of the time and the measure of §2 for 17 % (ochre181–204). Before it, on ochre133–164, it was 51 and 14 %. In that state three things happen:
the overturn dies down, the upwelling under the landmass and with it the dispersal flow grow (both over 100 Myr), and the rifting clock runs. A spell lasts 139 Myr on average, and 43 % of the spells reach
the measure's limits. The state therefore covers assembly and breakup, not only the gathered time.

The same limits applied to the plate reconstructions:

| | Simulation's state (% of time) | Gathered (§2) |
|---|---|---|
| Model | 48 | 17 |
| Earth, 0–410 Ma, five reconstructions | 64–86 | about 50; Scotese 68 |
| Earth, 0–1000 Ma, Merdith / Scotese | 47–53 / 81–82 | 20 / about 60 |

On Earth the state holds for most of the time from about 350 to 60 Ma, before, during and well after Pangaea (320–160 Ma). By that comparison the limit of 0.55 is
not too loose.

The outcome speaks partly for a stricter limit. A trial at the measure's 0.70 (16 worlds, ochre101–116, 2 Gyr, engine before 0.16.19; not adopted):

| | 0.55 (used) | 0.70 | Earth |
|---|---|---|---|
| Simulation's state (% of time) | 49 | 43 | 47–86 |
| Time gathered (%) | 12.4 | 37.0 ± 2.3 | 20–68 |
| Clustering | 0.581 | 0.664 ± 0.008 | 0.66–0.69 |
| Mean length of a gathering (Myr) | 120 | 160 | 100–250 |
| New gatherings per Gyr | 1.0 | 2.2 | ≈ 1.6 |
| 99th-percentile seafloor age (Myr) | 223 | 227 ± 3 | ≈ 180 |
| Median plate speed (cm/yr) | 3.73 | 3.78 ± 0.05 | ≈ 4 |

At 0.70 the flow lasts until the continents have closed up, so they gather more tightly, for longer and more often. Earth's 1.6 per Gyr comes from published spacings of
600–650 Myr, not from this measure. By these seeds 0.55 and 0.70 are equally far from it; a second reviewer found 1.3 and 2.6 per Gyr on other seeds.

**0.55 stays, because the owner wants supercontinents not too often.** The cost is plain: the continents are gathered for 17 % of the time and clustered at 0.60, both below Earth.

### 5.3 Relation to the R19 design

[R19](r19-mantle-convection.md) §2–3 planned this process differently. R28 replaces its gathering phase and its switch between phases. The rest of R19 stays open.

| R19 | R28 | Why |
|---|---|---|
| Mantle term of 1–3 cm/yr, slab pull stays the main driver | 5 cm/yr at full strength; 2.3 on average, because the overturn stands at 0.47 of full strength over time | at 3 cm/yr 4 of 8 worlds gather again, for 6 % of the time, 4 gathers them for 9 %. While it is strong, the flow drives continents as much as slab pull does. That is a departure from Forsyth & Uyeda 1975 |
| Two-sided flow after assembly, one upwelling under the supercontinent and one opposite | one upwelling, under the supercontinent, whose flow runs away from it toward the far side | that dispersal flow existed before and is unchanged. The second upwelling is not modeled, so nothing pushes fragments off the far side |
| Next supercontinent about 90° from the last (Mitchell et al. 2012) | median 113°, middle half 77–150°, 40 % within 60–120° (55 pairs, ochre181–204, engine 0.16.19) | the overturn grows away from the old upwelling and the dispersal flow converges opposite it. This misses R19's target of 90 ± 30° |
| Plumes and dynamic topography follow the mantle phase | not built | outside R28 |

### 5.4 Other mantle heats and planet sizes

The second cold review found that R28 built far too much high ground in a hot mantle and that small planets lost land. Three causes, all exactly neutral at mantle heat 1 and one Earth radius:

- **The collision clock and resistance ignored mantle heat.** Plate speeds in the model are forces divided by the drag of the mantle, and a hotter mantle is weaker, so every push and pull scales with heat.
  The resistance of a collision is such a force and now scales too. The 70 Myr stand for an amount of convergence, which faster plates reach sooner, so the clock runs in proportion to heat.
- **Shortening counted heat twice.** Crust thickened with the convergence rate times mantle heat, but the rate already holds the faster plates. The extra factor is gone for collisions, their far field, flat slabs and the retroarc. Arc magma keeps it:
  a hotter mantle melts more. Master has the same fault. It shows less there, because its continents weld at first touch.
- **The clock ignored the size of the planet.** Continents cover the same share of any planet, so at 0.3 Earth radii they are 0.3 times as wide. The same 70 Myr of convergence consumed them, and the thin crust that grew back along the coasts lay below the sea.
  The clock now runs faster in proportion, which makes collisions alike in the share of a continent they take up. **This is a scaling argument, not a measurement:** nothing observed tells how long collisions last on other planets.

Which cause matters, by switching one at a time (jade1–8; difference from master):

| Heat 2, 1.2 Gyr | Land above 2 km | Mean land height |
|---|---|---|
| R28 as reviewed | +130 % | +75 % |
| and clock and resistance with heat | +63 % | +37 % |
| and heat out of collision shortening only | +45 % | +27 % |
| and heat out of all shortening (used) | +11 ± 6 % | +5 ± 3 % |

| 0.3 Earth radii, 600 Myr | Land (% of globe; master 25.7) |
|---|---|
| R28 as reviewed | 17.7 |
| No drowning of small pieces | 20.2 |
| Overturn off | 20.4 |
| Resistance 20 instead of 2.75 | 21.8 |
| Welding at first touch | 25.6 |
| Clock with the radius (used) | 25.2 |

Judged on eight other worlds (jade11–18), means after 400 Myr (after 300 Myr for the small planets):

| Master → now | Land above 2 km (% of globe) | Mean land height (m) | Land (% of globe) | Continental crust (% of globe) |
|---|---|---|---|---|
| Heat 1.4 | 3.8 → 4.5 (+0.7 ± 0.2) | 1013 → 1133 (+120 ± 38) | 25.0 → 27.7 (+2.7 ± 0.5) | 35.0 → 34.9 (−0.1 ± 0.0) |
| Heat 1.5 | 3.8 → 4.5 (+0.7 ± 0.2) | 1011 → 1134 (+123 ± 35) | 24.9 → 27.3 (+2.4 ± 0.5) | 35.0 → 34.9 (−0.1 ± 0.0) |
| Heat 2 | 4.7 → 5.7 (+1.0 ± 0.3) | 1162 → 1279 (+117 ± 50) | 24.9 → 27.9 (+3.0 ± 0.4) | 35.0 → 35.0 (−0.1 ± 0.0) |
| Heat 2.5 | 7.1 → 6.8 (−0.3 ± 0.3) | 1472 → 1391 (−81 ± 45) | 26.1 → 27.6 (+1.5 ± 0.4) | 35.1 → 35.2 (+0.1 ± 0.1) |
| 0.3 Earth radii | 8.4 → 9.7 (+1.3 ± 1.3) | 1599 → 1713 (+114 ± 136) | 26.0 → 25.9 (−0.1 ± 0.6) | 35.0 → 34.7 (−0.3 ± 0.1) |
| 0.5 Earth radii | 3.9 → 5.6 (+1.8 ± 0.6) | 1100 → 1261 (+161 ± 57) | 25.4 → 26.0 (+0.6 ± 0.7) | 34.9 → 34.7 (−0.2 ± 0.1) |

The goal set before the runs, at heat 1.4 and 1.5 at most 25 % more high ground and mean height than master, is met (+18 and +12 %).
At 0.5 Earth radii high ground stays 46 % above master (+15 % in mean height).

**Other planet sizes, measured by the second reviewer** (8 other worlds each, 1.2 Gyr, means after 400 Myr):

| Master → now | Land above 2 km (% of globe) | Mean land height (m) | Median plate speed (cm/yr) |
|---|---|---|---|
| 0.5 Earth radii | 2.8 → 5.5 (+2.6 ± 0.8) | 1003 → 1268 | 2.4 → 2.8 |
| 1.5 Earth radii | 1.9 → 2.8 (+1.0 ± 0.2) | 654 → 782 | 3.1 → 4.5 |
| 2 Earth radii | 1.0 → 1.8 (+0.9 ± 0.2) | 515 → 692 | 3.0 → 4.9 |

- **At 0.5 radii the gathering causes it:** with the overturn off high land covers 3.2 %. Probably 5 cm/yr is too much there, because it crosses a small planet twice as fast in angle; this was not tested.
- **At 2 radii the cause is open.** It is mainly neither the collision time (1.6 % with a plain 70 Myr) nor the overturn (1.9 % without it). Both larger planets stay below Earth's 3.1 %.

Gathering over 2 Gyr (engine 0.16.19 with these changes; jade11–16, four worlds in the rows without a master):

| | Gather again, master | Now | Time gathered (%) | New gatherings per Gyr |
|---|---|---|---|---|
| Heat 0.5 | 0 of 6 | 5 of 6 | 16 | 0.7 |
| Heat 2 | | 4 of 4 | 16 | 1.9 |
| 0.5 Earth radii | | 4 of 4 | 27 | 2.6 |
| 1.5 Earth radii | 1 of 6 | 4 of 6 | 7 | 0.6 |
| 2 Earth radii (4 worlds) | 0 of 4 | 1 of 4 | 2 | 0.1 |

## 6. Results

### Against master 0.16.19 (24 worlds used for nothing before, ochre181–204, 2 Gyr)

Master 0.16.19 moves sediment on the seafloor in a new way and solves the sea level again after it settles, which changes every world. So
everything was measured again, with criteria, seeds and settings fixed before the runs. Means after 400 Myr, ± the standard error of the paired difference.

| | Master | Now | Difference | Limit | Met | Earth |
|---|---|---|---|---|---|---|
| Worlds that gather again after a breakup | 1 of 24 | 21 of 24 | | at least half | yes | |
| Time gathered (%) | 0.0 | 16.9 | +16.9 ± 1.4 | 10–50 | yes | 20–68 |
| New gatherings per Gyr | 0.0 | 1.55 ± 0.15 | | at most 1.6 | yes, barely | ≈ 1.6 |
| Core share | 0.731 | 0.798 | +0.067 ± 0.004 | at most 0.02 lower | yes | 0.74–0.76 |
| 99th-percentile seafloor age (Myr) | 237.5 | 220.2 | −17.3 ± 2.2 | at most 5 higher | yes | ≈ 180 |
| Median plate speed (cm/yr) | 3.19 | 3.72 | +0.53 ± 0.06 (+17 %) | within 20 % | yes | ≈ 4 |
| Clustering | 0.275 | 0.595 | +0.320 ± 0.013 | | | 0.66–0.69 |
| Body share | 0.380 | 0.582 | +0.202 ± 0.011 | | | |
| Mean seafloor age (Myr) | 54.7 | 59.7 | +5.0 ± 0.8 | | | 64 |
| Plates | 24.1 | 20.9 | −3.2 ± 0.4 | | | |
| Speed of continents (cm/yr) | 1.30 | 2.06 | +0.76 ± 0.03 | | | |

A second reviewer measured this model on 32 other worlds with their own tool: 31 of 32 gather again (3 on master), 18.8 ± 1.4 % of the time, 1.50 ± 0.10 per Gyr, with plates 19 % faster (3.14 → 3.75 cm/yr, limit 20 %). Before the cap on the clock it was
31 of 32, 17.7 % and 1.52. Building a world to 400 Myr takes as long as on master (5 worlds).

**The gatherings are short, and some are one that closes again.** Half last 100 Myr or less, and 13 of 64 at most 50 Myr (18 of 91 on the reviewer's worlds). Joined over gaps under 200 Myr instead of 50, there are 1.4 per Gyr (1.3 on the reviewer's worlds).

**The cap on the clock changes little.** Without it, pairs that had pressed on each other for up to 272 Myr welded at once when they met again (14 of 368 welds within 10 Myr of it). On the same 24 worlds it changes the time gathered by −0.3 ± 2.1 points, clustering by −0.004 ± 0.007,
speed by 0.00 ± 0.03 cm/yr and land after 400 Myr by −0.09 ± 0.09 points; 21 instead of 23 worlds gather again.

**Master 0.16.19 does not change the gathering.** Without the cap, this branch before and after that merge gave the same on these worlds: 24 and 23 gather again, 18.0 and 17.2 % of the time, 1.55 and 1.60 new gatherings per Gyr, clustering 0.588 and 0.599.
So measurements on earlier engines still describe the gathering. New gatherings per Gyr range from 1.0 to 1.6 between sets of seeds.

**Land**, on the same worlds:

| | Master, 400–2000 Myr | Now | Difference | Difference at 2 Gyr |
|---|---|---|---|---|
| Land (% of globe) | 24.5 | 26.6 (21–30) | +2.0 ± 0.2 | +1.9 ± 0.5 |
| Mean height of the land (m) | 819 | 921 | +102 ± 15 | +67 ± 31 |
| Land above 2 km (% of globe) | 2.4 | 2.7 | +0.3 ± 0.1 | 0.0 ± 0.2 |
| Sea shallower than 200 m (% of globe) | 6.6 | 4.5 | −2.1 ± 0.1 | −2.2 ± 0.3 |

**Finished worlds**, measured by the second reviewer with the cap on the clock (12 worlds; before the landforms change of 0.16.20):

| | Master | R28 | Difference | Earth (ETOPO1) |
|---|---|---|---|---|
| Shelf sea at 2 Gyr (% of globe) | 4.5 | 3.3 | −1.2 ± 0.3 | 4.7 |
| Land above 2 km at 400 Myr (% of globe) | 1.4 | 2.2 | +0.7 ± 0.3 | 3.1 |
| Rain at 2 Gyr (mm/yr) | 1057 | 999 | −58 ± 24 (−5 %) | |
| Volcanic arcs, history (% of globe, 32 worlds) | 0.74 | 0.55 | −0.19 ± 0.02 | |
| Coast length, history (thousand km, 32 worlds) | 222 | 167 | −25 % | |

**On the released engine** (fennel, otter and zinnia, against engine 0.16.20):

| 3 Standard worlds, 0.16.20 → 0.16.21 | 400 Myr | 2 Gyr | Earth |
|---|---|---|---|
| Alluvial fans, total | 13 → 14 | 18 → 20 | |
| Meander belts, total | 6 → 16 | 5 → 18 | |
| Sea (% of globe) | 77.3 → 76.1 | 77.7 → 74.0 | 71 |
| Sea shallower than 200 m (% of globe) | 3.7 → 3.3 | 4.9 → 3.6 | 4.7 |
| Land above 2 km (% of globe) | 0.7 → 2.3 | 1.4 → 2.1 | 3.1 |
| Sea level against the model's zero (m) | 394 → 346 | 501 → 412 | |

Three worlds are few: single worlds differ either way. Fans stay as rare as before R28; Earth has far more.

**Shelf sea moves away from Earth's value, high land toward it.** The shorter coast explains most of the lost shelf: compact continents have less of it, and less of their crust lies under shelf seas.

**Towers are gone, at every step** (measured before the cap on the clock; with it the 24 worlds reach 7.9 km and 18.7 km of sediment at 2 Myr steps). Largest values over 2 Gyr, medians over worlds and the worst world:

| Step (Myr) | Worlds | Tallest cell, master (km) | Now | Thickest sediment, master (km) | Now |
|---|---|---|---|---|---|
| 2 | 24 | 7.1 (8.6) | 6.7 (8.7) | 16.4 (20.1) | 14.9 (16.3) |
| 2 | ochre165–172 | 6.6 (8.2) | 6.6 (7.9) | 16.6 (18.5) | 15.5 (16.7) |
| 5 | ochre165–172 | 6.7 (7.6) | 6.8 (7.6) | 16.1 (17.4) | 16.3 (18.2) |
| 10 | ochre165–172 | 6.0 (7.1) | 6.0 (7.9) | 15.9 (20.8) | 15.3 (17.5) |

On the smallest planet (0.3 Earth radii, 10 Myr steps, 12 worlds, 200 Myr) the tallest cell is 14.5 km (test limit 25) and the thickest sediment 27.1 km (limit 40).

**Little ocean** (before the cap; ocean 0.2 and 0.3, 10 worlds each, 400 Myr, finished at Draft quality; differences from master):

| | 0.2 | 0.3 |
|---|---|---|
| Sea, finished world (% of globe) | 43.3 → 41.5 (−1.8 ± 1.5) | 45.8 → 47.3 (+1.5 ± 0.6) |
| Mean temperature (°C) | −26.0 → −26.8 (−0.7 ± 4.0) | −23.6 → −23.1 (+0.5 ± 3.5) |
| Highest ground, history (km) | 9.1 → 9.2 | 8.9 → 8.7 |

Single worlds differ by up to 25 °C either way, so the criterion of 5 °C for each world, set for the first four, was missed on two of them. The means of ten
do not differ. With the cap, the reviewer's 12 other worlds at each ocean share were warmer than on master, by 8.2 ± 2.6 °C at 0.2 and 3.7 ± 2.6 °C at 0.3, and none froze over. **That warming was not reproduced on fresh worlds** (0.16.20 against 0.16.21, ± is one standard error): 24 worlds used for nothing before (wren1–24) give −2.4 ± 2.0 °C at 0.2 and −1.1 ± 1.6 °C at 0.3. Pooled with the reviewer's worlds the change is +0.7 ± 1.5 °C at 0.2 (44 worlds) and +0.5 ± 1.4 °C at 0.3 (36 worlds). In the reviewer's 12 worlds at 0.2, 7.4 of the 8.4 °C come from where land and high ground lie (swapping one factor at a time), and snow and ice amplify such differences: without them the change is 0.3 ± 0.3 °C on 24 worlds. With the climate of 0.16.22-ocean4 the same seeds come out colder with R28's terrain, by 2.4 ± 0.9 °C at 0.2 and 3.8 ± 0.9 °C at 0.3; the cause is not known. One of the ten worlds at 0.2 (basalt3) freezes over completely (−55 °C, 31 % sea); none does on master. The second reviewer found no cause in R28: its land happens to have gathered around 51° latitude. The sea at 0.3 is slightly larger.

### Against the first model of this branch (32 worlds, ochre101–132)

The tables from here to the end of §6 were measured on engines before 0.16.19, except the one marked otherwise.

Criteria, seeds and settings were fixed before the runs. **All criteria are met.** ochre133–164 were left untouched. Before is this branch
with the slab-pattern flow (ffa8b3f). Means after 400 Myr, ± the standard error of the paired difference.

| | Before | Now | Limit | Met | Earth |
|---|---|---|---|---|---|
| Worlds that gather again after a breakup | 0 of 32 | 27 of 32 | at least half | yes | |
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

**Against master 0.16.18.** A reviewer ran master (a9cbf10) and this branch on ochre133–164, again unused before, with their own tools:

| | Master | Now | Difference |
|---|---|---|---|
| Worlds that gather again after a breakup | 0 of 32 | 30 of 32 | |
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

**Slow crust stood still at short steps. This is fixed.** The crust was resampled onto the mesh every 5 steps, and each resampling rounds the motion since the last one to
whole cells of 112 km. A plate that moved less than half a cell did not move its crust at all. Distance covered by the crust against the plate's own
motion, over 200 Myr on the Draft mesh:

| Time between resamplings | 1 cm/yr | 1.5 | 2 | 3 |
|---|---|---|---|---|
| 2.5 Myr (0.5 Myr steps before) | 0 | 0 | 0 | 0.46 |
| 5 Myr (1 Myr steps before) | 0 | 0.63 | 1.22 | 1.01 |
| 10 Myr (2 Myr steps; now every step up to 10 Myr) | 1.21 | 1.01 | 1.00 | 1.08 |

Resampling, and the check for small shards, now run every 10 Myr, or at the first step after that when the step does not divide 10. At the default step that is the same thing: a 2 Gyr world is identical byte for byte. Nothing was tuned.

Whole worlds at 1 Myr steps, difference from the same seeds at 2 Myr steps:

| | Before the fix (ochre101–132) | After the fix (ochre133–164) |
|---|---|---|
| Time gathered (%) | +0.7 ± 2.4 | +2.7 ± 2.5 |
| Worlds that gather again | 27 of 32 (27 at 2 Myr) | 29 of 32 (30 at 2 Myr) |
| Clustering | **−0.027 ± 0.006** | −0.004 ± 0.008 |
| Body share | **+0.031 ± 0.008** | +0.013 ± 0.007 |
| Core share | **−0.012 ± 0.002** | +0.007 ± 0.002 |
| Mean seafloor age (Myr) | **−4.7 ± 0.6** | −0.5 ± 0.6 |
| Welds per world | **54.0 against 47.5** | 48.5 against 49.6 |

An earlier check on four worlds found half as much gathering at 1 Myr steps. That was chance: 32 worlds show no difference in the time gathered. The smaller
offsets were real and are gone, except 0.007 in core share. A slight lean toward more gathering at 1 Myr steps remains possible: a second reviewer found +6.3 ± 2.7 points on 16
other worlds. The 2 Myr runs of ochre133–164 are the reviewer's, measured with their own tool. On ochre101–116, run all three ways, the fix takes the
same offsets away.

**Longer steps**, on engine 0.16.19 before the cap on the clock (ochre165–172, difference from the same worlds at 2 Myr steps):

| | 5 Myr | 10 Myr | Master, 5 Myr | Master, 10 Myr |
|---|---|---|---|---|
| Time gathered (%) | −4.0 ± 4.6 | −6.0 ± 4.2 | | |
| Clustering | −0.007 ± 0.020 | +0.008 ± 0.010 | | |
| Worlds that gather again | 8 of 8 | 8 of 8 | | |
| Mean seafloor age (Myr) | +1.3 ± 1.5 | **+9.8 ± 1.2** | **+7.1 ± 1.1** | **+21.9 ± 1.0** |
| 99th-percentile seafloor age (Myr) | +2 ± 5 | **+16 ± 5** | **+10 ± 2** | **+51 ± 5** |

With the cap, the second reviewer compared 8 other worlds at 10 Myr steps with the same worlds at 2 Myr steps (1.2 Gyr, means after 400 Myr):

| 2 → 10 Myr steps | Now | Master |
|---|---|---|
| Land above 2 km (% of globe) | **+0.6 ± 0.2** | +0.2 ± 0.2 |
| Mean land height (m) | +117 ± 35 | +147 ± 23 |
| Mean seafloor age (Myr) | +8.7 ± 1.8 | +18.0 ± 0.9 |

So 10 Myr steps raise the land on both, but clearly more high ground appears only with R28. At 5 Myr steps none of the three differs (+0.1 ± 0.2, +16 ± 36, +1.5 ± 2.3).

Gathering does not depend on the step within the errors. **The seafloor still gets older with 10 Myr steps**, less than on master. Two continents weld after exactly 70 Myr at steps of 1, 2, 5 and 10 Myr (unit test).

### Finished worlds (Standard, engine before 0.16.19)

At 400 Myr on 16 worlds (terraforge, alpha, kepler, beta, ochre101–112), terrain only, paired:

| | Before | Now | Difference | Earth |
|---|---|---|---|---|
| Land (% of globe) | 25.1 (22–29) | 25.4 (19–30) | +0.3 ± 0.9 | 29 |
| Land above 2 km (% of land) | 5.7 | 7.9 | +2.3 ± 0.7 | ≈ 11 |
| Highest ground (km) | 4.7 (4.0–6.7) | 4.7 (4.2–5.5) | 0.0 ± 0.2 | |

**R7** on terraforge, alpha, kepler and beta, no hard failures: 0.871 at 400 Myr (earlier model 0.866) and 0.924 at 2000 Myr (0.827 with the earlier
model, 0.887 before R28). The land share now varies more: kepler has 19–20 % of land.

## 7. Tests

All tests pass on engine 0.16.21. `seafloor_age` passes (mean 61.5 Myr, 99th percentile 232.8, limit 245), and so does `extreme_settings`.

**`continent_shape` passes with a change the owner approved.** Its supercontinent part now uses the measure of §2 (`GatheringCycle`), and terraforge may be
assembled for at most 30 % of the time instead of 45 %. All other limits, the seeds and the other checks are as before.

- **The old measure** counts a supercontinent while the largest connected landmass holds 75 % of the continental crust, until it falls below 65 %. A neck one cell
  wide is enough to connect, so loosely joined continents counted as assembled, and the test read high for worlds whose continents were spread out.
- **The new measure** also asks that the parts are joined over at least about 500 km and that the crust is closely gathered.

| Eight test worlds, 3 Gyr | Old measure | New measure | Limit |
|---|---|---|---|
| Assemblies per Gyr | **2.42** | 1.21 | 0.59–2.19 |
| Completed spacings | 55 | 25 | ≥ 4 |
| Spacings under 200 Myr | 2 of 55 | 3 of 25 | ≤ 20 % |
| Time assembled, terraforge | **0.485** | 0.153 | < 0.30 (was 0.45) |
| Time assembled, all eight | 0.40–0.65 | 0.10–0.20 | (terraforge only) |
| Longest, terraforge / all (Myr) | 360 / 610 | 170 / 220 | ≤ 600 (terraforge only) |

The checks that do not depend on the measure:

| | 1 Gyr | 2 Gyr | 3 Gyr | Limit |
|---|---|---|---|---|
| Core share, mean / lowest world | 0.802 / 0.759 | 0.814 / 0.757 | 0.784 / 0.722 | > 0.70 / ≥ 0.65 |
| Thin strips, mean / highest world | 0.025 / 0.033 | 0.024 / 0.032 | 0.029 / 0.040 | < 0.042 / < 0.05 |
| Largest change in continental area (of the globe) | 0.007 | 0.003 | 0.007 | < 0.02 |

Fatness while dispersed on terraforge is 0.39 at the lowest and 0.59 on average (limits 0.30 and 0.45). When continents count as dispersed is still decided by the old
measure (`SupercontinentCycle`), so that this check stays as it was.

**The changed test still catches worlds that do not gather.** With the overturn switched off, the eight worlds assemble 0.04 times per Gyr (one assembly after the start in 24 Gyr),
and the test fails at the lower limit of 0.59. No spacing is completed either, where the test asks for four.

Earth's own share by this measure is uncertain: 20 % of the last 1000 Myr in Merdith's reconstruction, about 60 % in Scotese's (§2). The limit of 30 % suits the first, not the second.

**Four `landforms` tests failed on engine 0.16.19**, because their fixed worlds have another plate history. Two needed a megaflood, which ridge-9 no longer has. The other two showed faults of the
landforms stage that master had too: a filled pit 3.7 m above its way out on quartz and a river drop of 68.6 m on thistle. Engine 0.16.20 fixed both and moved the first two to the world cedar (`docs/handoff/landform-level-faults.md`).

## 8. Open

- **Continents are still less clustered than Earth's** over the last 540 Myr (0.60 against 0.66–0.69).
- **Trenches still ring half of every coast.** On Earth it is 14–19 %. This belongs to the R25 follow-up.
- **The flow is imposed and its speed is tuned** (§5.1), and one convection field is still written as separate terms (upwelling, dispersal flow, overturn).
- **Gatherings away from Earth's settings** (§5.4). Large planets gather rarely (2 Earth radii: 1 of 4 worlds, 2 % of the time). Hot mantles and small planets gather more often than Earth: 1.9 per Gyr at heat 2, 2.6 at 0.5 Earth radii.
- **High ground away from Earth's size** (§5.4). At 0.5 Earth radii it covers 5.6 % of the globe against 3.9 on master (5.5 against 2.8 on the reviewer's worlds), at 1.5 radii 2.8 against 1.9 and at 2 radii 1.8 against 1.0.
- **High ground at 10 Myr steps** covers 0.6 points more than at 2 Myr steps (§6).
- **Shelf seas are smaller than Earth's** (3.3 against 4.7 % of the globe in finished worlds at 2 Gyr, §6).
- **Resampling still rounds motion.** Plate events force a resampling too, on average one every 6.6 Myr altogether (engine before 0.16.19), and about a sixth of the time falls in intervals under 5 Myr, in which plates under about 1 cm/yr
  stand still. Carrying each plate's rounding error into the next interval would end this. It changes every default world, so it needs its own change.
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
