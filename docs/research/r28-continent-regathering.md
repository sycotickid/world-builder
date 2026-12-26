# R28: re-gathering of dispersed continents (`feature/r28-continent-regathering`)

Owner-approved follow-up 3 of 4 to R24 (§6, §10 and §11 of `r24-ridge-production.md`). First built on
engine 0.16.7. The present model, in which the weight of the slabs drives the flow, was measured on master with R25 (engine
0.16.16) and is engine 0.16.18. Merging engine 0.16.17 did not change the plate history. §8 covers the earlier models.

## 1. Problem

After a supercontinent breaks up, the continents rarely gather again. On master (0.16.16) 56 worlds
over 3 Gyr assemble 0.90 times per Gyr (Earth 1.0–1.7) and spend 17 % of the time assembled (Earth
25–40 %). R25 did not change this (0.73 → 0.71 per Gyr on its 32 seeds). Nothing in the model
gathers continents: plates move by slab pull, ridge push, collision resistance, trench suction and
an independent random mantle drive, and R24's dispersal flow carries continents away from the old
supercontinent and fades after it. Any later assembly is a chance meeting of random walks.

## 2. Earth references

| Topic | Finding | Source |
|---|---|---|
| Continents gather over downwellings | In convection models, continents drift toward the downwellings and gather over them. A supercontinent forms where slabs sink, insulates the mantle beneath it, and the flow then reverses | Gurnis 1988, *Nature* 332:695, [doi:10.1038/332695a0](https://doi.org/10.1038/332695a0) |
| Degree-1 / degree-2 cycle | Mantle convection with continents alternates between degree 1 (one downwelling hemisphere, where the supercontinent gathers) and degree 2 (two antipodal upwellings after it forms; the girdle's slabs sink between them) | Zhong, Zhang, Li & Wang 2007, *EPSL* 261:551, [doi:10.1016/j.epsl.2007.07.049](https://doi.org/10.1016/j.epsl.2007.07.049) |
| Slab-driven flow | Plate motions and the geoid follow from the slab history of the last ≈ 100–200 Myr | Ricard, Richards, Lithgow-Bertelloni & Le Stunff 1993, *JGR* 98:21895, [doi:10.1029/93JB02216](https://doi.org/10.1029/93JB02216); Lithgow-Bertelloni & Richards 1998, *Rev. Geophys.* 36:27 |
| Basal tractions | Mantle flow drags the plates at their base. Deep continental roots raise that traction ≈ 2–5 times over 100 km thick lithosphere; the model uses 2.5 | Conrad & Lithgow-Bertelloni 2006, *GRL* 33:L05312, [doi:10.1029/2005GL025621](https://doi.org/10.1029/2005GL025621) (abstract) |
| Slab graveyards | The oldest slabs still seen in the mantle subducted ≈ 300 Myr ago. That limits how long slabs can be seen; it does not measure how their pull fades. **The 300 Myr e-folding time is a modeling choice** | van der Meer, Spakman, van Hinsbergen, Amaru & Torsvik 2010, *Nat. Geosci.* 3:36, [doi:10.1038/ngeo708](https://doi.org/10.1038/ngeo708); van der Meer, van Hinsbergen & Spakman 2018, *Tectonophysics* 723:309, [doi:10.1016/j.tecto.2017.10.004](https://doi.org/10.1016/j.tecto.2017.10.004) (abstract) |
| Floor renewal | Ridges make, and trenches take back, ≈ 3.4 km² of ocean floor a year, about the same since 180 Ma. With an oldest floor of 180 Myr this gives ≈ 306 million km² of floor. The model uses the rate for its reference amount of slab | Rowley 2002, *GSA Bull.* 114:927 (abstract). Cogné & Humler 2006 find 2.7 ± 0.2 km², and Becker et al. 2009 fit the seafloor ages as well with a rate that varies |
| Introversion / extroversion | The next supercontinent forms by closing either the interior ocean (introversion: Pangaea) or the exterior ocean (extroversion: Pannotia) | Murphy & Nance 2003, *Geology* 31:873, [doi:10.1130/G19668.1](https://doi.org/10.1130/G19668.1); Murphy, Nance & Cawood 2009, *Gondwana Res.* 15:408 (abstract) |
| Orthoversion | Successive supercontinents center ≈ 90° apart. The next one forms along the great circle of the previous one's subduction girdle | Mitchell, Kilian & Evans 2012, *Nature* 482:208, [doi:10.1038/nature10800](https://doi.org/10.1038/nature10800) |
| Cadence | Assemblies ≈ 600–650 Myr apart; tenure ≈ 100–250 Myr; ≈ 25–40 % of the last 2 Gyr assembled | Nance, Murphy & Santosh 2014; Mitchell et al. 2021 (see R24 §6.1) |

Orthoversion is what a slab record predicts. The girdle that rings a supercontinent leaves a
ring of slabs in the mantle 90° from its center. Once the supercontinent breaks up, its
fragments drift outward onto that ring, then along it toward the part where most slab sank.
Introversion and extroversion are then the two ways that convergence can close an ocean.
Introversion also needs the interior ocean's old floor to start subducting. That is R25's
subduction-initiation work (now on master), which this change does not duplicate.

## 3. Change (`tectonics/sim.rs`)

1. **Slab record** (`SlabRecord`, `SimState::slabs`). Every step, each subducting boundary cell adds
   the floor that sinks there at its place in the mantle frame (the mesh is fixed in the mantle): convergence
   × step length × boundary length × slab buoyancy (`slab_weight`, ∝ √age, saturating at 80 Myr).
   Convergence is averaged over the neighbors on other plates. The record fades with an e-folding time of
   300 Myr / mantle heat (`SLAB_SINKING_MYR`), because slabs sink faster through a hotter, less stiff mantle.
   Only its one-sided (degree-1) and two-sided (degree-2) moments are kept: 9 numbers. A timeline starts
   with an empty record.
2. **Large-scale flow** (`SlabRecord::flow`). **The weight of the slabs drives the flow, so it grows with the amount
   that has sunk and fades when subduction stops.** The surface flow is the tangential projection of
   `(dipole + 3.2 · second_moment · x) / EARTH_SLAB_AMOUNT`. The reference amount is the floor that sinks on
   Earth in 300 Myr at 3.4 km² a year. Slabs spread evenly pull nowhere, a ring of slabs pulls the surface
   onto the ring, and a lone slab pulls at `sin θ (1 + 3.2 cos θ)`.
3. **The weight 3.2** (`DEGREE_2_RESPONSE`) is how much more strongly the surface answers the two-sided part of
   the load than the one-sided part. It was calculated for Stokes flow in a spherical shell (the propagator-matrix
   method of Hager & O'Connell 1981) with free-slip top and base, slabs spread over the depth, a lower mantle 50 times stiffer
   than the upper and a stiff lid. Six viscosity profiles give 2.7 to 4.4. The model's results were not
   measured across that range.
4. **Basal traction.** Each plate takes the torque of that flow over its cells, weighted by area and
   by keel grip (`1 + KEEL_DRAG`, 2.5 times under continents, the factor already used for drag), times
   `MANTLE_FLOW_CM_PER_YR` = 6 cm/yr × mantle heat × planet radius / Earth's radius, as Stokes flow scales. It joins the
   force balance and is divided by the plate's drag like every other force, so a plate with no other force moves at
   the speed of the flow beneath it. Plates smaller than about 2 % of the globe follow it more slowly, because
   the model sets a minimum drag.

6 cm/yr is the speed 90° from a lone slab as large as the reference amount. The model's slabs lie all around the
globe, so the flow under its continents is much slower. On the 32 worlds of §6:

| Time (Myr) | 50 | 100 | 200 | 300 | 400 | 600 | 800 | 1000 | mean 400–3000 |
|---|---|---|---|---|---|---|---|---|---|
| Flow under the continents (cm/yr) | 0.24 | 0.45 | 0.75 | 0.93 | 0.97 | 0.89 | 0.77 | 0.75 | 0.74 |
| Slab in the record (reference 25.1) | 2.7 | 5.7 | 11.3 | 15.7 | 18.8 | 23.3 | 25.6 | 26.8 | |

**Known limit: a lone slab pushes from far away.** With only two orders kept, a lone slab weakly pushes the surface
away beyond about 108° from it. In full Stokes flow a lone slab's pull is regional and close to zero beyond ≈ 85–100°.
The push comes from leaving out the higher orders, not from physics.

## 4. Does it still fit the current model?

- **Slab pull (R10, R25).** A slab pulls its own plate directly while it hangs from it. The record also
  counts it from the moment it sinks, so for that time it acts twice. At 5 cm/yr a slab takes ≈ 15 Myr to
  reach 660 km, and 15 of 300 Myr is about 5 % of a steady record. Both effects exist on Earth (Conrad &
  Lithgow-Bertelloni 2002, *Science* 298:207). Not corrected.
- **Dispersal flow (R24).** Both flows can pull fragments off an old supercontinent toward its girdle.
  They are not the same effect: in the earlier 10 cm/yr model, switching the dispersal flow off raised time
  assembled from 31 to 44 % and episodes over 600 Myr from 1 to 10 (24 seeds). Both stay.
- **Plate speed.** The median speed does not rise (3.20 → 3.18 cm/yr), so the flow does not drive the
  plates a second time on top of the random drive.
- **Subduction starts (R25), plumes (R11), rifting, cratons (R30).** None reads the slab record or the flow.
  Plates fall by 1.2, probably because continents are joined for more of the time.
- **Step length.** Only measured in the earlier 10 cm/yr model: on 8 seeds the pull raised time assembled by 23 ± 4
  points at 1 Myr steps, 19 ± 5 at 2 Myr and 23 ± 3 at 4 Myr. In the present model a unit test holds the
  record equal at different step lengths.

## 5. Choosing the strength

The rule was written down before the runs: on 24 seeds used for nothing else (marl1–24), 3 Gyr, take the weakest of
5, 6, 7, 8 and 9 cm/yr that meets every criterion and has 25–40 % of the time assembled. Then confirm it once
on 32 other unused seeds, with no second choice.

| Strength (cm/yr) | Assembled (%) | Per Gyr | Episodes over 600 Myr | Worlds assembled half the time | Median gap (Myr) | Result |
|---|---|---|---|---|---|---|
| 0 (master) | 16.7 | 0.89 | 1 of 80 | 1 of 24 | 420 | |
| 5 | 22.7 | 1.26 | 1 of 107 | 0 | 405 | too weak |
| **6** | 26.7 | 1.35 | 4 of 113 | 2 | 535 | meets all |
| 7 | 31.7 | 1.42 | 7 of 118 | 6 | 385 | fails: long episodes, half the time |
| 8 | 37.4 | 1.53 | 7 of 126 | 4 | 470 | fails: the same |
| 9 | 39.6 | 1.71 | 8 of 139 | 6 | 415 | fails: the same, and too often |

**The window is narrow: only 6 of the five passed.** One step weaker gathers too little, and one step stronger keeps
too many worlds assembled for too long.

## 6. Results (32 unused seeds, travertine1–32, 3 Gyr)

The criteria were written down before the runs. **One is missed: the median gap from the first breakup to the next assembly
is 645 Myr, limit 600.** The limit was not relaxed and the strength not chosen again. The gap rests on
20 worlds, and master's own median ran from 385 to 790 Myr over five sets of seeds.

Seafloor, plates, land and speed are means over 400–3000 Myr. ± is the standard error of the paired difference to
master. Master is the same build with the pull at 0. First breakup means the first time the largest landmass holds
less than 65 % of the continents.

| 32 worlds, 3 Gyr | Master | R28 | Difference | Limit | Met | Earth |
|---|---|---|---|---|---|---|
| Time assembled (%) | 14.0 | 25.9 | +11.9 ± 2.7 | above master by over 2 standard errors, at most 40 (target 25–40) | yes | 25–40 |
| Assemblies per Gyr | 0.90 | 1.25 | | 0.59–1.67 (target from 1.0) | yes | 1.0–1.7 |
| Spacings under 200 Myr | 5 % | 4 % | | ≤ 20 % | yes | none known |
| Mean length of an episode (Myr) | 127 | 178 | | 100–250 | yes | 100–250 |
| Episodes over 600 Myr | 0 of 106 | 6 of 140 (4.3 %) | | ≤ 5 % | yes | none |
| Worlds assembled at least half the time | 0 | 2 | | ≤ a tenth | yes | |
| First breakup, mean / median (Myr, 20 worlds) | 182 / 175 | 187 / 175 | | both 100–250 | yes | |
| First breakups after 250 Myr | 3 of 20 | 5 of 20 | | ≤ a third | yes | |
| Latest first breakup (Myr) | 330 | 290 | | none over 600 | yes | |
| Assembled at 600–900 Myr, against 1500–3000 Myr (%, worlds that start assembled) | 8 / 11 | 24 / 29 | | at most 1.25 times, or within 2 standard errors | yes | |
| **Median gap, first breakup to next assembly (Myr, 20 worlds)** | 385 | **645** (95 % range 465–860) | | 300–600 | **NO** | ≈ 430 |
| Core share at 1 / 2 / 3 Gyr | 0.736 / 0.716 / 0.707 | 0.730 / 0.716 / 0.705 | −0.006 / 0.000 / −0.002 (± 0.004) | at most 0.015 lower, ≥ 0.70 | yes | 0.74–0.76 |
| Thin share at 1 / 2 / 3 Gyr | 0.036 / 0.039 / 0.040 | 0.037 / 0.038 / 0.039 | +0.001 / 0.000 / −0.001 (± 0.001) | at most 0.002 higher, < 0.042 | yes | 0.04–0.05 |
| 99th-percentile seafloor age (Myr) | 238.7 | 242.3 | +3.7 ± 1.8 | ≤ 245 | yes | ≈ 180 |
| Mean seafloor age (Myr) | 54.1 | 56.1 | +2.0 ± 0.5 | > 50 | yes | 64 |
| Plates, mean / highest | 24.2 / 38 | 23.0 / 37 | −1.2 ± 0.3 | at most +1 / < 40 | yes | |
| Median plate speed (cm/yr) | 3.20 | 3.18 | −0.02 ± 0.04 | 3–5 | yes | ≈ 4 |
| Land above 2 km (% of land) | 9.8 | 9.8 | 0.0 ± 0.3 | at most 1 lower | yes | ≈ 11 |
| Roundness of dispersed continents (fatness) | 0.517 | 0.495 | −0.022 ± 0.007 | none set | | |

**Starting supercontinents no longer come back at once.** 5 of 32 worlds are assembled at 600 Myr, against 2 on master.

### What got worse or stays weak
- **Some supercontinents last far too long.** The longest episodes are 1240 and 1100 Myr (master's longest is 500), and two
  worlds are assembled 63 and 64 % of the time.
- **The oldest seafloor gets older**, 238.7 → 242.3 Myr. The limit is 245 and Earth's value ≈ 180.
- **Dispersed continents are less rounded**, 0.517 → 0.495.

### Finished worlds (Standard)

Measured before the merge of the landform outlets (engine 0.16.17), which changed only the terrain stages; both
sides use the same terrain code. At 400 Myr on 40 seeds (the eight test seeds and basalt1–32), paired:

| | Master | R28 | Difference |
|---|---|---|---|
| Highest peak (km) | 7.09 (5.5–9.8) | 7.28 (5.6–9.0) | +0.19 ± 0.17 |
| Land above 2 km (% of land) | 6.5 | 6.9 | +0.4 ± 0.4 |
| Coast 0–100 km (m) | 199 | 201 | +2 ± 5 |
| Land (% of globe) | 25.3 | 25.6 | +0.4 ± 0.3 |

No world passes 9 km; one did before (basalt15, 9.8 km).

**R7**, no hard failures anywhere:

| | Worlds | Master | R28 | Difference |
|---|---|---|---|---|
| 400 Myr | terraforge, alpha, kepler, beta | 0.864 | 0.866 | |
| 2000 Myr | the same four and schist1–8 | 0.877 | 0.840 | −0.036 ± 0.025 |
| 2000 Myr | schist1–8 alone (never used before) | 0.871 | 0.847 | −0.024 ± 0.029 |

The drop at 2000 Myr is 1.5 standard errors. The scores that fall most are the climate shares (polar, tropical and temperate
land) and high land. The polar score falls clearly (−0.19 ± 0.07), although the mean polar share hardly moves (17.6 →
16.5 %): it scatters much more between worlds (standard deviation 2.6 → 9.0 points, from 4 to 33 %).

**That follows from where the land lies.** The chance of a polar climate was measured by latitude and height on the 12 master
worlds, and applied to the land of the 12 R28 worlds. This predicts their polar shares closely (correlation 0.98, scatter 7.5 points);
the climate code is the same. The two worlds with the most polar land (terraforge and schist8) have 16–18 % of their land above 60° and
26–28 % at 40–60°, and the two with the least (alpha and schist7) have 1–2 % above 60°. Land above
2 km goes from 8.0 to 6.6 % (± 1.0) at that time, within its error, and the 32 worlds above show no change. No fault was found.

## 7. `continent_shape` and `seafloor_age`

Both pass; no test, limit or seed was changed. On the eight worlds of `continent_shape` supercontinents form 1.25 times per Gyr, and
the core share is 0.741 / 0.722 / 0.719 at 1 / 2 / 3 Gyr. `seafloor_age` gives a 99th percentile of 239.5 Myr.

**The pass of `continent_shape` is partly luck.** Random sets of eight worlds would pass the whole test 47 % of the time, against
70 % on master. The sets were drawn from 64 worlds: the eight test seeds, travertine1–32 and the 24 marl worlds on which the
strength was chosen. 19 of the 64 would miss one of the checks the test makes on terraforge alone, against 5 on master.

## 8. History: the models this one replaced

The first versions divided the slab pattern by the total amount and weighed its one-sided and two-sided parts equally
(3.2 times less weight on the two-sided part than now). The strength was 10 cm/yr, then 11, and the record started full: first sized from
the first step, then from Earth's floor renewal. Each time the averages met their criteria:

| Model | Seeds | Assembled (%) | Per Gyr | Assembled at 600–900 Myr (%) | Median gap (Myr) | `continent_shape` |
|---|---|---|---|---|---|---|
| 10, first-step start | basalt | 25.2 | 1.34 | not measured | not measured | failed: kepler's core share 0.6499, limit 0.65 |
| 11, first-step start | basalt | 32.6 | 1.67 | not measured | not measured | passed |
| 11, steady start | dolomite | 30.5 | 1.55 | 66 | 275 | failed: terraforge assembled for 700 Myr, limit 600 |
| 11, steady start | kestrel | 33.0 | 1.54 | 54 | 290 | |

**Why they were replaced:** starting supercontinents broke up on time and then mostly came together again by about 600 Myr
(16 of 32 kestrel worlds, 3 on master). Two of 64 worlds held one supercontinent for 1420 and 1830 Myr, and
`continent_shape` failed.

**Cause: the slabs of the first 300 Myr.** Tested on the 20 dolomite worlds that start assembled:

| Change to the 11 cm/yr model | Assembled at 600–900 Myr (%) | Assembled at 600 Myr | Median gap (Myr) |
|---|---|---|---|
| None | 66 ± 6 | 18 of 20 | 275 |
| No pull | 7 ± 4 | 1 | 580 |
| Slab record wiped at 300 Myr | 12 ± 5 | 1 | 765 |
| Pull only from 600 Myr on | 10 ± 5 | 1 | 645 |
| Record fades over 150 Myr | 34 ± 6 | | 200 |
| Flow grows with the amount of slab | 43 ± 8 | 13 | 340 |
| One-sided (degree-1) part only | 49 ± 8 | 13 | 245 |
| Two-sided (degree-2) part only | 10 ± 5 | 2 | 745 |

There is only one landmass at the start, so its slabs lie to one side of the globe: the record's one-sided part
points at the opposite ocean (cosine to the center of the continents ≈ −0.85 at 50–200 Myr). All fragments drifted
there and met. Two simplifications made this too strong: the flow ignored how much slab there was, and it weighed the
one-sided part too heavily. The 300 Myr fading time was not the cause; a shorter one brought the continents back sooner.

**From the first search** (engines 0.16.6 and 0.16.7, 8 seeds):
- With the random mantle drive at 0.3, the flow lifted assemblies from 0.50 to 1.21 per Gyr, so it does gather continents.
- Cutting the random drive slowed the plates from 2.85 to 2.33 cm/yr and aged the floor from 67 to 81 Myr, so it stays.
- Starting with an empty record let the first trenches hold one supercontinent together for 800 Myr, because the flow did not
  depend on the amount. Now that it does, few slabs pull weakly and the record can start empty.

## 9. Open

- **The gap criterion is missed** (645 Myr, limit 600), on 20 worlds with a wide range (§6).
- **A few supercontinents last over 1000 Myr**, and two of 32 worlds are assembled 63–64 % of the time (§6).
- **The strength window is narrow** (§5), so a later change to the plates may need it chosen again.
- **`continent_shape` passes partly by luck** (§7).
- **A lone slab weakly pushes** beyond ≈ 108° (§3).
- **The oldest floor**, at 242 Myr, is close to the limit of 245.
- **Slabs are too evenly spread.** The slab pattern is weak because trenches ring most dispersed
  continents, instead of one ocean as around the Pacific today.
- **One flow.** R24's upwelling and this flow are separate terms of what is one convection field on Earth.
- **Plate speed** is still about 20 % below Earth's.

## 10. Commands

```
cargo run -p terraforge-worldcore --release --example supercontinent_cycle            # 8 seeds × 3 Gyr
CYCLE_TRACE=1 cargo run -p terraforge-worldcore --release --example supercontinent_cycle -- alpha 900 30  # prints the amount of slab and the flow under the continents in cm/yr
PREVIEW_TERRAIN_ONLY=1 cargo run -p terraforge-worldcore --release --example preview -- out/<seed> <seed> standard
```
