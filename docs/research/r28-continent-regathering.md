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
| Basal tractions | Mantle flow drags the plates at their base. Deep continental roots raise that traction ≈ 2–5 times over 100 km thick lithosphere; the model uses 2.5 | Conrad & Lithgow-Bertelloni 2006, *GRL* 33:L05312, [doi:10.1029/2005GL025621](https://doi.org/10.1029/2005GL025621) (abstract) |
| Slab graveyards | The oldest slabs still seen in the mantle subducted ≈ 300 Myr ago. That limits how long slabs can be seen; it does not measure how their pull fades. **The 300 Myr e-folding time is a modeling choice** | van der Meer, Spakman, van Hinsbergen, Amaru & Torsvik 2010, *Nat. Geosci.* 3:36, [doi:10.1038/ngeo708](https://doi.org/10.1038/ngeo708); van der Meer, van Hinsbergen & Spakman 2018, *Tectonophysics* 723:309, [doi:10.1016/j.tecto.2017.10.004](https://doi.org/10.1016/j.tecto.2017.10.004) (abstract) |
| Floor renewal | Ridges make, and trenches take back, ≈ 3.4 km² of ocean floor a year, about the same since 180 Ma. With an oldest floor of 180 Myr this gives ≈ 306 million km² of floor, all replaced every 90 Myr | Rowley 2002, *GSA Bull.* 114:927 (abstract; the 90 Myr is our own division). Cogné & Humler 2006 find 2.7 ± 0.2 km², and Becker et al. 2009 fit the seafloor ages as well with a rate that varies |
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
   `MANTLE_FLOW_CM_PER_YR` = 11 cm/yr × mantle heat. It joins the force balance and is divided by the
   plate's drag like every other force, so a plate with no other force moves at the speed of the flow
   beneath it. Plates smaller than about 2 % of the globe follow it more slowly, because the model
   sets a minimum drag.
4. **Start of the timeline.** On the first step the record gets the slabs of a long steady subduction, spread
   evenly (`SlabRecord::well_mixed`), so the first trenches set neither the pattern nor the amount. The amount
   (`steady_slab_mass`) is the ocean floor's area × slab buoyancy, sinking once per 90 Myr (`FLOOR_RENEWAL_MYR`),
   over one sinking time. It is scaled with mantle heat and with 1 / planet radius, as if plate speeds in cm/yr grew in
   proportion to the heat and were the same at every radius. The model's speeds do not follow that (see below).

11 cm/yr is the speed 90° from a lone slab. The model's slabs lie all around the globe, so the flow
under its continents is much slower: 0.8 cm/yr on average after 400 Myr. The first version of this note gave
1–3 cm/yr for this, which was wrong.

**Why the start changed.** Up to the first review the record started with one sinking time of the *first step's*
flux. That step does not represent the world: plates are still slow, and on the review's 48 worlds the record held only
0.24–0.57 of its later mean. It now holds 0.71 of the later mean (0.64–0.78 at 50 Myr, 32 worlds). It makes no measurable
difference to first breakups (§6).

**The strength of the flow does not depend on how much slab has sunk.** The pattern is divided by the total, so a little
subduction pulls as hard as a lot, and the pull does not fade when subduction stops; only the pattern counts. On Earth
the weight of the slabs drives the flow.

**The early flow is weaker, but still strong.** Mean flow under the continents, cm/yr at a pull of 11, on the
35 jasper worlds that start as one supercontinent, the same worlds with both starts:

| Time (Myr) | 100 | 200 | 300 | 400 | 600 | 800 | 1000 |
|---|---|---|---|---|---|---|---|
| First-step start | 1.39 | 2.24 | 2.71 | 2.66 | 1.57 | 0.96 | 0.86 |
| Steady start | 0.84 | 1.62 | 2.15 | 2.25 | 1.49 | 1.04 | 0.77 |
| Paired difference | −0.54 ± 0.04 | −0.62 ± 0.06 | −0.56 ± 0.08 | −0.42 ± 0.10 | −0.08 ± 0.10 | +0.08 ± 0.09 | −0.09 ± 0.07 |

On the 32 dolomite worlds, a mix of starts, the steady start gives 1.68 at 400 Myr and 0.66 at 1000 Myr. So default
worlds, 400 Myr long, feel a much stronger flow than the long-run average.

**What is known about the cause.**
- It comes from the starting layout. At 400 Myr the dolomite worlds that start as one landmass average 2.02 cm/yr, the
  others 0.82. The slab pattern is there without the pull too: 1.68 and 0.71.
- A supercontinent alone does not do it. After 1000 Myr the flow averages 0.76 while one landmass holds at least 75 % of the
  continents and 0.64 while none holds 65 %.
- The lighter record explains only a factor of about 1.1 (24.5 at 400 Myr against 27.4 at 1000).
- The first slabs lie to one side of the globe, opposite the only landmass (§6).
- There are fewer plates early on (14.7 at 100 Myr, 20.5 at 400, 22.1 at 1000), which may contribute. Not tested.

**Known limit: worlds unlike Earth.** The model's plate speeds rise with planet radius, and less than in proportion to
mantle heat, so the scaling of the start is wrong away from Earth's values. Starting mass over later mean, two worlds
each over 1.2 Gyr:

| | Earth-like | Radius 0.3 | Radius 0.5 | Radius 2 | Heat 0.5 | Heat 2 | Heat 4 |
|---|---|---|---|---|---|---|---|
| Start / later mean | 0.7–0.8 | 2.0 | 1.3 | 0.5 | 0.5 | 1.3 | 2.6 |

Changed since the first version:
- The flux now includes the step length. Without it, a fork with another step length would weigh old and
  new slabs wrongly.
- Convergence is averaged over the neighbors on other plates. Before, the last neighbor in mesh order
  decided it where three plates meet.

## 4. Does it still fit the current model?

- **Slab pull (R10, R25).** A slab pulls its own plate directly while it hangs from it. The record also
  counts it from the moment it sinks, so for that time it acts twice. At 5 cm/yr a slab takes ≈ 15 Myr to
  reach 660 km, and 15 of 300 Myr is about 5 % of a steady record. Both effects exist on Earth (Conrad &
  Lithgow-Bertelloni 2002, *Science* 298:207). Not corrected.
- **Dispersal flow (R24).** Both flows can pull fragments off an old supercontinent toward its girdle.
  They are not the same effect: with the dispersal flow switched off and the pull at 10, time assembled
  rises from 31 to 44 %, mean tenure from 164 to 254 Myr, and episodes over 600 Myr from 1 to 10 (24
  seeds). Both stay.
- **Plate speed.** The median speed does not rise (3.12 → 3.17 cm/yr), so the flow does not drive the
  plates a second time on top of the random drive.
- **Subduction starts (R25), plumes (R11), rifting, cratons (R30).** None reads the slab record or the flow.
  Plates fall by 1.3, probably because continents are joined for more of the time.
- **Step length** (measured at a pull of 10). On the same 8 seeds the pull raises time assembled by 23 ± 4 points at 1 Myr steps, 19 ± 5
  at 2 Myr and 23 ± 3 at 4 Myr. Core share averages 0.69 at 1 Myr steps against 0.71 at 2 Myr, with and without
  the pull; that is R25's open point on step length.

The figures for the dispersal flow and the step length above were measured with the first-step start.

## 5. Choosing the strength

**The decision that counts** is the last one, on 32 seeds nobody had used (dolomite1–32), with the steady start. The
rule was written down before the runs: keep 11 if it meets every criterion, otherwise 10, otherwise neither. One
criterion was added for it: at most a tenth of worlds assembled half the time or more. Both strengths meet
everything (§6), so 11 stays.

### Earlier runs, with the first-step start

The criteria in §6 were written down before any run, the last one excepted. Strength was first chosen on 24 seeds
(onyx1–24) and 10 confirmed on 32 others (basalt1–32); neither set had been used before. 3 Gyr each, against the same build
with the pull at 0, which gives the same history as master (checked on one seed over 600 Myr).

| Pull (cm/yr) | Seeds | Assembled (%) | Per Gyr | Mean tenure (Myr) | Episodes over 600 Myr | Core at 2 Gyr |
|---|---|---|---|---|---|---|
| 0 | onyx | 15.6 | 0.88 | 140 | 1 of 80 | 0.715 |
| 8 | onyx | 28.7 | 1.64 | 154 | 1 of 135 | 0.719 |
| 10 | onyx | 31.1 | 1.67 | 164 | 1 of 137 | 0.726 |
| **11** | onyx | 30.8 | 1.57 | 171 | 3 of 130 | 0.720 |
| 12 | onyx | 39.6 | 1.72 | 203 | 5 of 141 | 0.725 |
| 0 | basalt | 17.4 | 0.93 | 155 | 3 of 108 | 0.713 |
| 8 | basalt | 23.9 | 1.33 | 156 | 4 of 147 | 0.724 |
| 10 | basalt | 25.2 | 1.34 | 164 | 4 of 148 | 0.727 |
| **11** | basalt | 32.6 | 1.67 | 176 | 3 of 179 | 0.724 |

**The order matters for how much these numbers prove:**
1. 10 cm/yr was chosen first, as the weakest of the strengths asked for (10 and up) that met the criteria, and
   met them again on basalt. 8, an extra run, met them on onyx but fell short of 25 % on basalt. 12 gathers
   continents too often (1.72 per Gyr, limit 1.67) and held one together for 1240 Myr.
   The rule as written (the weakest strength that meets the criteria on onyx) would have picked 8. It was set aside,
   because 8 and 10 differed by less than the noise and the owner had asked for 10 or a little more.
2. At 10, `continent_shape` then failed on one world: kepler's core share at 2000 Myr was 0.6499 against the
   floor of 0.65. No test was changed.
3. **11 cm/yr was run after that**, on both seed sets. It meets every criterion on both, and the owner had asked
   for a pull a little above 10 if R25 did not close the gap. `continent_shape` and
   `seafloor_age` passed at 11 with that start. But 11 also held one supercontinent together for 1350 Myr (onyx3), longer than the one
   that counted against 12.
4. **The review ran 11 on 48 more seeds** (jasper1–48). One supercontinent lasted 1860 Myr. The review also found that
   this note left out the limit "no first breakup over 600 Myr", and that the start came from an unrepresentative
   first step. The start was changed for that reason. §6 gives the first breakups with both starts.

So basalt was no longer unseen when 11 was picked. Worlds also differ a lot: the share assembled has a standard
deviation of 11–14 points between seeds, so 10 and 11 cannot be told apart reliably on this many.

**Tried and not used** (at 10): letting small plates follow the flow without the minimum drag. Time assembled 31.1 →
31.5 ± 3.6 %.

## 6. Results with the steady start (32 new seeds, dolomite1–32, 3 Gyr)

Seafloor, plates, land and speed are means over 400–3000 Myr. ± is the standard error of the paired
difference to master. "Before" is the same build with the pull at 0, which gives master's history exactly (checked
on one seed over 3 Gyr).

| | Before | 10 | **11** | Difference at 11 | Criterion | At 10 / 11 | Earth |
|---|---|---|---|---|---|---|---|
| Time assembled (%) | 14.7 | 27.6 | 30.5 | +15.8 ± 2.3 | above master by over 2 standard errors, at most 40 (target 25–40) | met / met | 25–40 |
| Assemblies per Gyr | 0.74 | 1.53 | 1.55 | +0.81 ± 0.11 | 0.59–1.67 (target from 1.0) | met / met | 1.0–1.7 |
| Spacings under 200 Myr | 5 % | 8 % | 6 % | | ≤ 20 % | met / met | none known |
| Mean tenure (Myr) | 155 | 159 | 174 | | 100–250 | met / met | 100–250 |
| Episodes over 600 Myr | 1 of 91 | 3 of 167 | 2 of 169 (longest 680) | | ≤ 5 % | met / met | none |
| First breakup, raw: mean / median (Myr, 20 worlds) | 198 / 190 | 173 / 170 | 160 / 160 | | both 100–250 | met / met | |
| First breakups over 250 Myr, raw | 3 | 2 | 1 | | ≤ a third | met / met | |
| **Latest first breakup, raw (Myr)** | 310 | 270 | 260 | | none over 600 | met / met | |
| **Worlds assembled ≥ 50 % of the time** | 0 | 3 | 1 | | ≤ a tenth | met / met | |
| Core share at 1 / 2 / 3 Gyr | 0.740 / 0.717 / 0.710 | 0.739 / 0.718 / 0.709 | 0.744 / 0.719 / 0.709 | +0.005 / +0.002 / −0.001 (± 0.006) | at most 0.015 lower, ≥ 0.70 | met / met | 0.74–0.76 |
| Thin share at 1 / 2 / 3 Gyr | 0.035 / 0.039 / 0.039 | 0.035 / 0.037 / 0.039 | 0.034 / 0.038 / 0.039 | −0.001 / −0.001 / −0.000 (± 0.001) | at most 0.002 higher, < 0.042 | met / met | 0.04–0.05 |
| 99th-percentile seafloor age (Myr) | 238.8 | 240.8 | 240.5 | +1.7 ± 2.2 | ≤ 245 | met / met | ≈ 180 |
| Mean seafloor age (Myr) | 54.5 | 55.8 | 56.3 | +1.8 ± 0.6 | > 50 | met / met | 64 |
| Plates | 24.3 | 23.3 | 22.9 | −1.4 ± 0.3 | at most +1 | met / met | |
| Highest plate count | 37 | 38 | 38 | | < 40 | met / met | |
| Land above 2 km (% of land) | 10.1 | 9.9 | 9.9 | −0.2 ± 0.3 | at most 1 lower | met / met | ≈ 11 |
| Median plate speed (cm/yr) | 3.17 | 3.19 | 3.19 | +0.03 ± 0.04 | 3–5 | met / met | ≈ 4 |
| Mean spacing (Myr) | 793 | 538 | 556 | | none set | | 600–650 |
| Roundness of dispersed continents (fatness) | 0.524 | 0.498 | 0.500 | −0.024 ± 0.007 | none set | | |

**First breakup, two definitions.** The criterion and the table use the **raw** one: the first time the largest
landmass holds less than 65 % of the continents. The **merged** one, which the engine's tenures and the review's first
figures use, bridges breaks shorter than 100 Myr. The two must not be compared with each other. Mean / latest, Myr:

| Worlds | Definition | Master | 11, first-step start | 11, steady start |
|---|---|---|---|---|
| 35 jasper | raw | 189 / 320 | 163 / 320 | 168 / 270 |
| 35 jasper | merged | 227 / 500 | 226 / 1040 | 193 / 770 |
| 20 dolomite | raw | 198 / 310 | | 160 / 260 |
| 20 dolomite | merged | 246 / 480 | | 169 / 280 |

By the criterion's definition no run went over 600 Myr, with either start. By the merged one two of the 35 jasper
worlds do at 11 with the first-step start and one with the steady start. The new start has no measurable effect on first breakups: paired, +5 ± 9 Myr raw and −32 ± 40 merged.

### Second review: supercontinents come back too soon

The second review ran 32 more seeds (kestrel1–32). The averages hold, but **starting supercontinents break up on time and
then mostly come together again by about 600 Myr**.

| 32 kestrel worlds, 3 Gyr | Master | 11 | Limit |
|---|---|---|---|
| Time assembled (%) | 16.3 | 33.0 | 20–40 |
| Assembled at 600–900 Myr, worlds that start assembled (%) | 9 | 54 ± 7 | near the later share, 21–35 |
| Worlds assembled at 600 Myr | 3 | 16 | |
| Median gap, first breakup to next assembly (Myr) | 650 | 290 | Earth ≈ 430 |
| Longest episodes (Myr) | 630, 540 | 1830, 1420 | |
| Worlds assembled for more than half the time | 0 | 2 (76 % each) | ≤ a tenth |
| 99th-percentile seafloor age (Myr) | 234.4 | 240.0 (+5.7 ± 1.8) | ≤ 245 |
| Large continents, mean number | 4.39 | 3.50 (−0.89 ± 0.14) | |
| Land in finished worlds at 400 Myr (% of globe) | | +1.2 ± 0.4 | |

On these seeds and dolomite, 2 of 64 worlds hold one supercontinent for over 1000 Myr.

### Why they come back, and a trial of a physical fix

**Cause: the slabs of the first 300 Myr.** Tested on the 20 dolomite worlds that start assembled, at 11 cm/yr:

| Change | Assembled at 600–900 Myr (%) | Assembled at 600 Myr | Median gap (Myr) |
|---|---|---|---|
| None | 66 ± 6 | 18 of 20 | 275 |
| No pull | 7 ± 4 | 1 | 580 |
| Slab record wiped at 300 Myr | 12 ± 5 | 1 | 765 |
| Pull only from 600 Myr on | 10 ± 5 | 1 | 645 |
| Record fades over 150 Myr | 34 ± 6 | | 200 |
| Flow grows with the amount of slab | 43 ± 8 | 13 | 340 |
| One-sided (degree-1) part only | 49 ± 8 | 13 | 245 |
| Two-sided (degree-2) part only | 10 ± 5 | 2 | 745 |

There is only one landmass at the start, so its slabs lie to one side of the globe: the record's one-sided part points at
the opposite ocean (cosine to the center of the continents ≈ −0.85 at 50–200 Myr). All fragments drift there and
meet. Two simplifications make this too strong: the flow ignores how much slab there is, and it weighs the one-sided part
too heavily. Stokes flow in a spherical shell answers the two-sided part 2.7–4.4 times as strongly, not equally. The 300 Myr
fading time is not the cause; a shorter one brings the continents back sooner.

**The trial** (local branch `feature/r28-slab-weight-flow`, not merged here) lets the weight of the slabs drive the flow, measured against
the floor that sinks on Earth in 300 Myr, weighs the two-sided part 3.2 times, and starts with an empty record. Its strength was
chosen once, on 24 other seeds (marl1–24): 6 cm/yr, the weakest that met every criterion there; 5 was too weak, and
7 to 9 kept too many worlds assembled for too long. On 32 seeds used for nothing before (travertine1–32), 3 Gyr:

| | Master | Trial | Limit | Met |
|---|---|---|---|---|
| Time assembled (%) | 14.0 | 25.9 (+11.9 ± 2.7) | 25–40 | yes |
| Assemblies per Gyr | 0.90 | 1.25 | 0.59–1.67 | yes |
| Mean length of an episode (Myr) | 127 | 178 | 100–250 | yes |
| Episodes over 600 Myr | 0 of 106 | 6 of 140, longest 1240 | ≤ 5 % | yes |
| Worlds assembled at least half the time | 0 | 2 of 32 | ≤ a tenth | yes |
| First breakup, mean / latest (Myr) | 182 / 330 | 187 / 290 | mean 100–250 | yes |
| Assembled at 600–900 Myr, against 1500–3000 (%) | 8 / 11 | 24 / 29 | within 1.25 times | yes |
| **Median gap, first breakup to next assembly (Myr)** | 385 | **645** (95 % range 465–860) | 300–600 | **no** |
| 99th-percentile seafloor age (Myr) | 238.7 | 242.3 (+3.7 ± 1.8) | ≤ 245 | yes |
| Core share at 2 Gyr | 0.716 | 0.716 | ≥ 0.70 | yes |

`continent_shape` and `seafloor_age` pass with it. Random sets of eight out of 64 worlds pass `continent_shape` 47 % of the
time, against 70 % without the pull, so that pass is partly luck. R7 averages 0.866 at 400 Myr (0.864 on master) and 0.827 at
2000 Myr (0.887), on four worlds. The early regathering is gone, but one criterion is missed, so the trial is not adopted.

### Finished worlds (Standard, 11 cm/yr)

At 400 Myr on 40 seeds (the eight test seeds and basalt1–32), paired:

| | Before | After | Difference |
|---|---|---|---|
| Highest peak (km) | 7.09 (5.5–9.8) | 6.96 (5.1–9.0) | −0.14 ± 0.18 |
| Land above 2 km (% of land) | 6.5 | 5.9 | −0.6 ± 0.5 |
| Coast 0–100 km (m) | 199 | 198 | −1 ± 5 |
| Land (% of globe) | 25.3 | 26.1 | +0.8 ± 0.4 |

- **Peaks do not grow on average.** One world passes 9 km, terraforge at 9.04 km; one did before (basalt15, 9.8 km).
- **R7** (terraforge / alpha / kepler / beta), no hard failures:

| | Before | After |
|---|---|---|
| 400 Myr | 0.857 / 0.912 / 0.844 / 0.841, mean 0.864 | 0.889 / 0.877 / 0.748 / 0.941, mean 0.864 |
| 2000 Myr | 0.933 / 0.936 / 0.765 / 0.913, mean 0.887 | 0.875 / 0.943 / 0.877 / 0.856, mean 0.888 |

### What got worse
- **The oldest seafloor gets older.** The 99th-percentile age rises by 6.2 ± 1.6 Myr on the 48 jasper seeds
  (first-step start), by 5.7 ± 1.8 on kestrel and by 1.7 ± 2.2 on dolomite, but not on basalt (−0.4 ± 1.8). At 240.5 Myr the margin to the
  limit of 245 is thin, and Earth's value is ≈ 180.
- **Some worlds stay assembled for long.** 7 of the 32 dolomite worlds are assembled for at least 45 % of the time, against
  none before, and one of them for more than half.
- **Dispersed continents are less rounded**, 0.524 → 0.500.
- **Kepler at 400 Myr** falls from 0.844 to 0.748 on R7; only 2.3 % of its land there lies above 2 km. The mean does not change.
- **High land at 400 Myr** may fall slightly, 6.5 → 5.9 % of land; the difference is about its own error.

## 7. `continent_shape` fails with the steady start

`seafloor_age` passes, unchanged. **`continent_shape` fails**: terraforge's supercontinent from 2000 to 2700 Myr lasts
700 Myr, and the test allows 600 on that one world. The test, its limits and its seeds are unchanged.

The 700 Myr are a merged episode. The largest landmass falls apart briefly at 2190, 2270–2290 and 2310–2340 Myr, and
breaks under 100 Myr are bridged. The longest unbroken stretch is 350 Myr.

The test's own eight worlds, judged by its limits (at 11 the test itself was run too, with the same result):

| Pull (cm/yr) | Start | Time assembled | Per Gyr | Core at 1 / 2 / 3 Gyr | Lowest world | Result |
|---|---|---|---|---|---|---|
| 0 | – | 11 % | 0.88 | 0.731 / 0.718 / 0.711 | 0.673 | meets all |
| 10 | first step | 34 % | 1.75 | 0.742 / 0.709 / 0.710 | 0.6499 | kepler's core share below 0.65 |
| 11 | first step | 31 % | 1.62 | 0.727 / 0.718 / 0.717 | 0.656 | meets all |
| 10 | steady | 29 % | 1.71 | 0.730 / 0.714 / 0.708 | 0.675 | terraforge's least round moment 0.285, limit 0.30 |
| **11** | steady | 34 % | 1.62 | 0.750 / 0.725 / 0.711 | 0.682 | terraforge assembled for 700 Myr, limit 600 |

**What the result says.** All limits on averages and on the compactness of the eight worlds are met, with more room than
before. What fails is one check on a single world, for an episode of a kind the criteria allow in up to 5 % of cases
(2 of 169 on dolomite). Any change to the start gives terraforge a different history. Random sets of eight out of 40
worlds (dolomite and the test seeds) meet every limit of the test 56 % of the time without the pull, 75 % at 10 and
54 % at 11. At 11, 13 of 40 worlds would miss one of the checks made on terraforge alone, against 7 at 10
and 4 without the pull, so the pull does make those checks harder to pass.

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

- **`continent_shape` fails** at both strengths on one terraforge check each (§7).
- **The early flow** under the continents is 1.7 cm/yr at 400 Myr against 0.7 later. It comes from the first slabs,
  which lie opposite the only landmass, and it brings starting supercontinents back by about 600 Myr. A trial fix misses one criterion (§6).
- **The start is wrong for worlds unlike Earth:** from half to about 2.6 times the later mean over radius 0.3–2
  and heat 0.5–4 (§3).
- **The start is still 29 % light**, probably because the model renews its floor faster than Earth does. It was not raised to fit.
- **The oldest floor**, at 240.5 Myr, is close to the limit of 245.
- **Slabs are too evenly spread.** The slab pattern is weak because trenches ring most dispersed
  continents, instead of one ocean as around the Pacific today.
- **One flow.** R24's upwelling and this flow are separate terms of what is one convection field on Earth.
- **Plate speed** is still about 20 % below Earth's.

## 10. Commands

```
cargo run -p terraforge-worldcore --release --example supercontinent_cycle            # 8 seeds × 3 Gyr
CYCLE_TRACE=1 cargo run -p terraforge-worldcore --release --example supercontinent_cycle -- alpha 900 30  # prints slab dipole and flow under the continents in cm/yr
PREVIEW_TERRAIN_ONLY=1 cargo run -p terraforge-worldcore --release --example preview -- out/<seed> <seed> standard
```
