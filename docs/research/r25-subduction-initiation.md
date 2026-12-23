# R25: age-dependent subduction initiation and the oldest ocean floor

Status: implemented on `feature/r25-subduction-initiation` (PR #21), engine 0.16.15, SPEC v0.4.27.
The first version was measured on engines 0.16.2–0.16.6; this note describes the version rebased
onto R10, R27, R11, R12 and R30.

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
| Fracture-zone initiation | ≈ 100–150 km of forced convergence across a fracture zone with an age contrast turns it into a self-sustaining trench | Hall et al. 2003, *EPSL* 212:15, [doi:10.1016/S0012-821X(03)00242-5](https://doi.org/10.1016/S0012-821X(03)00242-5) |
| Frequency | about half of today's subduction zones started in the Cenozoic; initiation is a routine part of plate tectonics | Gurnis, Hall & Lavier 2004, *G³* 5:Q07001, [doi:10.1029/2003GC000681](https://doi.org/10.1029/2003GC000681) |
| Passive margins | spontaneous initiation at a passive margin needs old, dense oceanic lithosphere and a weak margin; it takes millions of years once conditions hold | Nikolaeva, Gerya & Marques 2010, *JGR* 115:B03406, [doi:10.1029/2009JB006549](https://doi.org/10.1029/2009JB006549) |
| Margin strength | intact passive margins resist failure; sediment loading and weakening are needed, so young margins do not fail | Cloetingh, Wortel & Vlaar 1989, *PAGEOPH* 129:7; Mueller & Phillips 1991, *JGR* 96:651, [doi:10.1029/90JB02237](https://doi.org/10.1029/90JB02237) |
| Trench propagation | trenches extend along strike into old basins (subduction invasion of the Atlantic: Gibraltar, Lesser Antilles, Scotia) | Duarte et al. 2013, *Geology* 41:839, [doi:10.1130/G34100.1](https://doi.org/10.1130/G34100.1) |
| Distribution shape | the triangle needs subduction at every age; consumption that is independent of age per unit area gives an exponential | Coltice et al. 2012, *Science* 336:335, [doi:10.1126/science.1219120](https://doi.org/10.1126/science.1219120) |
| Arc additions | 30–90 km³ per km of arc per Myr across convergence rates of 2–10 cm/yr | Scholl & von Huene 2009; Jicha & Jagoutz 2015 |
| New arcs | forearc spreading and boninites for ≈ 5–7 Myr before a normal arc at Izu–Bonin–Mariana | Stern 2004 |

## 3. What changed (`tectonics/sim.rs`)
- **Sites and rate.** A site is ocean floor older than 100 Myr, not already at a convergent
  boundary, next to its own plate's continent or to floor at least 30 Myr younger. Trenches start
  with probability 1 − exp(−0.0007 · Σ length₁₀₀₀ km · (age − 100) / 100 · Δt · mantleHeat), so
  the start rate does not depend on the time step. No age is capped or reset.
- **The whole plate sinks.** The plate splits along the trench line. Everything behind it
  becomes the sinking plate, and each continent stays whole on the side that holds most of it.
  Where the younger floor is on another plate already, nothing is split.
- **A gentle start.** A 1.5 cm/yr push starts the convergence and fades (Hall et al. 2003).
- **Slabs have a length.** `SimState::subduction_zones` records the slab length per plate pair.
  Slab pull grows with it up to 760 km (660 km depth). The arc starts at 150 km and is mature at
  400 km. Plates split off keep their parent's slabs; a trench idle for 10 Myr loses its slab.
- **Continental arcs** add 60 km³/km/Myr at 5 cm/yr, with the square root of convergence.
  Retroarc shortening is 1.55 times stronger, which takes over the shortening the arc rate held.

## 4. Overlap with later work
| Part of the first version | Now | Why |
|---|---|---|
| 3–6 cm/yr push on the new plate | 1.5 cm/yr | R10's slab pull drives the plate; the old push added the same force twice |
| Only old floor within 0.3–0.6 rad breaks away | the whole plate behind the trench | §5.1 |
| Start rate 0.002 | 0.0007 | recalibrated on R10's plate speeds (§6) |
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
- Capture of slabless plates by a neighbor (Kula, Phoenix): almost no plate lacks a slab.
- Restarting a continent's rifting clock when it joins a sinking plate: better shape numbers
  (core 0.727 against 0.715), but a continent that sheds ocean floor keeps its clock on master.

## 6. Results
Standard, 3 Gyr, means over 400–3000 Myr, same 36 seeds before (engine 0.16.14) and after; ± is
the standard error of the paired difference. Trench length and subduction flux are sums over
boundary cells, so use them for comparison, not as absolute values.

| Quantity | Before | After | Difference | Earth |
|---|---|---|---|---|
| 99th-percentile seafloor age (Myr) | 342 | 219 | −123 ± 6 | 150–180 |
| Mean seafloor age (Myr) | 60.9 | 46.4 | −14.5 ± 0.5 | 64 |
| Assemblies per Gyr per seed | 0.96 | 0.98 | +0.02 ± 0.14 | 1.0–1.7 |
| Share of time assembled | 0.124 | 0.146 | +0.022 ± 0.020 | 0.25–0.4 |
| First breakup (Myr, 22 seeds that start assembled) | 180 | 173 | | |
| Core share | 0.735 | 0.720 | −0.016 ± 0.003 | |
| Thin share | 0.0379 | 0.0403 | +0.0023 ± 0.0004 | |
| Land share (%) | 25.4 | 23.8 | −1.6 ± 0.2 | 29 |
| Trench length (1000 km) | 127 | 147 | +21 ± 1 | |
| Subduction flux (km²/yr) | 7.6 | 9.1 | +1.5 ± 0.1 | |
| Plates | 13.3 | 19.3 | +6.1 ± 0.2 | |
| Sea-level swing (m) | 298 | 302 | +4 ± 12 | |

The start rate was compared at 0.0005, 0.0007 and 0.001 (99th percentile 240, 217 and 206 Myr on
the 8 test seeds). 0.0007 is the lowest that stays within 150–220 Myr. The arc and retroarc rates
come from the Earth values above. The 36 seeds were used in these comparisons, so they are not an
independent check.

First breakup on 48 further seeds (brk1–brk48, 29 of which start assembled): 182 → 180 Myr.

Relief gate (400 Myr) and R7 aggregate, before → after:

| Seed | Coast 0–100 km (m) | Land ≥ 2000 m (%) | Peak (km) | R7, 400 Myr | R7, 2000 Myr |
|---|---|---|---|---|---|
| terraforge | 194 → 189 | 6.7 → 3.6 | 7.12 → 6.76 | 0.919 → 0.819 | 0.851 → 0.904 |
| alpha | 234 → 193 | 8.8 → 7.1 | 8.53 → 7.33 | 0.963 → 0.865 | 0.844 → 0.905 |
| kepler | 226 → 189 | 9.4 → 8.0 | 7.08 → 7.26 | 0.707 → 0.883 | 0.884 → 0.821 |
| beta | 301 → 201 | 8.9 → 10.0 | 8.34 → 7.53 | 0.877 → 0.816 | 0.902 → 0.850 |
| mean | 239 → 193 | 8.5 → 7.2 | 7.77 → 7.22 | 0.867 → 0.846 | 0.870 → 0.870 |

`continent_shape` passes with its bounds unchanged.

## 7. Open
- **Mean seafloor age is now short of Earth's** (46 against 64 Myr). On master it matched only
  because very old floor balanced too much young floor. Production is too high: more, smaller
  plates subduct floor of every age.
- Supercontinents are still assembled for too little of the time; R28 addresses gathering.
- Land share and relief are lower because continental arcs grow at Earth's rate.
