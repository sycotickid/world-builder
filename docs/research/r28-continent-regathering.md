# R28: re-gathering of dispersed continents (`feature/r28-continent-regathering`)

Owner-approved follow-up 3 of 4 to R24 (§6, §10 and §11 of `r24-ridge-production.md`). First built on
engine 0.16.7. Everything outside §8 was measured again on master with R25 (engine 0.16.16) and
describes engine 0.16.18.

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
| Basal tractions | Mantle flow drags the plates at their base, more strongly under continental keels | Conrad & Lithgow-Bertelloni 2002, *Science* 298:207, [doi:10.1126/science.1074161](https://doi.org/10.1126/science.1074161) |
| Slab graveyards | Slabs can be traced down to the core–mantle boundary, ≈ 250–300 Myr after they subducted | van der Meer, Spakman, van Hinsbergen, Amaru & Torsvik 2010, *Nat. Geosci.* 3:36, [doi:10.1038/ngeo708](https://doi.org/10.1038/ngeo708) |
| Introversion / extroversion | The next supercontinent forms by closing either the interior ocean (introversion: Pannotia, Pangaea) or the exterior ocean (extroversion: Rodinia) | Murphy & Nance 2003, *Geology* 31:873, [doi:10.1130/G19668.1](https://doi.org/10.1130/G19668.1); Murphy & Nance 2013, *Gondwana Res.* 24:1 |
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
   its subduction flux at its place in the mantle frame (the mesh is fixed in the mantle): convergence
   × step length × boundary length × slab buoyancy (`slab_weight`, ∝ √age, saturating at 80 Myr). The
   record fades with an e-folding time of 300 Myr (`SLAB_SINKING_MYR`). Only its degree-0, degree-1
   and degree-2 moments are kept: 10 numbers.
2. **Large-scale flow** (`SlabRecord::flow`). The surface flow is the tangential projection of
   `(dipole + second_moment · x) / mass`. Dividing by the total means that only the clustering of the
   slabs sets the speed. A lone slab pulls at `sin θ (1 + cos θ)`, a ring of slabs pulls the surface
   onto the ring, and slabs spread evenly pull nowhere. Degree 2 has half the weight of degree 1, the
   largest at which a lone slab attracts from every point of the sphere.
3. **Basal traction.** Each plate takes the torque of that flow over its cells, weighted by area and
   by keel grip (`1 + KEEL_DRAG`, 2.5 times under continents, the factor already used for drag), times
   `MANTLE_FLOW_CM_PER_YR` = 10 cm/yr × mantle heat. It joins the force balance and is divided by the
   plate's drag like every other force, so a plate with no other force moves at the speed of the flow
   beneath it. Plates smaller than about 2 % of the globe follow it more slowly, because the model
   sets a minimum drag.
4. **Start of the timeline.** On the first step the record holds one sinking time of the first
   trenches' flux, spread evenly (`SlabRecord::well_mixed`), so those trenches do not set the pattern.

10 cm/yr is the speed 90° from a lone slab. The model's slabs lie all around the globe, so the flow
under its continents is much slower: 0.7 cm/yr on average, 0.35–1.2 cm/yr in 80 % of samples. The
first version of this note gave 1–3 cm/yr for this, which was wrong.

Changed since the first version:
- The flux now includes the step length. Without it, a fork with another step length would weigh old and
  new slabs wrongly.
- Convergence is averaged over the neighbors on other plates. Before, the last neighbor in mesh order
  decided it where three plates meet.

## 4. Does it still fit the current model?

- **Slab pull (R10, R25).** A slab pulls its own plate directly while it hangs from it. The record also
  counts it from the moment it sinks, so for that time it acts twice. At 5 cm/yr a slab takes ≈ 15 Myr to
  reach 660 km, and 15 of 300 Myr is about 5 % of a steady record. Both effects exist on Earth (Conrad &
  Lithgow-Bertelloni 2002). Not corrected.
- **Dispersal flow (R24).** Both flows can pull fragments off an old supercontinent toward its girdle.
  They are not the same effect: with the dispersal flow switched off and the pull at 10, time assembled
  rises from 31 to 44 %, mean tenure from 164 to 254 Myr, and episodes over 600 Myr from 1 to 10 (24
  seeds). Both stay.
- **Plate speed.** The median speed does not rise (3.12 → 3.19 cm/yr), so the flow does not drive the
  plates a second time on top of the random drive.
- **Subduction starts (R25), plumes (R11), rifting, cratons (R30).** None reads the slab record or the flow.
  Plates fall by 1.4 because continents are joined for more of the time.
- **Step length.** On the same 8 seeds the pull raises time assembled by 23 ± 4 points at 1 Myr steps, 19 ± 5
  at 2 Myr and 23 ± 3 at 4 Myr. Core share averages 0.69 at 1 Myr steps against 0.71 at 2 Myr, with and without
  the pull; that is R25's open point on step length.

## 5. Choosing the strength

The criteria in §6 were written down before any run. Strength was chosen on 24 seeds (onyx1–24) and
confirmed on 32 others (basalt1–32); neither set was used before. 3 Gyr each, against the same build
with the pull at 0, which gives the same history as master (checked on one seed over 600 Myr).

| Pull (cm/yr) | Seeds | Assembled (%) | Per Gyr | Mean tenure (Myr) | Episodes over 600 Myr | Core at 2 Gyr |
|---|---|---|---|---|---|---|
| 0 | onyx | 15.6 | 0.88 | 140 | 1 of 80 | 0.715 |
| 8 | onyx | 28.7 | 1.64 | 154 | 1 of 135 | 0.719 |
| **10** | onyx | 31.1 | 1.67 | 164 | 1 of 137 | 0.726 |
| 12 | onyx | 39.6 | 1.72 | 203 | 5 of 141 | 0.725 |
| 0 | basalt | 17.4 | 0.93 | 155 | 3 of 108 | 0.713 |
| 8 | basalt | 23.9 | 1.33 | 156 | 4 of 147 | 0.724 |
| **10** | basalt | 25.2 | 1.34 | 164 | 4 of 148 | 0.727 |

Run afterwards, once `continent_shape` had failed at 10 (§7): **11 cm/yr** gives 30.8 % assembled, 1.57 per Gyr, mean
tenure 171 Myr and 3 of 130 episodes over 600 Myr on onyx, and 32.6 %, 1.67, 176 Myr and 3 of 179 on basalt. It meets every
criterion in §6 on both sets. First breakup averages 141 and 158 Myr, and none is later than 220 Myr.

- **10 cm/yr is built in for now; the strength is still to be decided.** It is the weakest of the strengths asked for (10 and up) that reaches Earth's
  range, and it holds on the confirmation seeds, at the low edge.
- **12** gathers continents too often on onyx (1.72 per Gyr, limit 1.67) and holds some together too
  long (one for 1240 Myr).
- **8** was an extra run. It met the criteria on onyx, so the rule as first written would have picked it, but
  the difference from 10 was within the noise. On the confirmation seeds it falls short of 25 %.
- Worlds differ a lot: the share assembled has a standard deviation of 11 points between seeds, so a
  difference of 1 cm/yr cannot be told apart on this many seeds.
- **Tried and not used:** letting small plates follow the flow without the minimum drag. Time assembled 31.1 →
  31.5 ± 3.6 %.

## 6. Results (32 confirmation seeds, 3 Gyr)

Seafloor, plates, land and speed are means over 400–3000 Myr. ± is the standard error of the paired
difference.

| | Before | After | Difference | Criterion | Earth |
|---|---|---|---|---|---|
| Time assembled (%) | 17.4 | 25.2 | +7.8 ± 2.8 | 25–40, met | 25–40 |
| Assemblies per Gyr | 0.93 | 1.34 | +0.42 ± 0.13 | 0.59–1.67, met | 1.0–1.7 |
| Mean spacing (Myr) | 677 | 666 | | | 600–650 |
| Spacings under 200 Myr | 8 % | 3 % | | ≤ 20 %, met | none known |
| Mean tenure (Myr) | 155 | 164 | | 100–250, met | 100–250 |
| Episodes over 600 Myr | 3 of 108 | 4 of 148 | | ≤ 5 %, met | none |
| First breakup, mean / median (Myr, 19 worlds) | 193 / 180 | 153 / 170 | | 100–250, met | |
| First breakups over 250 Myr | 4 | 1 (260) | | ≤ a third, met | |
| Core share at 1 / 2 / 3 Gyr | 0.735 / 0.713 / 0.708 | 0.742 / 0.727 / 0.712 | +0.007 / +0.014 / +0.004 (± 0.005) | at most 0.015 lower, met | 0.74–0.76 |
| Thin share at 1 / 2 / 3 Gyr | 0.037 / 0.039 / 0.039 | 0.035 / 0.036 / 0.039 | −0.002 / −0.003 / −0.001 (± 0.001) | < 0.042, met | 0.04–0.05 |
| 99th-percentile seafloor age (Myr) | 238.9 | 240.7 | +1.8 ± 1.8 | ≤ 245, met | ≈ 180 |
| Mean seafloor age (Myr) | 54.3 | 55.9 | +1.6 ± 0.5 | > 50, met | 64 |
| Plates | 24.2 | 22.8 | −1.4 ± 0.3 | at most +1, met | |
| Highest plate count | 38 | 35 | | < 40, met | |
| Land above 2 km (% of land) | 9.8 | 9.5 | −0.4 ± 0.3 | at most 1 lower, met | ≈ 11 |
| Median plate speed (cm/yr) | 3.12 | 3.19 | +0.07 ± 0.05 | 3–5, met | ≈ 4 |

Dispersed continents are slightly less rounded: mean fatness 0.518 → 0.506 (± 0.007).

### Finished worlds (Standard, one time each)

| | Before | After |
|---|---|---|
| Relief at 400 Myr, 8 seeds: coast 0–100 km (m) | 197 | 202 |
| Land above 2 km (% of land) | 6.9 | 7.0 |
| Highest peak (km), mean and range | 6.9 (5.8–7.6) | 7.9 (6.2–10.1) |
| R7 aggregate at 400 Myr, terraforge / alpha / kepler / beta | 0.857 / 0.912 / 0.844 / 0.841, mean 0.864 | 0.942 / 0.900 / 0.798 / 0.901, mean 0.885 |
| R7 aggregate at 2000 Myr | 0.933 / 0.936 / 0.765 / 0.913, mean 0.887 | 0.933 / 0.877 / 0.712 / 0.920, mean 0.861 |

No hard failures. What got worse:
- **Two peaks pass the 9 km gate:** gamma 10.1 km and terraforge 9.1 km. None did before.
- **Kepler has less land at 400 Myr:** 22.7 → 19.0 % of the globe on the relief run. Its continents are in one piece then.
- **Kepler and alpha score lower at 2000 Myr.** Kepler loses points on tropical and dry climates, alpha on how its
  land is divided. Both follow from where the continents stand at that moment, so this is probably chance; four
  seeds cannot show it.

## 7. The earlier miss on compactness

A trial of the pull on an early version of R25 failed `continent_shape`: terraforge's least compact moment
while its continents were apart scored 0.264 against the limit of 0.30. That limit looks at the worst of
some 300 samples of one world. Over the 56 worlds here, 4 fall below 0.30 with the pull and 4 without it.
So the pull does not cause it; about 1 world in 14 does this, and terraforge was one of them in that
build. The averages over eight worlds, which the test also checks, get better: drawing 8 of the 56
worlds at random, 90 % of the sets meet the core, thin and assembly limits with the pull, against 52 % without.

The checks made on terraforge alone (rounded shape, time assembled, tenure) remain partly luck. 10 of the
56 worlds would miss one of them with the pull, against 7 without.

**On this version `continent_shape` fails on another limit.** At 10 cm/yr, kepler's core share at 2000 Myr is 0.6499
and the floor for a single world is 0.65. Everything else in the test is met: the core share averages 0.742 / 0.709 /
0.710 at 1 / 2 / 3 Gyr, the thin share is at most 0.048 in any world, and terraforge's least compact moment is 0.308.
Kepler's continents are joined from about 1600 to 1850 Myr. As they break up its core share falls from 0.74 to
0.65, then recovers to 0.71 by 2600 Myr, so the check lands in the dip.

The same eight worlds at other strengths, judged by the test's limits:

| Pull (cm/yr) | Time assembled | Per Gyr | Core at 1 / 2 / 3 Gyr | Lowest world | Result |
|---|---|---|---|---|---|
| 0 | 11 % | 0.88 | 0.731 / 0.718 / 0.711 | 0.673 | meets all |
| 8 | 27 % | 1.67 | 0.741 / 0.715 / 0.698 | 0.676 | mean core at 3 Gyr below 0.70 |
| 9 | 22 % | 1.54 | 0.744 / 0.730 / 0.711 | 0.679 | meets all |
| 10 | 34 % | 1.75 | 0.742 / 0.709 / 0.710 | 0.6499 | kepler below 0.65 |
| 11 | 31 % | 1.62 | 0.727 / 0.718 / 0.717 | 0.656 | meets all |
| 12 | 35 % | 1.75 | 0.750 / 0.724 / 0.710 | 0.686 | meets all |

Pass and fail alternate with the strength, so on these eight worlds the result is partly chance. Over 64
worlds, core share falls below 0.65 at a checked time in 1 with the pull and in 2 without it. Random sets of eight
worlds meet every limit of the test 64 % of the time with the pull and 49 % without.

## 8. Earlier search (engines 0.16.6 and 0.16.7)

8 seeds × 3 Gyr. `drive` scales the random mantle drive, `τ` is the sinking time and `V` the pull. Rows
before "well mixed" start with an empty record. These numbers are out of date and kept only for the
choices they led to.

| Base | drive | τ (Myr) | V (cm/yr) | assemblies / Gyr | mean tenure (Myr) | mean spacing (Myr) | share assembled |
|---|---|---|---|---|---|---|---|
| 0.16.6 master | 1 | – | 0 | 1.12 | 137 | 823 | 0.153 |
| 0.16.6 | 0.6 | 150 | 6 | 1.25 | 110 | 671 | 0.137 |
| 0.16.6 | 0.6 | 300 | 6 | 1.12 | 152 | 654 | 0.171 |
| 0.16.6 | **0.3** | 300 | **0** | **0.50** | 117 | 1654 | **0.058** |
| 0.16.6 | **0.3** | 300 | **6** | **1.21** | 120 | 685 | **0.144** |
| 0.16.6 | 0.5 | 300 | 6 | 1.12 | 109 | 729 | 0.122 |
| 0.16.6 | 0.5 | 500 | 6 | 1.12 | 130 | 768 | 0.146 |
| 0.16.6 | 0.5 | 300 | 8 | 1.00 | 172 | 913 | 0.172 |
| 0.16.6 | 0.5 | 300 | 10 | 1.50 | 197 | 572 | 0.294 |
| 0.16.6 | 0.5 | 200 | 10 | 1.46 | 155 | 707 | 0.225 |
| 0.16.6 | 0.7 | 300 | 10 | 1.33 | 184 | 684 | 0.245 |
| 0.16.6 | 1 | 300 | 6 | 1.12 | 129 | 597 | 0.145 |
| 0.16.6 | 1 | 300 | 10 | 1.42 | 195 | 718 | 0.275 (alpha's start 800 Myr) |
| 0.16.6 | 0.7 / 0.5 | 300 | 14 | 1.38 / 1.83 | 271 / 233 | 763 / 573 | 0.372 / 0.426 |
| 0.16.6, well mixed | 1 | 300 | 10 | 1.42 | 168 (max 450) | 680 | 0.237 |
| 0.16.6, well mixed | 1 | 300 | 12 | 1.71 | 191 (gamma's start 990) | 517 | 0.326 |
| 0.16.6, well mixed | 1 | 300 | 14 | 1.67 | 209 (max 840) | 626 | 0.347 |
| 0.16.6, well mixed | 0.7 | 300 | 14 | 1.58 | 221 (max 920) | 638 | 0.348 |
| 0.16.7 master | 1 | – | 0 | 1.00 | 120 | 544 | 0.120 |
| **0.16.7, well mixed (chosen)** | **1** | **300** | **10** | **1.42** | **128** (max 560) | **652** | **0.180** |
| 0.16.7, well mixed | 1 | 300 | 12 | 1.75 | 185 (max 580) | 537 | 0.323 |
| 0.16.7, well mixed | 1 | 300 | 14 | 1.79 | 197 (max 1220) | 570 | 0.352 |

- **The flow gathers continents.** With the random drive at 0.3, the flow lifts assemblies from 0.50 to
  1.21 per Gyr.
- **The random drive stays.** Cutting it slowed the plates from 2.85 to 2.33 cm/yr and aged the ocean floor
  from 67 to 81 Myr.
- **Starting with an empty record** let the first step's trenches hold alpha's starting supercontinent together
  for 800 Myr, hence the evenly spread start.

## 9. Open

- **`continent_shape` fails at 10 cm/yr** by 0.0001 on one world (§7). The test was not changed; the strength
  is to be decided.
- **Time assembled is at the low edge** of Earth's range on the confirmation seeds (25 %; 28 % over all 56).
  At 12 cm/yr it rises to 40 %, but assemblies become too frequent.
- **Slabs are too evenly spread.** The slab pattern is weak because trenches ring most dispersed
  continents, instead of one ocean as around the Pacific today.
- **One flow.** R24's upwelling and this flow are separate terms of what is one convection field on Earth.
- **Plate speed** is still about 20 % below Earth's.

## 10. Commands

```
cargo run -p terraforge-worldcore --release --example supercontinent_cycle            # 8 seeds × 3 Gyr
CYCLE_TRACE=1 cargo run -p terraforge-worldcore --release --example supercontinent_cycle -- alpha 900 30  # prints slab dipole and flow under the continents
PREVIEW_TERRAIN_ONLY=1 cargo run -p terraforge-worldcore --release --example preview -- out/<seed> <seed> standard
```
