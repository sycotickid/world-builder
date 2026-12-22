# R28: re-gathering of dispersed continents (`feature/r28-continent-regathering`)

Owner-approved follow-up 3 of 4 to R24 (§6, §10 and §11 of `r24-ridge-production.md`). Branched
from master at engine 0.16.6 and rebased onto 0.16.7 (R10, plate speed limits and √age slab
pull); branch tag `0.16.7-r28`. The "before" and "after" numbers in §4 are both on 0.16.7. The
variant search in §3.2 ran on 0.16.6 and on 0.16.7, as marked.

## 1. Problem

After a supercontinent breaks up, the continents rarely gather again. On master, 8 seeds over
3 Gyr assemble about 1.0–1.1 times per Gyr per seed (Earth ≈ 1.5–1.7), and they spend a share of
about 0.12–0.15 of the time assembled (Earth ≈ 0.25–0.4). Nothing in the model gathers
continents. Plates move by slab pull, ridge push, collision resistance and trench suction. On
top of that, each plate gets an independent random mantle drive, and after a breakup the
dispersal flow of R24 §10 carries continents away from the old supercontinent. That flow fades
over ≈ 100 Myr once the supercontinent is gone. Any later assembly is then a chance meeting of
random walks.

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
subduction-initiation work (PR #21), which this PR does not duplicate.

## 3. Change (`tectonics/sim.rs`)

### 3.1 Model

1. **Slab record** (`SlabRecord`, `SimState::slabs`). Every step, each subducting boundary cell
   adds its subduction flux at its place in the mantle frame (the mesh is fixed in the mantle).
   The flux is the trench-normal convergence × boundary length × slab buoyancy (`slab_weight`,
   ∝ √age, saturating at 80 Myr; R10). The record decays with an e-folding time of
   `SLAB_SINKING_MYR` = 300 Myr, as slabs sink to the core–mantle boundary and pile up there.
   Only the degree-0, degree-1 and degree-2 moments are kept: 10 numbers.
2. **Large-scale flow** (`SlabRecord::flow`). The surface flow is toward the downwellings. It is
   the tangential projection of `(dipole + second_moment · x) / mass`, the gradient of the
   record's degree-1 and degree-2 parts. Dividing by the total means only the clustering of the
   slabs sets the speed:
   - a lone slab pulls at `sin θ (1 + cos θ)`;
   - a ring of slabs pulls the surface onto the ring;
   - slabs spread evenly pull nowhere (unit test
     `mantle_flow_converges_on_the_recorded_slabs`).
   
   Degree 2 is weighted at half of degree 1, the largest weight at which a lone slab attracts
   from every point of the sphere.
3. **Basal traction.** Each plate takes the torque of that flow summed over its cells, weighted
   by area and by keel coupling (`1 + KEEL_DRAG`, 2.5× under continents, the keel factor
   already used for drag). The torque is scaled by `MANTLE_FLOW_CM_PER_YR` = 10 cm/yr and goes
   into the force balance, so it is divided by the plate's drag like every other force. A small
   plate follows the flow beneath it; a plate spanning the flow averages it out. Trench
   resistance slows the response, as it does for slab pull.
4. **Start of the timeline.** On the first step the record holds the first trenches' flux for
   one sinking time, spread evenly (`SlabRecord::well_mixed`). The timeline's earlier slab
   history has no preferred pattern, so the flow builds up as real trenches accumulate. Without
   this, the first step's trenches set the whole pattern: on alpha the dipole held its starting
   supercontinent together for 800 Myr.

The random mantle drive and R24's dispersal flow are unchanged (see §3.2 for why the drive
stays). Sizes: 10 cm/yr is the speed 90° from a lone slab. The slabs the model records are
spread around the globe, and the normalized flow under continents reads 0.05–0.5 (dipole 0.05–
0.35 while dispersed). That gives ≈ 0.5–3 cm/yr of basal flow, Earth's range for basal flow
under the plates.

### 3.2 Variants (8 seeds × 3 Gyr, `supercontinent_cycle`)

`drive` scales the random walk and redraws of the per-plate mantle drive; `τ` is the slab
sinking time and `V` the flow speed for a lone slab. Rows before "well mixed" start the record
empty.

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

- **The flow gathers continents.** With the random drive at 0.3, the flow lifts assemblies
  from 0.50 to 1.21 per Gyr and the share from 0.06 to 0.14. Without it, the random drive was
  the only thing that brought continents together.
- **The random drive stays.** Cutting it with the flow on (R26 §5.1) bought cadence only at
  V = 10. It also slowed the plates: at drive 0.5 the median plate speed fell from 2.85 to
  2.33 cm/yr and the mean seafloor age rose from 67 to 81 Myr (`ridge_diag`, 8 seeds, 0.16.6;
  Earth ≈ 4 cm/yr and 64 Myr). At drive 0.7 it was 2.60 cm/yr and 80 Myr. The coherent flow
  is added to the force balance; it does not replace the random drive.
- **Strength.** Below ≈ 8 cm/yr the effect sits within noise. At 12–14 cm/yr the cadence
  reaches Earth's, but the flow also holds starting supercontinents together for 440–1220 Myr
  (owner's target: initial breakups 100–250 Myr). At 10 cm/yr every starting supercontinent
  breaks up within 100–350 Myr (alpha 170, kepler 100, beta 350, gamma 200, zeta 120).
- Single 8-seed runs are noisy. The same settings on 0.16.6 gave a share of 0.237 and on 0.16.7
  0.180.

## 4. Results (0.16.7 master → 0.16.7-r28)

### 4.1 Supercontinent cadence (`supercontinent_cycle`, 8 seeds × 3 Gyr)

| | before | after | Earth / owner |
|---|---|---|---|
| Assemblies per Gyr per seed | 1.00 (24) | **1.42** (34) | ≈ 1.5–1.7 |
| Mean tenure | 120 Myr (max 590) | 128 Myr (max 560) | 100–250 Myr |
| Mean spacing | 544 Myr | 652 Myr | ≈ 600–650 Myr |
| Minimum spacing | 170 Myr | 120 Myr | – |
| Share of time assembled | 0.120 | **0.180** | ≈ 0.25–0.4 |
| Initial tenure α / κ / β / γ / ζ | 190 / 240 / 190 / 270 / 120 | 170 / 100 / 350 / 200 / 120 | 100–250 Myr |
| Dispersed fatness, min | 0.301 | 0.327 | – |

Per-seed share before → after:
- terraforge 0.03 → 0.05;
- alpha 0.06 → 0.15;
- kepler 0.12 → 0.42;
- beta 0.29 → 0.15;
- gamma 0.21 → 0.34;
- delta 0.14 → 0.09;
- omega 0.07 → 0.08;
- zeta 0.04 → 0.17.

Assemblies rise on five seeds out of eight (terraforge, alpha, kepler, omega, zeta) and fall on beta, gamma and delta.

### 4.2 Plate speeds, ocean floor and flat slabs (`ridge_diag <seed> 3000 250`, 8-seed means of 12 samples)

| | before | after | Earth |
|---|---|---|---|
| Median plate speed | 2.87 cm/yr | 3.16 cm/yr | ≈ 4 |
| New floor (young C₀) | 3.30 km²/yr | 3.24 km²/yr | ≈ 3 |
| Mean seafloor age | 62.1 Myr | 65.3 Myr | 64 |
| p99 seafloor age | 349 Myr | 351 Myr | 180 |
| Flat-slab share of ocean–continent margins (1–3 Gyr) | 10.0 % | 10.1 % | ≈ 10 % |

### 4.3 R7 scorecard (Standard; terraforge / alpha / kepler / beta)

| | 400 Myr before | 400 Myr after | 2000 Myr before | 2000 Myr after |
|---|---|---|---|---|
| Aggregate | 0.904 / 0.869 / 0.696 / 0.894 (mean 0.841) | 0.877 / 0.919 / 0.835 / 0.894 (mean 0.881) | 0.856 / 0.885 / 0.738 / 0.903 (mean 0.846) | 0.846 / 0.868 / 0.819 / 0.766 (mean 0.825) |
| Hard failures | 0 | 0 | 0 | 0 |
| Land (%) | 28.5 / 28.9 / 19.9 / 27.7 | 28.2 / 28.2 / 25.5 / 28.5 | 26.6 / 27.3 / 24.6 / 26.3 | 28.0 / 27.0 / 25.8 / 24.4 |
| Land ≥ 2 km (%) | 7.1 / 14.0 / 6.1 / 8.7 | 7.4 / 5.0 / 7.4 / 10.0 | 11.6 / 12.6 / 8.6 / 10.2 | 8.4 / 11.5 / 13.0 / 9.2 |
| Mean seafloor age, history (Myr) | 52.3 / 52.1 / 53.2 / 54.7 | 62.8 / 53.4 / 62.8 / 66.6 | 60.5 / 60.1 / 67.0 / 58.8 | 68.8 / 62.1 / 62.8 / 67.7 |
| p99 seafloor age, history (Myr) | 281 / 237 / 240 / 238 | 271 / 201 / 253 / 289 | 347 / 305 / 420 / 300 | 333 / 313 / 329 / 376 |
| Production (km²/yr) | 3.39 / 3.24 / 3.46 / 3.07 | 3.17 / 2.98 / 2.93 / 2.83 | 3.24 / 3.19 / 3.21 / 3.32 | 3.02 / 3.13 / 3.20 / 3.39 |
| Median plate speed (cm/yr) | 3.57 / 3.77 / 3.43 / 3.54 | 3.24 / 3.62 / 3.56 / 3.08 | 3.07 / 3.10 / 2.94 / 3.09 | 2.75 / 2.97 / 3.16 / 2.74 |

Kepler's land at 400 Myr rises from 19.9 to 25.5 % (fail edge 17.1 %). Beta at 2000 Myr
drops from 0.903 to 0.766; the scorecard does not say which history difference causes it.
Single seeds swing this much between variants, so the 4-seed means are the better guide.

### 4.4 Relief gate (`PREVIEW_TERRAIN_ONLY=1`, first `[profile]` line)

Coast 0–100 km (m) / land ≥ 2000 m (%) / synthesized peak (km):

| Seed | before | after |
|---|---|---|
| terraforge | 253 / 8.9 / 7.16 | 275 / 8.5 / 8.35 |
| alpha | **372** / **15.3** / **9.71** | **236** / 5.8 / 7.69 |
| kepler | **216** / 8.4 / 7.32 | 250 / 8.3 / 7.47 |
| beta | 302 / 10.3 / 7.70 | 300 / 11.2 / 8.40 |
| gamma | 300 / 14.6 / 8.04 | 333 / 13.1 / 8.05 |
| delta | 265 / 9.1 / 7.09 | 311 / 16.8 / 9.92 |
| omega | 287 / 10.8 / 8.00 | 285 / 12.9 / 9.93 |
| zeta | 360 / 10.8 / 7.65 | 349 / 8.1 / 7.01 |
| 8-seed mean coast | 294 | 292 |

- On the four gate seeds, before: alpha misses on coast (high), land ≥ 2000 m and peak, and
  kepler misses on coast (low).
- After, only alpha misses, on coast (236 m, low). Land ≥ 2000 m and peaks pass on all four,
  and the interior stands above the coast on every seed.
- Delta and omega, which are not gate seeds, now reach 9.9 km peaks.

## 5. Open

- **Strength of the flow (owner decision).** 10 cm/yr nearly reaches Earth's assembly rate
  (1.42 per Gyr) and keeps initial breakups at 100–350 Myr, but the share assembled is 0.18,
  short of Earth's 0.25–0.4. 12 cm/yr gives Earth's cadence on both bases (1.71–1.75 per Gyr,
  share 0.32–0.33), at the cost of starting supercontinents lasting up to 440–990 Myr. A
  middle path may come from the introversion side: once R25 lets old interior-ocean floor
  subduct, interior oceans can close without a stronger flow.
- **Dispersed continents carry trenches all round.** The model's dispersed continents read
  girdle shares of 0.3–0.75, and the slab record's dipole falls to 0.05–0.2 while they are
  dispersed: subduction is spread over the globe instead of concentrating in one exterior
  ring, as the circum-Pacific does today. With more passive margins (R25, the slab-anchor
  question in R27 §5), the slab pattern, and the flow it drives, would become sharper.
- **The random drive.** It still supplies much of the plates' speed (the model is ≈ 25 %
  slower than Earth). Replacing it with coherent flow costs speed unless something else drives
  the plates harder. Revisit after the relief calibration at slower plate speeds (R26 §5).
- **One field for the flow.** R24's dispersal flow (the upwelling under the last
  supercontinent) and this slab flow are separate terms. A single convection field with the
  upwelling as a source and the slab record as sinks would be cleaner. It was not done here so
  as to keep R24's calibrated breakups.
- **Peaks on delta and omega** reach 9.9 km (gate band 6–9 km; neither is a gate seed).
- **p99 seafloor age** stays ≈ 350 Myr (the R24 follow-up).

## 6. Commands

```
cargo run -p terraforge-worldcore --release --example supercontinent_cycle            # 8 seeds × 3 Gyr
CYCLE_TRACE=1 cargo run -p terraforge-worldcore --release --example supercontinent_cycle -- alpha 900 30  # prints slab dipole and flow under the continents
cargo run -p terraforge-worldcore --release --example ridge_diag -- <seed> 3000 250
cargo run -p terraforge-worldcore --release --example scorecard -- terraforge,alpha,kepler,beta standard 400 out.md
PREVIEW_TERRAIN_ONLY=1 cargo run -p terraforge-worldcore --release --example preview -- out/<seed> <seed> standard
```
