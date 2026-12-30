# R25: age-dependent subduction initiation and the oldest ocean floor

Status: implemented on `feature/r25-subduction-initiation` (PR #21), engine 0.16.16, SPEC v0.4.27.
The first version was measured on engines 0.16.2–0.16.6; this note describes the version rebased
onto R10, R27, R11, R12 and R30, and the changes after its two reviews (§5.4–§5.9). Results are in §6.
**Changed since:** the trench direction, the start rate and several rules below were corrected after R28; §8 holds what runs now.

## 1. Problem
On master (engine 0.16.14) the 99th-percentile seafloor age averages 342 Myr over 0.4–3 Gyr on 36
seeds; Earth's is ≈ 150–180 Myr. The old rule tried once per ≈ 60 Myr to start a trench at one
random passive-margin cell. It ignored how much old floor there was, and old floor inside oceanic
plates, against younger floor across fossil ridges and fracture zones, could never founder.

## 2. Earth references
| Topic | Finding | Source |
|---|---|---|
| Age grid | oldest in-place floor ≈ 180–200 Myr; triangle area–age distribution | Müller et al. 2008, *G³* 9:Q04006, [doi:10.1029/2007GC001743](https://doi.org/10.1029/2007GC001743); Parsons 1982, *JGR* 87:289 |
| Spontaneous vs induced initiation | old, dense floor founders at weak zones: passive margins, fracture zones and transforms with an age contrast (Izu–Bonin–Mariana, ≈ 52 Ma). Induced initiation follows forced convergence | Stern 2004, *EPSL* 226:275, [doi:10.1016/j.epsl.2004.08.007](https://doi.org/10.1016/j.epsl.2004.08.007) |
| Fracture-zone initiation | ≈ 100 km of forced convergence turns a fracture zone into a self-sustaining trench (abstract; full text not read) | Hall et al. 2003, *EPSL* 212:15, [doi:10.1016/S0012-821X(03)00242-5](https://doi.org/10.1016/S0012-821X(03)00242-5) |
| Frequency | about half of today's subduction zones started in the Cenozoic; initiation is a routine part of plate tectonics | Gurnis, Hall & Lavier 2004, *G³* 5:Q07001, [doi:10.1029/2003GC000681](https://doi.org/10.1029/2003GC000681) |
| Where trenches start | of a dozen starts in the last 100 Myr most were forced and lay near existing subduction zones (abstract) | Crameri et al. 2020, *Nat. Commun.* 11:3750, [doi:10.1038/s41467-020-17522-9](https://doi.org/10.1038/s41467-020-17522-9) |
| Passive margins | in models, the age of the ocean floor is of secondary importance at a passive margin; thin, hot continental lithosphere favors a trench (abstract; full text not read). **This does not support a rate that grows with age at passive margins**, so it is not used as a basis for one | Nikolaeva, Gerya & Marques 2010, *JGR* 115:B03406, [doi:10.1029/2009JB006549](https://doi.org/10.1029/2009JB006549) |
| Loss by age | the area of floor falls about linearly with age to nothing near 180 Myr, so the share of floor lost per Myr, 1 / (180 − age), climbs steeply near that age. The model's cube of the excess age is our simple stand-in for this, not a published law | derived from Parsons 1982 (abstract, and as cited by Becker et al. 2008) |
| Plate boundary with both directions | the Pacific sinks under North Island and Australia sinks under the Pacific south of New Zealand (Puysegur) | general knowledge; no source checked |
| Margin strength | intact passive margins resist failure; sediment loading and weakening are needed, so young margins do not fail | Cloetingh, Wortel & Vlaar 1989, *PAGEOPH* 129:7; Mueller & Phillips 1991, *JGR* 96:651, [doi:10.1029/90JB02237](https://doi.org/10.1029/90JB02237) |
| Trench propagation | trenches extend along strike into old basins (subduction invasion of the Atlantic: Gibraltar, Lesser Antilles, Scotia) | Duarte et al. 2013, *Geology* 41:839, [doi:10.1130/G34100.1](https://doi.org/10.1130/G34100.1) |
| Distribution shape | the triangle needs subduction at every age; consumption that is independent of age per unit area gives an exponential | Coltice et al. 2012, *Science* 336:335, [doi:10.1126/science.1219120](https://doi.org/10.1126/science.1219120) |
| Arc additions | 30–90 km³ per km of arc per Myr across convergence rates of 2–10 cm/yr | Scholl & von Huene 2009; Jicha & Jagoutz 2015 |
| New arcs | forearc spreading and boninites for ≈ 5–7 Myr before a normal arc at Izu–Bonin–Mariana | Stern 2004 |

## 3. What changed (`tectonics/sim.rs`)
- **Sites and rate.** A site is ocean floor older than 100 Myr, not already at a convergent or
  divergent boundary, next to its own plate's continent or to floor at least 30 Myr younger.
  Each step makes two independent draws, one over all sites on plate boundaries and one over all sites
  inside plates, so at most one trench of each kind starts per step. Each draw succeeds with probability
  1 − exp(−0.018 · w · Σ length₁₀₀₀ km · ((age − 100) / 100)³ · Δt · mantleHeat), summed over its own
  sites, with w = 1 on plate boundaries and 0.02 inside plates, so the start rate does not depend on the
  time step. A cell counts as one kind or the other by its first weaker neighbor in mesh order (see the
  handoff). A boundary whose trench already sinks that way is not a site; one
  whose trench sinks the other way is.
  No age is capped or reset.
- **The whole plate sinks.** Inside a plate, the plate splits along the trench line, which
  follows the weak zone over 4 cells. Everything behind it becomes the sinking plate, and each
  continent stays whole on the side that holds most of it. On a plate boundary nothing is split.
- **One direction per trench.** Ocean floor sinks the same way along a whole boundary
  (`sinks_under`). A start from the overriding side reverses the whole boundary, and nearly all starts on
  plate boundaries do this (§5.10). A trench confined to a continental margin may
  face the other way. When plates merge, the longer slab's direction stays.
- **Severed plates.** A plate that another has cut in two is now two plates
  (`separate_severed_plates`); pieces under 1 % of the sphere join a neighbor.
- **A gentle start.** A 1.5 cm/yr push toward the weak zone starts the convergence and fades.
- **Slabs have a length.** `SimState::subduction_zones` records the slab length per plate pair.
  Slab pull grows with it up to 760 km (660 km depth). The arc starts at 150 km and is mature at
  400 km. Plates split off keep their parent's slabs, and a slab stays
  down when another overriding plate takes over its trench; a trench idle for 10 Myr loses its slab.
- **Continental arcs** add 60 km³/km/Myr at 5 cm/yr, with the square root of convergence above that.
  Below 5 cm/yr the older fade-out between 1.5 and 5 cm/yr also applies. The formula gives 2, 19, 44, 61
  and 86 km³/km/Myr at 2, 3, 4, 5 and 10 cm/yr, so slow margins fall below Earth's 30–90. The average
  over all such margins in 16 worlds goes from 143 on master to 84, near the top of that range.
  Retroarc shortening is 1.55 times stronger, which replaces about 30 % of the thickening taken out of the
  arcs (32 seeds). The missing shortening is a follow-up.

## 4. Overlap with later work
| Part of the first version | Now | Why |
|---|---|---|
| 3–6 cm/yr push on the new plate | 1.5 cm/yr | R10's slab pull drives the plate; the old push added the same force twice |
| Only old floor within 0.3–0.6 rad breaks away | the whole plate behind the trench | §5.1 |
| Start rate 0.002, one rate everywhere | 0.018 on plate boundaries, 0.00036 inside plates | §5.4, §5.7–§5.9 |
| √ convergence for every arc | continental arcs only | island arcs on R30's rule already make 27–81 km³/km/Myr; the root stopped fast ones from maturing |
| "Andean shortening follows the overriding plate" as a reason for the root | dropped | R27's retroarc shortening does this |
| `RIDGE_DIAG_EVENTS` | dropped | `EVENTS=1` on master does the same |

R27's trench motion, R30's crust rules, R11's eruptions (now scaled by arc maturity) and R12's
climate need no change. The old passive-margin rule is replaced, not kept beside the new one.

## 5. Diagnosis of the first version on this base
### 5.1 Too few supercontinents
Rebased unchanged apart from the arc root, R25 gave 0.33 assemblies per Gyr per seed on the 8 test
seeds against 1.08 on master. The breakaway took only the ocean floor and left the continent of
the same plate behind, so no slab pulled that continent toward the trench. Letting the plate
split along the trench, with its continents, gave 1.17 (start rate 0.002) and 1.46 (0.0005).
### 5.2 Ragged continents
Continental core share fell from 0.735 to 0.705–0.713. Switching processes off one at a time (8
test seeds) gave 0.738 with half the continental arc growth, 0.736 without back-arc extension,
0.726 without subduction erosion and 0.721 without island arcs, against 0.713. Back-arc extension
is real and stays. Arc growth was wrong: 7–8 km³/yr, or ≈ 140 km³ per km of margin per Myr
against Earth's 30–90, partly because it still held the shortening R27 models separately.
### 5.3 Tried and not used
- Resistance of young trenches, and weaker passive margins: no clear effect.
- Capture of slabless plates by a neighbor (Kula, Phoenix): almost no plate lacks a slab (§5.8).
- Restarting a continent's rifting clock when it joins a sinking plate: better shape numbers
  (core 0.727 against 0.715), but a continent that sheds ocean floor keeps its clock on master.

### 5.4 After the first review
The reviewed version (commit `e18e9fe`) kept core share 0.017 below master and mean seafloor age at
46 Myr. Means over 0.4–3 Gyr on 8 or 16 calibration seeds, one change at a time (standard error
of the core share ≈ 0.005 on 8 seeds, so read small steps as noise):

| Version | Seeds | Plates | Core | Thin | Mean age | 99th pct. |
|---|---|---|---|---|---|---|
| master | 8 | 13 | 0.731 | 0.0379 | 62 | 344 |
| reviewed version | 8 | 19 | 0.710 | 0.0410 | 47 | 218 |
| + severed plates separated | 8 | 24 | 0.721 | 0.0383 | 53 | 251 |
| + one direction per trench | 8 | 25 | 0.715 | 0.0386 | 53 | 243 |
| + trench only along old floor, transform beyond | 8 | 25 | 0.722 | 0.0381 | 53 | 250 |
| master | 16 | 13 | 0.736 | 0.0374 | 62 | 350 |
| starts 50 times likelier on plate boundaries, cube of excess age, rate 0.042 | 16 | 24 | 0.735 | 0.0360 | 52 | 216 |

- **Severed plates.** On master and in the reviewed version ≈ 14 % of the globe is detached
  pieces of plates that still move with a plate they no longer touch, and half of the trench
  length borders such a piece. Splitting plates at every start made more boundary around them.
  Separating them cut boundary length by 22 %, trench length by 21 % and flux by 24 %. This is
  the largest single cause of the low mean age.
- **Splitting too many plates.** With one rate everywhere, ≈ 96 % of the weak zones by weight lay
  inside a plate (three seeds), so most starts made a new plate, with new sutures and margin trenches. Most of
  Earth's recent starts are at or near existing boundaries. Weighting boundaries 50 to 1 reaches the same
  oldest age with fewer splits. In that version 76 % of the boundary starts hit a trench that
  already ran the same way and only pushed it again, and 70 % of the other starts lay inside a plate
  (6 seeds). §5.7 has the result without the repeated pushes.
- **Direction.** Cells sinking against the main direction of their boundary fall from 20 % to
  2 % with one direction. The reviewed version had 7 %: merging plates
  left ocean floor marked as sinking both ways (22 % of ocean-ocean trench cells). Keeping the
  longer slab's direction leaves 4 % (16 seeds), nearly all at continental margins, where a trench
  may face the other way; ocean-ocean boundaries hold 0.1 %. By itself this changed neither age nor shape.
- **Trench only where floor is old.** Ending the cut where the old floor ends, with side
  boundaries free to act as transforms, changed nothing beyond the noise (two pairs of runs), so the
  simpler whole-plate cut stays.

### 5.5 Mean age against oldest age
Mean and 99th-percentile age rise and fall together. On 8 calibration seeds, changing only the weights
of sites inside plates and on boundaries and the power of the excess age (before the final rules for direction and push):

| 99th percentile (Myr) | Mean age (Myr) | Plates | Core |
|---|---|---|---|
| 314 | 66 | 18 | 0.733 |
| 251 | 58 | 21 | 0.729 |
| 238 | 57 | 21 | 0.742 |
| 219 | 53 | 23 | 0.730 |
| 207 | 50 | 24 | 0.729 |

Earth has both 64 and ≈ 180. The model cannot reach both with these processes; a lower
start rate raises both (§5.9).

### 5.6 How often starts push a plate boundary
Before §5.7, old floor along an existing boundary kept starting trenches, each with a push, so the start
rate also moved plates together. On 24 calibration seeds:

| Rate on boundaries / weight inside plates | Assemblies per Gyr | Share assembled | Core | Mean age | 99th pct. |
|---|---|---|---|---|---|
| master | 0.93 | 0.14 | 0.738 | 62 | 344 |
| 0.084 / 0.0125 | 1.65 | 0.29 | 0.746 | 52 | 211 |
| 0.042 / 0.02 (second reviewed version) | 1.31 | 0.26 | 0.734 | 52 | 216 |
| 0.084 / 0.0125, no push where a trench already runs | 0.97 | 0.15 | 0.720 | 50 | 213 |

0.084 was tried first. It failed `continent_shape`: its cycle seed was assembled for 47 % of the
time (limit 45 %), and 7 of 24 fresh worlds went past one of that seed's limits on share,
tenure or fatness, against 1 on master. The last row shows that part of the compactness comes from
continents gathering more often, not only from fewer splits.

### 5.7 Without repeated pushes
A boundary whose trench already sinks the same way is no longer a site, so it adds neither rate nor push.
A boundary whose trench sinks the other way still is (§5.10). On the
first 24 calibration seeds (the split column on 8 seeds, the last two rows on 16 seeds):

| Version | Core at 1 / 2 / 3 Gyr | Thin | Mean age | 99th pct. | Assemblies per Gyr | Share assembled | Plates | Starts on boundaries, reversals included |
|---|---|---|---|---|---|---|---|---|
| master | 0.743 / 0.733 / 0.720 | 0.0373 | 61.5 | 344 | 0.93 | 0.14 | 13.3 | |
| repeated pushes, rate 0.042 | 0.743 / 0.730 / 0.718 | 0.0359 | 52.2 | 216 | 1.31 | 0.26 | 24.0 | |
| no repeated pushes, rate 0.042 | 0.730 / 0.699 / 0.691 | 0.0385 | 50.2 | 216 | 0.92 | 0.16 | 26.6 | 46 % |
| rate 0.028 | 0.734 / 0.717 / 0.705 | 0.0374 | 52.6 | 226 | 1.03 | 0.22 | 24.9 | 46 % |
| rate 0.014 | 0.722 / 0.715 / 0.707 | 0.0373 | 55.6 | 246 | 0.94 | 0.20 | 23.6 | 43 % |
| rate 0.042, no starts inside plates | 0.765 / 0.757 / 0.749 | 0.0314 | 93.1 | 510 | 1.36 | 0.21 | 13.5 | 100 % |
| rate 0.042, starts inside plates only below 18 plates | 0.739 / 0.739 / 0.736 | 0.0346 | 67.9 | 319 | 0.98 | 0.19 | 18.5 | |
| rate 0.042, no inside starts at passive margins | 0.729 / 0.714 / 0.699 | 0.0377 | 50.3 | 220 | 0.75 | 0.17 | 26.1 | |

- Every start inside a plate splits it. The core share falls with the number of plates, and the
  starts that split plates are also the ones that recycle the oldest floor. Repeated pushes hid this.
- Boundaries hold 0.6 % of the weak zones by length and excess age, so even 50 to 1 gives them only
  about a quarter of the starts drawn; many of the inside starts are then dropped for being too small.
- At rate 0.042 `continent_shape` fails (mean core 0.695 at 2 Gyr, bound 0.70).

### 5.8 Would capturing slabless plates remove enough plates? (no)
When subduction of a small plate stops, a neighbor can capture it: the Monterey plate joined the Pacific
plate at about 20 Ma after spreading stopped (Nicholson et al. 1994) and the Magdalena plate from about
12 to 7–8 Ma (Michaud et al. 2006, cited by Brothers et al. 2012). Only abstracts and search summaries
were read. The model already joins plates under 0.2 % of the sphere to a neighbor after 30 Myr.

On the 8 `continent_shape` seeds, 400–3000 Myr, with §5.7's first fix at rate 0.042:

- 87 new plates appear per Gyr and 26.6 exist at a time.
- 0.9 of them have had no trench of their own for 10 Myr or longer. Half of these are more than
  86 % continent, and all of them override a neighbor's trench.
- 0.06 at a time have also moved within 1 cm/yr of a neighbor for 10 Myr; at 2 cm/yr it is 0.22.
- 7 plate pairs per Gyr come to qualify at 1 cm/yr and 21 at 2 cm/yr.

The rule was therefore not built. The extra plates keep an active slab.

### 5.9 Lower start rates
Same fix. The tests use 8 seeds, the other columns the first 24 calibration seeds.

| Rate | `continent_shape` | p99 / mean in `seafloor_age` (limit 220) | Core at 1 / 2 / 3 Gyr | Thin | 99th pct. | Mean age | Assemblies per Gyr | Share | Plates | Random 8-seed sets passing core and thin |
|---|---|---|---|---|---|---|---|---|---|---|
| 0.028 | fails (3 Gyr core 0.694) | 221 / 53 | 0.734 / 0.717 / 0.705 | 0.0374 | 226 | 52.6 | 1.03 | 0.22 | 24.9 | 77 % |
| 0.027 | fails (3 Gyr core 0.698) | 229 / 55 | | | | | | | | |
| 0.026 | passes (3 Gyr core 0.700) | 223 / 53 | 0.735 / 0.716 / 0.703 | 0.0378 | 227 | 52.4 | 0.81 | 0.14 | 25.1 | 65 % |
| 0.024 | passes | 227 / 55 | | | | | | | | |
| 0.022 | fails (3 Gyr core 0.688) | 227 / 55 | 0.734 / 0.717 / 0.699 | 0.0378 | 231 | 53.3 | 0.93 | 0.16 | 24.7 | 40 % |
| 0.020 | fails (3 Gyr core 0.697) | 234 / 56 | | | | | | | | |
| 0.018 | passes | 235 / 56 | 0.736 / 0.720 / 0.712 | 0.0370 | 239 | 54.4 | 0.71 | 0.10 | 24.2 | 98 % |
| 0.016 | passes | 242 / 56 | | | | | | | | |
| 0.014 | fails (one supercontinent lasts 650 Myr) | 241 / 56 | 0.722 / 0.715 / 0.707 | 0.0373 | 246 | 55.6 | 0.94 | 0.20 | 23.6 | 91 % |
| master | passes | | 0.743 / 0.733 / 0.720 | 0.0373 | 344 | 61.5 | 0.93 | 0.14 | 13.3 | 67 % |

Pass and fail alternate as the rate changes, so near these rates the 8-seed result is partly chance.
No rate from 0.014 to 0.028 meets the age limit of 220 Myr. 0.018 is used: of the rates run on
the calibration seeds it has the best mean core share, and random 8-seed sets pass most often.

### 5.10 Starts that reverse a running trench
Found in the last review of this PR, after the final run. It was left unchanged and is to be resolved after R28.

- **How often.** On 6 seeds (slate1–6, 1.5 Gyr, rate 0.018) 322 of 690 starts lay on plate boundaries. In 304
  of them (94 %) the opposite trench was marked as running, in 298 (93 %) it had converged in that same
  step, and in 273 (85 %) at least 3 of its cells were sinking just before. The median trench of those 273
  had 31 sinking cells and converged at 5.8 cm/yr. So only about 18 new trenches formed on boundaries,
  against 368 inside plates.
- **What it does.** 16 paired seeds (slate1–16, 3 Gyr) with and without these starts:

| | With reversals (this version) | Without | Difference |
|---|---|---|---|
| Starts per 3 Gyr | 255 | 153 | −103 ± 5 |
| 99th-percentile seafloor age (Myr) | 238.1 | 238.2 | +0.2 ± 2.8 |
| Mean seafloor age (Myr) | 54.6 | 53.9 | −0.7 ± 0.7 |
| Core share at 2 Gyr | 0.725 | 0.707 | −0.019 ± 0.005 |
| Core share at 3 Gyr | 0.711 | 0.699 | −0.011 ± 0.008 |
| Share of time assembled | 0.198 | 0.122 | −0.076 ± 0.047 |
| Random 8-seed sets passing core and thin (rough, 16 worlds) | 99 % | 37 % | |

Reversals do nothing for the oldest floor. They raise core share, so the results in §6 understate what
splitting plates costs in compactness.

- **On Earth** polarity reversal is one of the known ways a subduction zone starts (Crameri et al. 2020). It is
  usually explained by buoyant crust reaching the trench: McKenzie proposed it after arc–continent collision,
  and the Solomon Islands arc reversed with the Ontong Java Plateau at its trench (Cooper & Taylor 1985,
  *Nature* 314:428, [doi:10.1038/314428a0](https://doi.org/10.1038/314428a0); search summaries only, papers
  not read). That old floor at one point is not an equivalent trigger is the reviewer's judgment.

## 6. Results
Rate 0.018, Standard, 3 Gyr, means over 400–3000 Myr on 32 seeds never used before (feldspar1–32), run
once after the rate was fixed, paired against master (engine 0.16.14); ± is the standard error of the
paired difference. Trench length and subduction flux are sums over boundary cells, so use them for
comparison, not as absolute values. All runs came before the lake routing of PR #34, which leaves the
history output unchanged (3 of these seeds rerun over 3 Gyr); the relief gate and R7, measured on
finished worlds, may shift with it. The criteria were set before the run:

| Criterion | Before | After | Difference | Limit | |
|---|---|---|---|---|---|
| Core share at 2 Gyr | 0.728 | 0.712 | −0.0163 ± 0.0042 | within 0.015 | **missed**, accepted by the owner |
| Core share at 3 Gyr | 0.720 | 0.706 | −0.0141 ± 0.0044 | within 0.015 | met |
| Random 8-seed sets passing the core and thin bounds of `continent_shape` | 55 % | 79 % | | at least master | met |
| 99th-percentile seafloor age (Myr) | 343 | 238 | −105 ± 6 | ≤ 245 | met |

| Quantity | Before | After | Difference | Earth |
|---|---|---|---|---|
| 99th-percentile seafloor age (Myr) | 343 | 238 | −105 ± 6 | 150–180 |
| Mean seafloor age (Myr) | 61.2 | 54.2 | −7.0 ± 0.6 | 64 |
| Assemblies per Gyr per seed | 0.73 | 0.71 | −0.02 ± 0.14 | 1.0–1.7 |
| Share of time assembled | 0.125 | 0.112 | −0.013 ± 0.022 | 0.25–0.4 |
| Core share | 0.734 | 0.723 | −0.010 ± 0.003 | |
| Core share at 1 Gyr | 0.741 | 0.733 | −0.007 ± 0.005 | |
| Thin share | 0.0382 | 0.0378 | −0.0004 ± 0.0004 | |
| Thin share at 1 / 2 / 3 Gyr | 0.0375 / 0.0381 / 0.0394 | 0.0365 / 0.0394 / 0.0401 | −0.0009 / +0.0013 / +0.0007, ± 0.001 | |
| Dispersed fatness, mean | 0.529 | 0.525 | −0.004 ± 0.008 | |
| Orogen share of the continents | 0.184 | 0.132 | −0.052 ± 0.003 | |
| Land share (%) | 26.0 | 24.8 | −1.2 ± 0.2 | 29 |
| Share of land above 2 km (%) | 14.1 | 10.1 | −4.0 ± 0.3 | |
| Trench length (1000 km) | 126 | 118 | −8 ± 1 | |
| Subduction flux (km²/yr) | 7.5 | 6.8 | −0.7 ± 0.1 | |
| Plates | 13.4 | 24.7 | +11.3 ± 0.2 | |
| Plates of 0.5–5 % of the globe | 5.2 | 15.4 | +10.2 ± 0.3 | |
| Area of the seven largest plates (%) | 83 | 63 | −20 ± 1 | 64–94 (§8.1) |
| Sea-level swing (m) | 313 | 285 | −29 ± 11 | |

Worst world at the three checked times: core 0.637 → 0.656, thin 0.0507 → 0.0488. First breakup (18
seeds that start assembled): 165 → 168 Myr. The limits `continent_shape` puts on its one cycle seed
(share, tenure, fatness) would fail 3 of these 32 worlds (2 on fatness, 1 on tenure) and 1 on master.

`continent_shape` passes with its bounds unchanged. `tests/seafloor_age.rs`, new with this change, holds
the mean above 50 Myr and the oldest age within 150–245 Myr over eight seeds (56 and 235). Its upper
limit was first 220 Myr and was raised because no tested rate met 220 and also passed `continent_shape`
(§5.9). Master has 324 Myr and fails it.

Relief gate (400 Myr) and R7 aggregate, before → after:

| Seed | Coast 0–100 km (m) | Land ≥ 2000 m (%) | Peak (km) | R7, 400 Myr | R7, 2000 Myr |
|---|---|---|---|---|---|
| terraforge | 194 → 163 | 6.7 → 3.9 | 7.12 → 6.74 | 0.919 → 0.857 | 0.851 → 0.933 |
| alpha | 234 → 216 | 8.8 → 7.2 | 8.53 → 7.32 | 0.963 → 0.910 | 0.844 → 0.936 |
| kepler | 226 → 162 | 9.4 → 3.9 | 7.08 → 5.84 | 0.707 → 0.844 | 0.884 → 0.765 |
| beta | 301 → 196 | 8.9 → 4.6 | 8.34 → 6.72 | 0.877 → 0.841 | 0.902 → 0.914 |
| mean | 239 → 184 | 8.5 → 4.9 | 7.77 → 6.65 | 0.867 → 0.863 | 0.870 → 0.887 |

## 7. Open
See §8.8 and `docs/handoff/r25-subduction-initiation.md`.

## 8. Follow-up after R28: trench direction (`feature/r25-trench-direction`)

### 8.1 Earth, measured like the model
Plate polygons of today (PB2002, Bird 2003) and two published reconstructions of the last 230 Myr (Zahirovic et al. 2022;
Müller et al. 2016), put on the model's mesh and measured with the same code:

| Measure | Earth, mean (range) | Earlier target |
|---|---|---|
| Area of the seven largest plates (%) | 79 (64–94), today 81 | ≈ 94, not confirmed by any source |
| Plates of 0.5–5 % of the globe | 8 (1–15) | |
| Compactness of plate outlines | 0.33 (0.30–0.37) | |
| Coast with a trench (%) | 25 (21–32); 16–23 by PB2002 | 14–19, too narrow |
| Trench length (1000 km) | 77 (66–85); 63 by PB2002 | 63 |

New trenches: 70 Cenozoic sites with about 70,000 km of trench, about one start per Myr (Lallemand & Arcay 2021,
*Earth-Sci. Rev.*, [doi:10.1016/j.earscirev.2021.103779](https://doi.org/10.1016/j.earscirev.2021.103779)). That is about 1,060 km per Myr. It includes trenches
that replaced another one: by a 2019 conference abstract of the same authors (EGU2019-3378, about thirty cases), about half began on transform faults,
fracture zones or strike-slip faults and most others by a flip or jump of subduction. **Unchecked:** only a search summary was read, and it gives no lengths.
The same authors find that the sinking plate is as often the younger as the older one. Only search summaries were read; the paper
was blocked by the network.

### 8.2 The fault
`advect` settled every overlap of two ocean floors by age: the older floor was consumed. `SubductionZone::beneath_ocean` has
known since R25 which plate sinks, but only the classification of boundaries used it. Where the overriding plate carried older
floor, that plate was eaten instead, cell by cell along one trench. The start rate had been calibrated on this.

### 8.3 Changes, one at a time
Paired against R28 on 16 tuning seeds (ember1–16), 2 Gyr, means after 400 Myr. Each row holds the rows above.

| Step | 99th-percentile age (Myr) | Mean age (Myr) | Compactness | Coast with trench (points) | Arcs (% of globe) | Speed (cm/yr) | Land above 2 km (% of land) |
|---|---|---|---|---|---|---|---|
| R28 | 220.2 | 59.5 | 0.221 | 47.4 % | 0.52 | 3.71 | 9.9 |
| The sinking plate is consumed | +31 ± 3 | +8.2 ± 0.7 | +0.038 ± 0.003 | −5.1 ± 0.9 | +0.24 ± 0.02 | −0.20 ± 0.06 | −2.4 ± 0.4 |
| Weakest neighbor | +24 ± 3 | +7.6 ± 0.9 | +0.037 ± 0.004 | −4.9 ± 0.7 | +0.20 ± 0.02 | −0.11 ± 0.07 | −2.4 ± 0.4 |
| Several starts per step | +23 ± 2 | +6.6 ± 0.8 | +0.038 ± 0.003 | −4.3 ± 0.6 | +0.18 ± 0.03 | −0.05 ± 0.06 | −2.0 ± 0.3 |
| No turning back, new start rate | +2 ± 2 | +3.5 ± 0.8 | +0.037 ± 0.002 | −3.1 ± 0.8 | +0.16 ± 0.02 | −0.01 ± 0.05 | −1.3 ± 0.4 |

### 8.4 Step length
Each step drew at most one start on boundaries and one inside plates. With more starts, 5 Myr steps lost some: the oldest floor of a
trial with four times the starts (here and below, the 99th percentile of floor age) was 17 ± 4 Myr older than at 2 Myr steps. Starts now follow one another at random (exponential)
intervals until the step is used up. A pair of plates starts at most once per step, because its boundary is classified again only in the
next one. At 5 Myr steps the oldest floor now differs by +1.5 ± 3.7 Myr on 8 tuning seeds (R28: +1.2 ± 5.2) and by
+9.0 ± 1.7 on 6 held-back ones (R28: +3.5 ± 4.3), and the mean age by +4.4 ± 1.1 (R28: +1.7 ± 1.3). 1 Myr steps change neither clearly (4 worlds: +5.5 ± 3.8
and +1.3 ± 1.1). Rifting still allows one breakup per step; whether that explains the rest was not tested.

So the chance at a given set of sites does not depend on the step, but whole histories still differ. The second review of PR #42 counted 167, 203 and 235
starts per Gyr at steps of 2, 5 and 10 Myr, against 54, 63 and 74 on master (4 worlds, 1.5 Gyr).

### 8.5 Start rate
Nothing found gives a rate per length of old floor, so it is calibrated, on ember1–32. One constant was tried first, `INITIATION_RATE`, at 1, 2, 4
and 8 times its value (16 seeds):

| Rate | 99th percentile of floor age against R28 (Myr) | Speed against 0.16.19 | New trench (km/Myr) | Trench that turned (km/Myr) |
|---|---|---|---|---|
| ×1 | +23 | 1.17 | 524 | 158 |
| ×2 | +8 | 1.20 | 586 | 214 |
| ×4 | −12 | 1.23 | 642 | 254 |
| ×8 | −25 | 1.26 | 729 | 315 |

R28 has 386 and 72 on the same seeds. The rate was chosen by the 99th percentile of floor age and the speed, not by these lengths: it is tuned, without a source.

None kept both the 99th percentile of floor age (at most +5 Myr) and the speed (at most 1.20). The fallback written down before the runs did: at ×4, a
plate splits only where at least 0.4 % of the globe of floor older than 150 Myr would sink (`MIN_OLD_FLOOR_AREA`, `OLD_FLOOR_MYR`).
Those two values come from the first trial of this follow-up on other seeds.

**Turning back.** At ×4, 9–12 % of all reversals followed another one of the same two plates within 10 Myr, against a limit of 5 %.
A trench that has just started now keeps its direction for the 10 Myr that `TRENCH_MEMORY_MYR` gives the old slab. This is a
modeling choice without a source. It leaves 2.9 %. Maps of one world (onyx1, 1200–1240 Myr, 2 Myr apart for the first 16) show steady boundaries.

### 8.6 Results
32 seeds not used for tuning this change (onyx1–32; an early version of R28, since replaced, was tuned on onyx1–24), 2 Gyr, means after 400 Myr, run once after the version was frozen. "0.16.19" is master before R28.

| Criterion, set before the runs | 0.16.19 | R28 | Now | Limit | |
|---|---|---|---|---|---|
| Median plate speed against 0.16.19 | 1 | 1.141 | 1.147 ± 0.014 | ≤ 1.20 | met |
| Clustering of continents | | 0.592 | 0.596 (+0.004 ± 0.006) | ≥ −0.03 | met |
| Core share | | 0.799 | 0.795 (−0.005 ± 0.002) | ≥ −0.02 | met |
| Worlds that gather again | | 32 of 32 | 32 of 32 | ≥ half | met |
| New gatherings per Gyr | | 1.23 | 1.52 (+0.28 ± 0.11) | 0.8–1.6 | met |
| Time gathered (%) | | 18.9 | 18.7 | 10–50 | met |
| Land (% of globe) | 23.2 | 25.4 | 25.2 (−0.3 ± 0.1) | ± 1.0 | met |
| 99th percentile of floor age (Myr) | 236.0 | 222.5 | 222.3 (−0.3 ± 1.6) | ≤ +5 | met |
| Highest plate count | | 34 | 35 | < 40 | met |
| Reversals that follow another within 10 Myr (%) | | 3.9 | 2.9 | < 5 | met |

| Quantity | R28 | Now | Difference | Earth |
|---|---|---|---|---|
| Mean floor age (Myr) | 59.5 | 62.9 | +3.4 ± 0.5 | 64 |
| Compactness of plate outlines | 0.223 | 0.258 | +0.035 ± 0.002 | 0.33 |
| Coast with a trench (%) | 47.8 | 43.8 | −4.0 ± 0.4 | 25 (21–32) |
| Trench length (1000 km) | 93.7 | 88.2 | −5.4 ± 1.0 | 77 (66–85) |
| Area of the seven largest plates (%) | 63.9 | 64.2 | +0.3 ± 0.7 | 79 (64–94) |
| Plates of 0.5–5 % | 11.9 | 12.3 | +0.3 ± 0.3 | 8 (1–15) |
| Volcanic arcs (% of globe) | 0.51 | 0.70 | +0.18 ± 0.01 | |
| Land above 2 km (% of land) | 9.4 | 7.7 | −1.7 ± 0.2 | 10.7 |
| New trench (km/Myr) | 403 | 572 | +169 ± 9 | |
| Trench that turned (km/Myr) | 80 | 266 | +186 ± 6 | |
| Both together (km/Myr) | 483 | 838 | +355 ± 12 | ≈ 1,060 (flips and jumps included: unchecked) |
| Starts / reversals per Gyr | 58 / 25 | 179 / 119 | | ≈ 1,000 sites, many short |

`seafloor_age` gives 220.6 Myr (232.8 before; limit 245) and a mean of 62.7. `continent_shape` passes with 1.46 gatherings per Gyr. No limit changed.
The unit test of the start chance expects the new rate.

Finished Standard worlds (8 seeds, engine 0.16.21 against this branch):

| | 400 Myr | 2 Gyr |
|---|---|---|
| Land (%) | 25.4 → 26.2 (+0.8 ± 1.0) | 26.7 → 26.6 (−0.1 ± 0.5) |
| Land above 2 km (% of land) | 10.0 → 6.6 (−3.4 ± 1.9) | 8.7 → 8.3 (−0.4 ± 1.3) |
| Mean height (m) | 885 → 760 (−125 ± 71) | 837 → 872 (+35 ± 53) |
| Highest peak (m) | 6248 → 5700 (−548 ± 380) | 6127 → 6277 (+150 ± 438) |
| Mean temperature (°C) | 14.6 → 14.9 (+0.3 ± 0.6) | 14.4 → 14.5 (+0.1 ± 0.3) |
| Rain on land (mm/yr) | 867 → 922 (+55 ± 78) | 923 → 808 (−115 ± 46) |
| Ice cover (%) | 2.2 → 1.3 (−0.9 ± 1.1) | 2.6 → 2.2 (−0.5 ± 0.7) |

Other planets and mantles, 4 held-back worlds each, 2 Gyr, R28 → now:

| | 99th percentile of floor age (Myr) | Land (%) | Land above 2 km (% of globe) | Core share | Plates, mean | New gatherings per Gyr |
|---|---|---|---|---|---|---|
| 0.3 Earth radii | 175 → 197 (+22 ± 6) | 25.0 → 24.7 | 7.3 → 7.4 | 0.857 → 0.858 | 9.6 → 10.4 | 3.1 → 2.8 |
| 0.5 Earth radii | 212 → 201 (−11 ± 5) | 26.0 → 25.2 | 6.2 → 5.9 | 0.847 → 0.841 | 12.1 → 13.2 | 1.9 → 2.5 |
| 2 Earth radii | 293 → 324 (+31 ± 9) | 23.9 → 22.5 (−1.4 ± 0.1) | 1.9 → 1.3 | 0.633 → 0.613 | 38.7 → 38.9 | 0.1 → 0 |
| Mantle heat 0.5 | 267 → 272 (+5 ± 4) | 19.9 → 20.0 | 0.14 → 0.17 | 0.758 → 0.767 | 31.3 → 32.3 | 0 → 0.5 |
| Mantle heat 2 | 188 → 199 (+12 ± 1) | 27.9 → 26.7 (−1.3 ± 0.3) | 6.6 → 5.5 | 0.757 → 0.734 (−0.023 ± 0.002) | 16.2 → 16.7 | 1.9 → 1.5 |

The limits were set for Earth's settings only. At 2 Earth radii and at heat 0.5 the plate count sits at or near `MAX_PLATES` (40), as it did before; at the cap no
trench starts, so the higher rate cannot help there and the 99th percentile of floor age rises.

**Climate on fresh worlds.** A first scorecard of four worlds showed smaller deserts and a lower aggregate, and the eight worlds above less rain at 2 Gyr. None of it holds on
seeds never used before (quartzite1–24 at 400 Myr, 1–12 at 2 Gyr), engine 0.16.21 → now:

| | 400 Myr, 24 worlds | 2 Gyr, 12 worlds | Earth |
|---|---|---|---|
| Scorecard aggregate | 0.877 → 0.862 (−0.015 ± 0.015) | 0.892 → 0.903 (+0.011 ± 0.027) | |
| Desert (% of land) | 12.3 → 12.3 (+0.0 ± 0.7) | 10.2 → 12.9 (+2.7 ± 1.1) | 17 |
| Rain on land (mm/yr) | 890 → 856 (−35 ± 32) | 902 → 889 (−14 ± 41) | |
| Mean temperature (°C) | 14.7 → 14.7 (−0.1 ± 0.2) | 14.5 → 14.7 (+0.2 ± 0.2) | |
| Continental climates, Köppen D (% of land) | 16.0 → 19.2 (+3.1 ± 2.3) | 22.9 → 17.2 (−5.7 ± 1.6) | 22.3 |
| Share of land at 15–35° (%) | 33.0 → 32.9 (−0.1 ± 1.1) | 29.5 → 31.3 (+1.9 ± 1.5) | |
| Largest landmass (share of land) | 0.57 → 0.63 (+0.06 ± 0.05) | 0.61 → 0.57 (−0.04 ± 0.07) | 0.54 |
| Landmasses | 26 → 24 (−2 ± 2) | 23 → 32 (+9 ± 2) | |
| Mean height of land (m) | 807 → 775 (−31 ± 28) | 880 → 750 (−130 ± 50) | |
| Land above 2 km (% of land) | 7.8 → 6.0 (−1.7 ± 0.6) | 9.9 → 7.3 (−2.6 ± 1.1) | |

The land itself changes: less high ground at both ages, and more separate landmasses at 2 Gyr. The fall in continental climates at 2 Gyr is a snapshot of
one age and was not confirmed: over 8 ages on 10 other worlds (600–2000 Myr) the difference is +0.3 ± 1.6 points.

**Second review of PR #42**, on its own seeds, engine 0.16.22 → this change:

| | Before | Now | Difference |
|---|---|---|---|
| Land above 2 km, 2.5–4 Gyr (% of land, 4 worlds) | 12.2 | 9.0 | −3.2 ± 0.9 |
| Mean height of land 150–500 km inland (m, 10 worlds, 8 ages, Draft) | 737 | 641 | −96 ± 21 |
| 99th percentile of floor age at 0.3 Earth radii (Myr, 4 worlds) | 178 | 202 | +24 ± 8 |
| Core share with 10 % continental crust (4 worlds) | 0.679 | 0.628 | −0.051 ± 0.010 |
| Oldest single cell in a history (Myr, 10 worlds) | 530 | 596 | +66 ± 37 |

**After the review of PR #42** a trench that takes over another one in a merge of plates keeps the later time at which either turned, so the 10 Myr
without turning back survive the merge. The tables here are from before that. On 16 other worlds (gabbro1–16, 2 Gyr) nine histories stay the same bit for bit, and no average moves by
more than two standard errors: 99th percentile of floor age +1.0 ± 1.1 Myr, core share +0.001 ± 0.002, land +0.1 ± 0.1 points of the globe, finished land above 2 km
−0.6 ± 0.6 points of land, new gatherings 1.22 → 1.31 per Gyr (+0.09 ± 0.05; limit 1.6). The default worlds in the golden test are unchanged.

**Trench lengths** are the longest active trench within 10 Myr of its start. "New" are starts that split a plate, starts on a boundary without a
trench and trenches that appear where plates begin to converge. "Turned" are starts that reverse a running trench. An earlier version of this note
called the sum "new trench"; about a third of it is turned trench.

**Relief gate** (terraforge, kepler, alpha, beta, quartzite1–4, 400 Myr): coast 0–100 km 214 → 205 m on average, with one world of eight inside the
250–350 m band before and one now; land above 2 km 7.8 → 7.9 %. The coast was too low before this change.

### 8.7 Why trenches reverse more often
Fresh worlds quartzite1–8, 2 Gyr, after 400 Myr, logged when the start is decided:

| | 0.16.21 | Now |
|---|---|---|
| Reversals per Gyr | 22 | 114 |
| Trenches at a time (pairs of plates, over 336 km) | 36 | 37 |
| Trench length (1000 km), and of that beneath ocean floor | 93, 46 | 87, 48 |
| Length turned (% of all trench length per Myr) | 0.16 | 0.64 |
| Length turned (% of trench length beneath ocean floor per Myr) | 0.33 | 1.17 |
| Age of the floor that founders, median (Myr) | 236 | 230 |
| Age of the floor beneath which it founders, median (Myr) | 21 | 30 |
| Difference, median (10th percentile) (Myr) | 196 (84) | 184 (74) |
| Younger floor more than 0.64 of the older one's age (%) | 8.9 | 10.5 |
| The same, with no arc or continent beside it (%) | 5.7 | 6.4 |
| Continent, arc within 3 cells on the plate that now sinks (%) | 34, 6 | 46, 21 |
| Arc or continent within 2 cells on the plate that sank before (%) | 5 | 7 |

- **Trigger:** old floor on the overriding plate founders beneath much younger floor. The direction rule takes no part: once a trench has a direction, it holds whatever the ages.
  0.64 of the age means plates that differ by less than 20 % in thickness under half-space cooling. The limit set before the runs was half of all reversals.
- **Why five times as many** (ember1–16, reversals per Gyr): 23 before, 52 with the direction corrected, 69 with the weakest neighbor, 73 with several starts per step, 126 with the rate × 4,
  115 in the final version. The first step fits the fault: old floor on the overriding plate used to be eaten by the wrong trench and now stays until it founders.
- **Physical basis:** sinking of old, dense floor at a weak boundary is a proposed cause of subduction (Stern 2004). On Earth, reversals are usually explained differently, by an arc, plateau or
  continent that jams the trench. That is beside only 7 % of the reversals here.
- **Two lengths.** "Length turned" above counts all ocean floor along the turned boundary (543 km/Myr on these worlds), including stretches that slide
  or open. The active trench on it is 254 km/Myr, the measure of §8.6; the two cannot be subtracted from each other.
- **One site turns the whole boundary.** In 16 % of reversals (9 % before) the plate that now sinks is on average the younger one along the boundary.
- **Earth:** no count or rate of Cenozoic reversals was found. The subduction initiation database names at least four in its search summary (Aleutian, New Hebrides–New Britain, Philippine,
  Tonga–Kermadec) and calls itself incomplete. The sources themselves were blocked by the network.

### 8.8 Open
- **Small lakes on a warm planet without an ocean:** `a_warm_planet_without_an_ocean_has_many_small_lakes` met an older fault in lake outlets. Engine 0.16.22 fixes it (PR #41).
- **Reversals** need the jam as their trigger (§8.7).
- **Floor that comes back.** After a reversal, floor that lay hidden beneath the other plate can surface again, because the crust is looked up in the
  state of the last resample. The review of PR #42 measured 3.0 % of the globe per Gyr on pairs that had just turned (0.4 before), while all floor that
  comes back fell from 54 to 25 %. Making the current crust the new reference when a trench turns is planned after the next change.
- **Overlaps of three or more plates** are settled pair by pair, so where three trenches run in a circle the result can depend on the plates' numbers
  (about 0.06 % by the review's count).
- **High ground** fell again (−1.7 points of land). Both plates used to be eaten and shortened. Planned next: shortening that follows the
  trench's own rate, continents that jam a trench and then flip it, and arcs without the double fade below 5 cm/yr.
- **Coasts** still have twice Earth's share of trenches. The jam should take about half of the rest of the gap.
- **Plate sizes.** Without starts inside plates the seven largest would hold 80 %, but the 99th percentile of floor age would rise by 133 Myr. This needs trenches that grow
  from a point, a research task of its own.
- **Large planets** (2 Earth radii) reach 48 plates, above the cap of 40, as they did before, and the 99th percentile of their floor age is 324 Myr (293 before).
- **Reversals at the plate cap** stop with all other starts, although they create no plate.
- **Old floor.** The 99th percentile of floor age is about 220 Myr, not 180. More starts would lower it but make the plates too fast. The oldest single cell of a whole history is far older, about 596 Myr on average (530 before; 10 worlds, 2 Gyr): tiny patches that have escaped sinking so far (floor older than 300 Myr covers under 0.1 % of the globe).

## 9. Second follow-up: mountains and continents at trenches
Branch `feature/r25-continent-jam`, engine 0.16.26. The first follow-up (§8) lost high ground, because fewer coasts have a trench and the crust behind
a trench was shortened by a fixed profile that did not know how fast the plates closed.

### 9.1 What changed
- **Shortening set by the motion of the trench.** The engine already computed how fast the overriding plate shortens (Lallemand et al. 2008). That rate, beyond
  0.5 cm/yr, now goes to a belt 280 to 840 km from the trench, spread by the earlier profile. **The crust takes up only 50 ± 1 % of it** (reviewer's count, 12 worlds): 43 % is
  dropped because cratons and other strong crust take only part of their share, and 11 % runs off the inland end of the belt. These two losses are shares of
  what the cells of the belt are asked for in all, 15 % more than the trench supplies because the outer rings hold more cells, so the three figures do not add up to 100.
- **The belt is as wide on any planet.** It used to be counted in cells, which are a third as wide on a planet of 0.3 Earth radii (§9.7).
- **Motion across the trench.** Speeds used to be the largest over the neighbor directions, so 5 cm/yr of pure slip along a trench added 0.8 cm/yr of
  shortening. They are now taken across the trench, whose direction is averaged over a disc of 4 cells, the smallest that kept the error in the unit test under 0.1 cm/yr.
- **Blocked trenches.** A continent on the sinking plate that reaches an ocean trench blocks it for 4 Myr. Then the floor in front sinks beneath the
  continent, and the whole trench turns if continents hold more than half of it at that moment. The block lasts a whole number of steps: 4 Myr at steps of 0.5, 1 and 2 Myr, 5 at 5 and 10 at 10.
- **One clock per pair of plates.** It starts with the first continent and runs until none is left in the trench. A continent that arrives after the clock has run out neither blocks the trench nor turns it.
  The floor in front of it sinks beneath it at once. In 6 worlds over 1 Gyr, 26 % of arrivals (442 of 1,688) came after that, and in 397 cases a trench ran on unturned although continents came to hold most of it later. A trial that turns a trench whenever continents hold most of it was not clearly better, so the rule stays.
- **Old floor turns a trench only where its plate is on average the older one** along the boundary.
- **Plateaus stop thickening.** A column takes shortening only up to 65 km. The rest passes one cell further inland, up to the end of the 7 cells, and what no
  cell takes is not shortened. Craton takes a tenth of what weak crust takes, of the passed-on part too.

Removing the fade of arc growth below 5 cm/yr was tried and dropped by the rule set beforehand: arcs grew by 105 km³ per km of margin per Myr, against 89 before and 30–90 on Earth.

### 9.2 Sources
All of these were read **only as abstracts, reviews or search summaries**; the network blocked the originals.
- **Jam:** slabs break off or reverse 2.5–4.5 Myr after a collision on average (Gün et al., EGU 2024, search summary). A run with 10 Myr changed little.
- **Plateaus:** buoyancy slows further thickening, and a plateau strains at under half the rate of its surroundings (England & Houseman 1986, abstract). Ranges
  eventually spread sideways instead of upward (Molnar & Lyon-Caen 1988, through a review). In the Andes shortening moved east as potential energy grew (Wdowinski & Bock
  1994, cited by Flesch & Kreemer 2010) and into the Subandean zone after about 20 Ma (McQuarrie et al. 2005).
- **65 km is the engine's own threshold** (`COLLAPSE_KM`), not a published one. It lies within the thickness of real plateaus: Altiplano 60–65 (Husson & Sempere 2003) or
  about 70 km, Puna about 60, Tibet about 70. A full stop at one thickness is a simplification of "under half the rate".

### 9.3 The very high ground, and what it did to the figures
The first version of this change was judged on marble1–32. It met nine of ten criteria and missed the one on landmasses at 400 Myr (28.8 → 33.2, +4.3 ± 2.0). A closer look
also showed a fault the criteria did not cover: shortening went on at the same rate whatever the height of a plateau. Land above 5 km was 1.2 % at 400 Myr and 1.6 % at 2 Gyr
(Earth 0.4), with 47 and 66 cells above 7 km per world (Earth none).

**Part of the gain in high land came from that fault.** On gabbro1–16, 2 Gyr, land above 2 km against the previous engine:

| | With the fault | Corrected |
|---|---|---|
| Finished worlds (points of land) | +4.5 ± 1.0 | +3.9 ± 1.3 |
| Average over the history (points of land) | +3.9 ± 0.5 | +2.9 ± 0.5 |
| Highest point in the history (km) | +1.4 ± 0.2 | +0.1 ± 0.2 |

### 9.4 Verdict
obsidian1–32, never used before, judged once with the criteria written before the runs. Histories of 2 Gyr; finished worlds at 400 Myr (32) and 2 Gyr (24).
"0.16.22" is the engine before §8, "0.16.24" the engine after it with the climate of small oceans corrected. Finished worlds are at Standard quality (163,842 cells, about 56 km apart), and "cells above 7 km" counts cells of that mesh. Histories always run on the Draft mesh (40,962 cells, about 112 km apart).

| Finished worlds, 400 Myr / 2 Gyr | 0.16.22 | 0.16.24 | Now | Limit | |
|---|---|---|---|---|---|
| Land above 2 km (% of land; Earth 10.4) | 7.9 / 8.1 | 6.8 / 7.6 | 10.6 ± 0.5 / 10.3 ± 0.8 (+2.7 ± 0.6 / +2.2 ± 0.7 against 0.16.22) | not below 0.16.22 | met |
| Land above 3 km (% of land; Earth 4.8) | 3.0 / 2.7 | 2.3 / 2.6 | 5.0 ± 0.3 / 4.7 ± 0.4 | 3.4–6.3 | met |
| Land above 5 km (% of land; Earth 0.4) | 0.10 / 0.08 | 0.08 / 0.09 | 0.47 ± 0.06 / 0.42 ± 0.10 | ≤ 0.8 | met |
| **Highest cell, average (km; Earth 5.6)** | 6.1 / 5.9 | 6.1 / 6.0 | **7.01 ± 0.15** / 6.88 ± 0.15 | ≤ 7.0 | **missed at 400 Myr** |
| Cells above 7 km per world (Earth 0) | 0.2 / 0.2 | 0.3 / 0.4 | 4.0 ± 1.5 / 2.8 ± 1.5 | ≤ 5 | met |
| **Landmasses (Earth 41.3)** | 29.7 / 30.8 | 27.8 / 26.8 | 30.8 / **33.8** (+3.0 ± 2.3 / **+7.0 ± 1.9** against 0.16.24) | not above 0.16.24 | **missed at 2 Gyr** |
| Scorecard | 0.899 / 0.889 | 0.883 / 0.883 | 0.906 / 0.899 (+0.007 ± 0.011 / +0.010 ± 0.014 against 0.16.22) | not below 0.16.22 | met |

| Histories, average after 400 Myr | 0.16.22 | 0.16.24 | Now | Limit | |
|---|---|---|---|---|---|
| Coast with a trench (%; Earth 21–32) | 47.8 | 44.6 | 41.2 (−3.4 ± 0.5) | not above 0.16.24 | met |
| Compactness of plate outlines (Earth 0.33) | 0.220 | 0.260 | 0.258 (−0.002 ± 0.002) | not below 0.16.24 | met |
| New gatherings of continents per Gyr | 1.38 | 1.16 | 1.48 ± 0.12 | 0.8–1.6 | met, but see below |
| Worlds whose continents gather again | 31 of 32 | 31 of 32 | 31 of 32 | ≥ half | met |
| Time gathered (%) | 18.0 | 13.8 | 17.9 | 10–50 | met |
| Median plate speed, relative to 0.16.19 | 1.176 | 1.182 | 1.171 ± 0.012 | ≤ 1.20 | met |
| 99th percentile of floor age (Myr) | 222.2 | 220.9 | 220.2 (−2.0 ± 1.8) | ≤ +5 | met |
| Clustering of continents | 0.592 | 0.592 | 0.590 (−0.002 ± 0.008) | ≥ −0.03 | met |
| Core share of continents | 0.799 | 0.800 | 0.789 (−0.010 ± 0.002) | ≥ −0.02 | met |
| Land (% of globe) | 26.1 | 26.1 | 25.7 (−0.4 ± 0.1) | ± 1.0 | met |
| Highest plate count | 36 | 33 | 35 | < 40 | met |

"Not above" and "not below" allow 2 standard errors; Earth is measured on the same meshes. Desert, rain, mean temperature and continental climates do not differ from
0.16.22 by more than 2 standard errors at either age. The criterion that existing tests pass with unchanged limits is not met either (§9.6, §9.10).

**Gatherings depend on how they are counted.** The recorded definition counts all new gatherings and divides by the whole 2 Gyr: 1.48 ± 0.12. Counted only from 400 Myr on, the rate is 1.66 ± 0.14, which would be above the limit of 1.6 (0.16.22: 1.58, 0.16.24: 1.33).

**Highest cell.** Pooled over the dolerite and obsidian seeds the highest cell averages 6.90 ± 0.10 km at 400 Myr (64 worlds) and 6.89 ± 0.10 km at 2 Gyr (48). More than a third of these worlds have a cell above 7 km (24 of 64 and 19 of 48). So the average sits at the limit, not clearly below it. On obsidian alone it is 15 of 32 and 10 of 24 worlds; the highest of all is 9.3 km. The probable cause is the height at which the engine lets thick crust stand: 64 km of crust stands at about 6.5 km, while Tibet, with about 70 km, stands at about 5 km. **This is not proven yet.**

**An earlier commit (9674de7) was judged on dolerite1–32.** On Earth-sized worlds it differs in that merging plates did not yet carry the clocks of blocked trenches, and in the climate of 0.16.24. All criteria on worlds were met except landmasses
at 2 Gyr (28.9 → 34.5); the highest cell was 6.78 ± 0.12 / 6.89 ± 0.12 km and new gatherings 1.25 ± 0.10 per Gyr (1.45 counted from 400 Myr on).

**Landmasses.** The increase is systematic at 2 Gyr:

| Seeds, change against the previous engine | Engine | 400 Myr | 2 Gyr |
|---|---|---|---|
| marble | first version, before plateaus stopped thickening at 65 km; against 0.16.23 before release | +4.3 ± 2.0 (24 worlds) | −1.8 ± 2.4 (16) |
| dolerite | 9674de7, before merging plates kept their blocked trenches; against 0.16.23 | +0.6 ± 2.5 (32) | +5.5 ± 2.4 (24) |
| obsidian | this version; against 0.16.24 | +3.0 ± 2.3 (32) | +7.0 ± 1.9 (24) |
| **These three** | | **+2.5 ± 1.3 (88)** | **+4.3 ± 1.4 (64)** |
| dolerite and obsidian | | +1.8 ± 1.7 (64) | +6.3 ± 1.5 (48) |

A review counted land on the coarser history mesh (Draft), single cells included, averaged over whole histories of 12 other seeds: 72.0 → 85.1 per frame (+13.1 ± 2.8). Its main cause is stretching behind trenches (§9.7). On obsidian about two thirds of the extra ones at 2 Gyr are
islands of 10,000–30,000 km² (+4.5 ± 1.3). The number of landmasses above 1 million km² (+0.1 ± 0.5) and the area of the largest (+4 ± 9 million km²) do not change clearly. The count stays below
Earth's. On marble 63 % of the extra ones at 400 Myr were small and near a trench or on arc or orogen crust, short of the two thirds set beforehand for calling them islands along margins.

### 9.5 Step length
The unit tests show that the new shortening rule alone gives the same plateau at 1 and 5 Myr steps, within 1 %. Whole worlds were compared at commit 9674de7 (§9.4), on
dolerite1–8 over 2 Gyr:

| | 0.16.23 at 2 / 5 / 10 Myr | Now at 2 / 5 / 10 Myr | Change of now from 2 to 10 Myr, less that of 0.16.23 |
|---|---|---|---|
| Starts per Gyr | 164 / 186 / 218 | 157 / 169 / 189 | −22 ± 8 |
| Reversals that follow another within 10 Myr (%) | 2.8 / 6.8 / 12.3 | 1.1 / 2.3 / 2.4 | −8.2 ± 1.6 |
| Retroarc shortening (km³ per km of margin per Myr) | 39 / 39 / 37 | 89 / 83 / 74 | −14 ± 4 |
| Growth at sutures (km³ per km of margin per Myr) | 38 / 37 / 44 | 36 / 40 / 49 | +6.6 ± 2.4 |
| Volcanic arcs (% of globe) | 0.67 / 0.93 / 1.41 | 0.78 / 0.94 / 1.35 | −0.16 ± 0.07 |
| Highest cell of finished worlds (km) | 5.8 / 5.9 / 6.2 | 6.9 / 6.8 / 6.5 | −0.9 ± 0.3 |
| Land above 2 km, average over the history (% of land) | 7.9 / 8.5 / 10.3 | 10.4 / 10.8 / 11.4 | −1.4 ± 0.7 |
| 99th percentile of floor age (Myr) | 220 / 221 / 232 | 222 / 228 / 236 | +2.3 ± 3.0 |
| Core share | 0.806 / 0.794 / 0.785 | 0.792 / 0.782 / 0.772 | −0.000 ± 0.008 |
| Land (% of globe) | 25.7 / 25.3 / 24.7 | 25.4 / 24.5 / 24.0 | −0.3 ± 0.6 |

On these 8 worlds land above 5 km is 0.38, 0.30 and 0.19 % of land at 2, 5 and 10 Myr steps (−0.19 ± 0.07 from 2 to 10 Myr), and land above 2 km is 11.2, 9.9 and 11.3 %
(no clear change). The first of these was not measured for 0.16.23.

At 5 Myr steps only the share of repeated reversals depends on the step differently from 0.16.23 by more than 2 standard errors, and it depends on it less than before. At 10 Myr steps
the starts depend on the step less than before, but retroarc shortening falls by 17 %, which it did not do before. The reviewer found the cause: in 10 Myr plates move several cells between two rounds of shortening, so a column leaves the belt before it has thickened. Splitting motion and shortening
together into shorter steps recovers most of the loss (77 → 91 km³ per km per Myr at 10 Myr steps, against 97 at 2 Myr; tern1–8); splitting only the shortening gives 86. The fix belongs to the change that treats all time steps. The growth of arcs, the oldest floor, the core share
and the land area depend on the step about as they did before.

### 9.6 Tests
Two existing tests changed besides the one that was narrowed:
- `an_advancing_plate_shortens_its_retroarc_at_the_calibrated_rate` had a limit of 65–95 km³ per km of trench per Myr (at 5 cm/yr). It is now
  `…_at_the_rate_of_its_trench` and asks for 0.75–1.25 times what the motion of the trench gives. On the old setup in the old units the new rule gives **376**, far outside the
  old limit. The setup is extreme: floor closes at 6 cm/yr and the plate advances at 6 cm/yr, which asks for 2.85 cm/yr of shortening beyond the 0.5 cm/yr yield where the plates meet head-on. The Andes shorten at about 0.5–1.5 cm/yr. At Andes-like speeds (4.5 and 3.5 cm/yr) the rule asks for 1.23 cm/yr beyond the yield and gives 196 in the old units (227 above a slab of 40 instead of 60 Myr), still above the old limit. The test uses weak crust
  throughout; whole worlds take up about half. The owner approved the replacement.
- `a_continental_margin_keeps_its_trench_where_the_ocean_floor_sinks_the_other_way` has a slightly smaller continent (x > 0.1 instead of x > 0), because a continent that holds
  half of the trench now turns it.

One was narrowed: `rivers_cut_dams_that_emerge_from_an_emptied_lake` lays a dam on each of two neighboring river cells and expects both to be cut. On
the changed world the largest river finds a lower way around its upper dam (58,838 → 8 m³/s there), so nothing cuts that dam. The upper dam is now checked only where a river still flows
over it, by the engine's own river threshold; 13 of 14 are, and at least one must be. The test still fails when dams in an emptied lake are not cut.

### 9.7 Stretching behind trenches
Measuring motion across the trench has a side effect that the first version of this section left out. The old rule took the largest speed over the directions to the neighbors, for the slab
and for the overriding plate, so oblique motion counted as head-on motion and nearly every trench seemed to push. Over 2 Gyr on tern1–6:

| | 0.16.24 | Now | Earth |
|---|---|---|---|
| Trenches whose upper plate stretches by more than 0.5 cm/yr (%) | 6.4 ± 0.1 | 21.1 ± 0.3 | 33.7 (17,400 of 51,600 km) |
| Trenches whose upper plate shortens by more than 0.5 cm/yr (%) | not measured | 46 (2 worlds) | 15.5 |
| Opening behind arcs, average over all trenches (cm/yr) | 0.025 ± 0.001 | 0.155 ± 0.004 | at least 0.31 |
| Continental crust thinned behind arcs (km³ per km of continental margin per Myr) | 5.8 ± 0.2 | 18.4 ± 0.3 | about 20 from the Okinawa Trough alone (rough) |
| Trenches that retreat (%) | 57.0 ± 0.6 | 51.2 ± 0.9 | 62–78 |

- Shares on Earth: Schellart 2024 (Earth-Science Reviews 253), from **one search summary** of the paper; a second search did not show the numbers again. Its threshold for "neutral" is unknown.
- Opening on Earth: the Lau Basin alone makes 1.1 km³ of crust per year (Galley et al. 2024, search summary). At 7 km of crust (assumed) that is 0.16 km² per year, or 0.31 cm/yr spread over all
  trenches. The Mariana Trough (4.3 cm/yr), East Scotia Ridge (6–7), Andaman Sea (1.6–3.8), Manus Basin (up to 9) and others come on top (search summaries).
- The Okinawa figure is our own estimate: 2 cm/yr (published rates run from 1 to 6), and an assumed 25 km of crust, 1,200 km of arc and 30,000 km of continental margins.
- Retreat on Earth: Schellart et al. 2008, abstract.

**So the new stretching is not too much; it lies between the old engine and Earth.** The rule stays. The engine still shortens behind too many trenches and lets too few retreat.

**It is the main cause of the extra landmasses.** On the reviewer's 8 worlds, averaged over the history from 400 Myr on, master has 70.9 landmasses per frame, this branch 83.3, and this branch with the
old stretching rate 74.0. About three quarters of the increase comes from stretching: it tears strips and islands off continental margins, as it does behind Earth's western Pacific trenches.

### 9.8 Small planets
The belt that shortens was counted in cells. On a small planet, plates move as many centimeters per year as on Earth, but the belt was narrower. It is now 280 to 840 km from the trench everywhere. Histories always run on
the same mesh, whatever the quality of the finished world, so mesh quality never mattered. Worlds of Earth's radius are bit-identical with the belt in cells or in kilometers.

A trench whose slab lies partly flat gets the whole width of the belt too. The belts of arcs, collisions, flat slabs and stretching are still counted in cells.

Finished worlds at Draft quality (40,962 cells), 400 Myr, tern3–6, on engine 0.16.25:

| Radius (Earth = 1) | 0.3 | 0.5 | 1 | 2 |
|---|---|---|---|---|
| Highest cell, 0.16.25 (km) | 7.3 ± 0.5 | 6.7 ± 1.1 | 5.7 ± 0.4 | 3.2 ± 0.2 |
| Belt counted in cells (km) | 14.0 ± 1.0 | 11.8 ± 0.4 | the same | not run |
| Belt in kilometers (km) | 18.3 ± 2.3 | 11.9 ± 0.7 | 6.4 ± 0.2 | 3.5 ± 0.3 |
| The same times gravity (km at 1 g) | 5.5 | 6.0 | 6.4 | 7.0 |
| Land above 5 km (% of land), 0.16.25 → now | 2.2 → 12.7 | 0.5 → 5.3 | 0.1 → 0.2 | 0 → 0 |
| Retroarc growth (km³ per km of margin per Myr), 0.16.25 → now | 5 → 56 | 11 → 78 | 33 → 82 | 50 → 69 |

**The high peaks have two causes.** Weak gravity is the larger one: a plateau of a given strength stands higher in proportion to 1/g, and gravity grows with the radius here. With 1 g on a planet of 0.3 radii the
highest cell is 5.7 ± 0.5 km. The belt in kilometers itself raised the peaks at 0.3 radii further, from 14.0 to 18.3 km (14.7 to 19.0 before R9), because more of the shortening finds crust that can take it. With 4 worlds per
column these differences are rough. Before, small planets had few high peaks because the fixed profile gave them almost no shortening.

Weak gravity does the same as a small radius: at 3 m/s² the highest cell rises from 14.1 to 17.3 km (2 seeds, average over 400–800 Myr on the history mesh).

### 9.9 Together with R9
The results in §9.4 were measured on engine 0.16.24. R9 (engine 0.16.25) then made the mantle swells smaller. Both were measured together on 16 seeds not used before (schorl1–16), judged once against limits
written before the run. The fix for partly flat slabs (§9.8) came after this run started; it leaves worlds of Earth's radius bit-identical (3 histories of 2 Gyr and the golden hashes).

| 400 Myr / 2 Gyr where two values are given | 0.16.25 | Merged | Limit | |
|---|---|---|---|---|
| Height change of quiet land (m per 50 Myr) | 98 ± 3 | 109 ± 4 | ≤ 135 | met |
| Mean land height (m; Earth 797) | 767 / 769 | 830 ± 41 / 850 ± 36 | at most 50 m further from Earth | met (18 / 40 m further) |
| Land above 1 km (% of land; Earth 25.5) | 26.8 / 25.3 | 26.9 ± 2.6 / 26.7 ± 1.9 | not further from Earth | met |
| Land above 2 km (% of land; Earth 10.4) | 5.8 / 6.5 | 9.1 ± 1.1 / 10.1 ± 0.8 (+3.3 ± 1.0 / +3.6 ± 0.8) | not below 0.16.25 | met |
| Land above 3 km (% of land; Earth 4.8) | 1.9 / 2.3 | 4.6 ± 0.7 / 4.8 ± 0.5 | 3.4–6.3 | met |
| Land above 5 km (% of land; Earth 0.4) | 0.04 / 0.05 | 0.32 ± 0.07 / 0.38 ± 0.10 | ≤ 0.8 | met |
| Highest cell, average (km; Earth 5.6) | 5.8 / 5.9 | 6.58 ± 0.14 / 6.71 ± 0.17 | ≤ 7.0 | met |
| Cells above 7 km per world (Earth 0) | 0 / 0 | 0.1 ± 0.1 / 1.3 ± 0.8 | ≤ 5 | met |
| **Landmasses (Earth 42.7)** | 23.1 / 27.8 | **34.8 / 35.9** (+11.7 ± 3.2 / +8.2 ± 2.8) | not above 0.16.25 | **missed at both** |
| Scorecard | 0.837 / 0.880 | 0.874 / 0.913 (+0.037 ± 0.026 / +0.033 ± 0.010) | not below 0.16.25 | met |
| Coast with a trench (%; Earth 21–32) | 44.2 | 41.9 (−2.3 ± 0.6) | not above 0.16.25 | met |
| **Compactness of plate outlines (Earth 0.33)** | 0.263 | **0.256** (−0.0066 ± 0.0033) | not below 0.16.25 | **missed, just** (2.01 standard errors) |
| New gatherings per Gyr, all / from 400 Myr on | 1.47 / 1.56 | 1.22 ± 0.14 / 1.29 ± 0.19 | 0.8–1.6 | met |
| Time gathered (%) | 17 | 14 | 10–50 | met |
| Worlds whose continents gather again | 16 of 16 | 16 of 16 | ≥ half | met |
| **Median plate speed, relative to 0.16.19** | 1.218 ± 0.025 | **1.228 ± 0.025** (+0.010 ± 0.025) | ≤ 1.20 | **missed, as on 0.16.25** |
| 99th percentile of floor age (Myr) | 221.5 | 217.4 (−4.1 ± 2.2) | ≤ +5 | met |
| Clustering / core share of continents | 0.590 / 0.798 | 0.575 / 0.786 (−0.014 ± 0.010 / −0.012 ± 0.004) | ≥ −0.03 / ≥ −0.02 | met |
| Land, average after 400 Myr (% of globe) | 25.8 | 25.4 (−0.5 ± 0.2) | ± 1.0 | met |
| Highest plate count | 35 | 35 | < 40 | met |

- **High land makes up for R9.** R9 costs about 1.0 point of land above 2 km. The gain here is larger by 2.3 ± 1.0 points at 400 Myr and 2.6 ± 0.8 at 2 Gyr.
- **The highest cell** is clearly below 7.0 km at 400 Myr (3.0 standard errors) but not clearly at 2 Gyr (1.8). One of 16 worlds has a cell above 7 km at 400 Myr and 4 of 16 at 2 Gyr; the highest is 8.5 km. These are other seeds than before, so how much of the drop comes from R9 was not measured.
- **Speed** was above the limit before this change, on these seeds: the change itself adds nothing measurable.

### 9.10 Open
- **Peaks** are 1.0–1.2 km higher than Earth's on the same mesh (1.3–1.5 before R9). The probable cause is the height at which the engine lets thick crust stand: 64 km of crust stands at about 6.5 km, while Tibet, with about 70 km, stands at about 5 km. **This is not proven yet.** The change is planned right after #43, together with the gravity change (crust counted in true kilometers).
- **Cool planets lose land.** At a mantle heat of 0.5, land falls from 25.2 to 23.3 % of the globe at 400–800 Myr (−1.85 ± 0.26 points, 8 seeds) and from 20.7 to 18.3 % at 1–2 Gyr (−2.43 ± 0.08, 4 seeds). The cause is stretching behind trenches, which acts on 32 % of trenches there (14 % on 0.16.25). Not fixed yet.
- **Long histories.** Over 4 Gyr (4 seeds, average of 2.6–4 Gyr) land is 1.0 ± 0.4 points of the globe lower than on 0.16.25 and the core share of continents 0.021 ± 0.006 lower. Both are at their limits (1.0 and 0.02).
- **Coasts** still have more trenches than Earth's.
- **Landmasses**, §9.4, §9.7 and §9.9.
- **Compactness and speed** miss their limits with R9, compactness only just (§9.9).
- **Lakes with the smallest ocean:** `the_smallest_ocean_stays_a_sea_and_does_not_flood_the_land` finds 1.47 % of the planet under lakes (0.95 % on 0.16.25; before R9 1.19 %, against 0.94 % on 0.16.24); the owner raised its limit from 1 to 2 %. `a_planet_without_an_ocean_is_not_flooded_at_normal_sunlight` is new, with the same limit: 1.02 % at 60 Myr and 1.40 % at 200 Myr.
- **Floor that comes back** after a reversal (§8.8) is next.
