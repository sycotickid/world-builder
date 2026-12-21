# R27: trench rollback and back-arc basins (`feature/r27-trench-rollback`)

Owner-approved follow-up T7 to R25 (research note §9.3–10 on `feature/r25-subduction-initiation`).
Branched from master at engine 0.16.3 (R23, R24 + R8, R26) and rebased onto 0.16.4 (R14,
rivers-first detail tiles, which does not touch tectonics), then onto 0.16.5 (R13 carbon cycle) and
released as engine 0.16.6. The measurements in §4 compare master 0.16.3 with this branch on
0.16.3.

## 1. Problem

The model had no process that makes a margin stand high where the overriding plate advances on
the trench (the Andes) and low or extending where the trench retreats from it (Mariana, Tonga,
the Aegean, the Tyrrhenian, the Japan Sea). R23's retroarc shortening switched on with the
overriding plate's absolute trenchward speed and R23's flat slabs did the same, so each change to
plate speeds (R24, R26, R25) moved coastal relief and the flat-slab share with it: the flat share
fell from R23's 11.5 % to 6.3 % once R26 slowed the plates, and R25 left the preview coast below
the relief band. Trenches were pinned to the overriding plate's edge, no back-arc ever extended,
and no back-arc basin ever opened.

## 2. Earth references

| Topic | Finding | Source |
|---|---|---|
| Neutral trench motion | Trenches whose upper plate neither shortens nor extends move at Vt = 0.5 Vsub − 2.3 cm/yr (HS3, positive toward the upper plate): fast subducting plates drive their trenches forward, slab pull rolls slow ones back. Deformation appears where plate motions depart from this balance | Lallemand, Heuret, Faccenna & Funiciello 2008, *Tectonics* 27:TC3014, [doi:10.1029/2007TC002212](https://doi.org/10.1029/2007TC002212) |
| Back-arc deformation | Back-arc strain follows the upper plate's absolute motion: extension where it moves away from the trench, shortening where it advances on it | Heuret & Lallemand 2005, *PEPI* 149:31, [doi:10.1016/j.pepi.2004.08.022](https://doi.org/10.1016/j.pepi.2004.08.022); Lallemand, Heuret & Boutelier 2005, *G³* 6:Q09006, [doi:10.1029/2005GC000917](https://doi.org/10.1029/2005GC000917) |
| Share of trenches retreating | Retreat dominates in every reference frame: 62–78 % of 244 trench segments retreat across eight frames (≈ 75 % in the Indo-Atlantic hotspot frame); mean retreat ≈ 1–2 cm/yr. In HS3, with its large net rotation, about half advance | Schellart, Stegman & Freeman 2008, *Earth-Sci. Rev.* 88:118, [doi:10.1016/j.earscirev.2008.01.005](https://doi.org/10.1016/j.earscirev.2008.01.005) |
| Andes | Andean shortening (≈ 0.5–1.5 cm/yr) grew where South America advanced on a trench whose wide, old slab barely migrates | Schellart 2008, *GSA Bull.* 120:1441, [doi:10.1130/B26360.1](https://doi.org/10.1130/B26360.1); Oncken et al. 2006, [doi:10.1007/978-3-540-48684-8_1](https://doi.org/10.1007/978-3-540-48684-8_1) |
| Back-arc basins | Back-arc spreading opens behind retreating trenches with old slabs and an upper plate moving away from the trench (Mariana Trough, Lau, Okinawa, East Scotia, Tyrrhenian, Japan Sea); about a dozen are active now | Sdrolias & Müller 2006, *G³* 7:Q04016, [doi:10.1029/2005GC001090](https://doi.org/10.1029/2005GC001090) |
| Trench suction | The pull of a rolling-back slab on its upper plate | Forsyth & Uyeda 1975, *GJRAS* 43:163, [doi:10.1111/j.1365-246X.1975.tb00631.x](https://doi.org/10.1111/j.1365-246X.1975.tb00631.x); Elsasser 1971 |
| Margin push-back | The growing Andes slowed Nazca–South America convergence | Iaffaldano, Bunge & Dixon 2006, *Geology* 34:893, [doi:10.1130/G22479.1](https://doi.org/10.1130/G22479.1) |
| Flat slabs | Need a buoyant slab and an upper plate driven over it; they sit under the most strongly shortened Andean segments and under ≈ 10 % of ocean–continent margins | van Hunen et al. 2002, *Tectonophysics* 352:317; Ramos & Folguera 2009, *GSL Spec. Publ.* 327:31, [doi:10.1144/SP327.3](https://doi.org/10.1144/SP327.3); Gutscher et al. 2000, *Tectonics* 19:814 |

The model's mantle frame has a net rotation of 0.02–0.22 °/Myr (kepler and terraforge, 0–400 Myr),
between the no-net-rotation frame and HS3 (≈ 0.44 °/Myr) and close to the Indo-Atlantic hotspot
frames, so the Earth target for the retreating share is ≈ 60–75 %.

## 3. Changes (`tectonics/sim.rs`)

All speeds in cm/yr, trench-normal, positive toward the overriding plate.

1. **Trench kinematics** (`SimState::trench_kinematics`, `TrenchMotion::of`). At every
   non-collisional convergent cell on the overriding side, from the subducting plate's speed
   toward the trench `v_sub`, the overriding plate's speed toward it `v_up` and the youngest slab
   age at the trench:
   - rollback `r = 2.3 · √(min(age, 50) / 50)`: slab pull grows with plate thickness (∝ √age), so
     young slabs roll back less; 2.3 cm/yr is Lallemand et al.'s constant;
   - neutral trench velocity `t* = 0.5 · v_sub − r`;
   - the trench takes up half of the overriding plate's departure from `t*`
     (`TRENCH_UPPER_PLATE_COUPLING`): `t = t* + ½(−v_up − t*)`;
   - the other half deforms the overriding plate: shortening `S = ½(t* + v_up)`, extension where
     `S < 0`.
   Half is the simplest split consistent with Heuret & Lallemand's correlation of back-arc strain
   with upper-plate motion; it is a model choice.
2. **Retroarc shortening** follows `S` (full at 1.5 cm/yr, `RETROARC_SHORTENING_CM`) instead of
   the overriding plate's absolute speed (full at 3 cm/yr). The thickening profile and its
   convergence scaling are R23's.
3. **Flat slabs** need `S` (full at 2 cm/yr, `FLAT_SLAB_SHORTENING_CM`) instead of the absolute
   speed: a buoyant slab flattens where the upper plate is driven over the trench faster than the
   trench rolls back.
4. **Back-arc extension** (`SimState::extend_back_arcs`). Where `−S` exceeds 0.5 cm/yr
   (`BACKARC_YIELD_CM`; slower departures are the neutral class), the excess opening of each
   trench cell is shared 30 / 40 / 30 % over the cells 4–6 hops behind it, on a path that walks
   straight away from the trench along its arcward normal, so the area opened equals the opening
   rate times the trench length:
   - continental and arc crust thins by the stretching factor (`h / (1 + ε)`) and becomes `Rift`
     crust (no relaxation back toward the margin profile; rift volcanism); below 18 km it turns to
     ocean floor (Japan Sea, Tyrrhenian);
   - oceanic crust behind intra-oceanic arcs is renewed as zero-age floor on as much area as
     opened (Mariana Trough, Lau Basin);
   - cratons do not stretch.
5. **Trench suction** acts only where the slab rolls back (`t* < 0`, full at `t* = −2.3`), and a
   shortening margin pushes back on its plate (`S` up to 1.5 cm/yr), with the old suction
   coefficient. Before, every overriding plate was pulled toward every trench.
6. **Diagnostics.** The ledger records trench length, retreating length, trench velocity,
   extending and shortening length, back-arc floor and back-arc thinning; `SimState::backarc`
   holds each cell's back-arc opening of the last step, and `back_arc_basins` counts active
   basins (cells up to two apart joined; "major" ≥ 5 cells ≈ 60 000 km²). `examples/ridge_diag`
   and `examples/longrun` print them.
7. Unit tests `trenches_roll_back_from_slow_plates_and_advance_under_fast_ones` (Lallemand
   kinematics, an Andean case, a neutral case) and `back_arcs_stretch_behind_the_arc_only`.

## 4. Results (master 0.16.3 → R27 on 0.16.3, Standard)

Single seeds move by ± 40–60 m in the coast and by several points in the aggregate between
variants because histories diverge; prefer the 8-seed means.

### 4.1 Trench kinematics and back-arc basins (`ridge_diag`, 8 seeds, every 200 Myr to 2000 Myr)
"Before" evaluates the same kinematics on master's dynamics without acting on them (master pins
trenches to the overriding plate and has no back-arc process).

| | before | after | Earth |
|---|---|---|---|
| Trench length retreating | 72 % | 69 % (longrun 1–3 Gyr: 68 %) | 62–78 % (≈ 75 % Indo-Atlantic) |
| Mean trench velocity | −1.22 cm/yr | −1.03 cm/yr | retreat ≈ 1–2 cm/yr |
| Overriding plate extending (> 0.5 cm/yr) | 3.7 % | 4.7 % | a substantial minority (see §5) |
| Overriding plate shortening | 89 % | 86 % | – |
| Active back-arc basins (major, with new floor) | 0 | 25 (7.0, 3.4) | ≈ 12 |
| Active back-arc area | 0 | 1.5 M km² | ≈ 2–3 M km² (estimate) |
| Back-arc floor made | 0 | 0.009 km²/yr | – |
| Continental crust thinned behind arcs | 0 | 0.18 km³/yr | – |

The retreating share and mean trench speed are Earth-like. Extension stays rare because overriding
plates in the model advance on their trenches at a median ≈ 3 cm/yr (kepler, 0–400 Myr; 3.9 cm/yr
before the suction change), so most margins shorten. Many active basins are short segments that
flicker into extension; about seven at a time are longer than ≈ 500 km.

### 4.2 Flat slabs and thickening fluxes (`longrun`, 8 seeds, mean of 1–3 Gyr)
- Flat-slab share of ocean–continent margins: **6.2 % → 8.6 %** (range 5.5–7.4 → 7.5–9.6 %;
  Earth ≈ 10 %).
- Retroarc thickening 0.72 → 1.28 km³/yr; arc 7.87 → 7.05; flat-slab 0.60 → 0.84; suture and far
  field unchanged.

### 4.3 Relief gate (`PREVIEW_TERRAIN_ONLY=1`, first `[profile]` line, 400 Myr)
Coast 0–100 km (m) / land ≥ 2000 m (%) / synthesized peak (km):

| Seed | before | after |
|---|---|---|
| terraforge | 252 / 6.2 / 6.52 | **208** / 3.3 / 6.70 |
| alpha | 309 / 11.3 / **10.67** | 275 / 11.1 / 7.49 |
| kepler | **218** / 7.7 / 7.57 | **217** / 8.8 / 6.95 |
| beta | 290 / 9.5 / 7.33 | 311 / 10.6 / 8.42 |
| gamma | 230 / 4.3 / 6.39 | 326 / 12.4 / 8.38 |
| delta | 273 / 8.6 / 8.72 | 251 / 9.0 / 7.24 |
| omega | 278 / 9.1 / 7.76 | 277 / 8.0 / 7.09 |
| zeta | 238 / 6.1 / 7.03 | 184 / 3.1 / 7.13 |
| 8-seed mean | 261 / 7.9 / 7.75 | 256 / 8.3 / 7.42 |

- Two of the four gate seeds are in the 250–350 m band before and after (alpha and beta);
  terraforge and kepler miss low. Alpha's 10.7 km peak, the only gate failure on peaks, is gone:
  every seed's peak is now 6.7–8.4 km.
- The interior stands above the coast on every seed.
- `[final]` (full preview), coast / peak / land ≥ 2000 m: terraforge 203 m / 5.04 km / 4.9 % →
  169 / 5.08 / 2.5; alpha 278 / 9.41 / 9.5 → 252 / 5.42 / 9.3; kepler 152 / 6.21 / 5.9 → 161 /
  5.43 / 6.2; beta 255 / 5.91 / 7.8 → 283 / 6.77 / 9.0.

### 4.4 Coastal relief against Earth (R7 scorecard, 8 seeds, means)
ETOPO1 on the mesh: 333 / 735 / 1018 m at 0–150 / 150–500 / > 500 km from the coast; mean land
790 m; land ≥ 2 km 10.4 %.

| | 400 Myr before | 400 Myr after | 2000 Myr before | 2000 Myr after |
|---|---|---|---|---|
| 0–150 km | 328 | 317 | 339 | 329 |
| 150–500 km | 864 | 891 | 915 | 1021 |
| > 500 km | 717 | 780 | 682 | 821 |
| Mean land | 696 | 734 | 703 | 787 |
| Land ≥ 2 km | 6.4 % | 6.7 % | 7.4 % | 9.2 % |

The coastal band stays at Earth's value, the deep interior and mean land move toward Earth, and
the 150–500 km band, already above Earth's, rises further at 2000 Myr (more retroarc belts).

### 4.5 R7 aggregate
| | before | after |
|---|---|---|
| 400 Myr, terraforge / alpha / kepler / beta | 0.821 / 0.894 / 0.778 / 0.893 | 0.808 / 0.929 / 0.613 / 0.858 |
| 400 Myr, gamma / delta / omega / zeta | 0.815 / 0.826 / 0.829 / 0.808 | 0.913 / 0.802 / 0.848 / 0.784 |
| 400 Myr, 8-seed mean | 0.833 | 0.819 |
| 2000 Myr, terraforge / alpha / kepler / beta | 0.816 / 0.811 / 0.794 / 0.869 | 0.918 / 0.911 / 0.689 / 0.773 |
| 2000 Myr, gamma / delta / omega / zeta | 0.844 / 0.738 / 0.816 / 0.749 | 0.803 / 0.844 / 0.857 / 0.823 |
| 2000 Myr, 8-seed mean | 0.805 | 0.827 |

No hard failures. Kepler at 400 Myr has 18.2 % land (hard-fail edge 17.1 %) with broad flooded
shelves; its land swings between 16 and 24 % across the variants of this branch (and was 15.8 %
before R26), so this is kepler's known sensitivity of sea level to its breakup history rather
than a back-arc effect (back-arc floor is ≈ 0.01 km²/yr). Kepler at 2000 Myr has 21.3 % land and
a fragmented largest landmass (0.20 of land).

### 4.6 Seafloor age
- `ridge_diag` mean age (8 seeds): 400 Myr 53.7 → 58.7 Myr; 2000 Myr 55.5 → 62.1 Myr (Earth 64).
- Scorecard "history mean ≥ 100 Myr" mean age (8 seeds): 57.6 → 63.1 (400 Myr), 59.5 → 68.9
  (2000 Myr).
- Scorecard p99 (8 seeds): 400 Myr mean 265 → 295 Myr; 2000 Myr 310 → 382 Myr (Earth 180, band
  150–220). Old floor survives longer at the slower overriding plates; this is the open p99
  old-floor issue from R24, now worse.

### 4.7 Supercontinent cadence (`supercontinent_cycle`, 8 seeds × 3 Gyr)
| | before | after | Earth / owner |
|---|---|---|---|
| Assemblies per Gyr per seed | 0.88 (21) | 1.12 (27) | assembly every ≈ 500–700 Myr |
| Mean tenure | 197 Myr | 137 Myr | 100–200 Myr |
| Mean spacing | 883 Myr | 823 Myr | ≈ 500–700 Myr |
| Minimum spacing | 300 Myr | 190 Myr | – |
| Share of time assembled | 0.17 | 0.15 | ≈ 0.25–0.4 |

## 5. Open
- **Overriding plates advance too fast.** Median ≈ 3 cm/yr toward their trenches, so 86 % of
  trench length shortens and only ≈ 5 % extends. On Earth back-arc extension is common (a
  substantial minority of transects in Heuret & Lallemand 2005; the exact share was not
  verified here). The mantle drive and the post-supercontinent dispersal flow push continents
  onto their trenches; a slab-anchor resistance to trench-normal motion (Scholz & Campos 1995) is
  the candidate missing process. The margin push-back added here uses the old suction coefficient
  and changes little.
- **p99 seafloor age** rises (§4.6).
- **Relief gate:** terraforge and kepler still miss the coast band low, as on master.
- The coupling ½ and the 0.5 cm/yr yield are model choices; the HS3 constant 2.3 cm/yr is used in
  a frame with less net rotation than HS3.
- Back-arc spreading renews floor in place: the arc does not migrate away from its upper plate.

## 6. Commands
```
cargo run -p terraforge-worldcore --release --example ridge_diag -- <seed> 2000 200
cargo run -p terraforge-worldcore --release --example longrun -- out/<seed> <seed> 3000 250
cargo run -p terraforge-worldcore --release --example supercontinent_cycle
cargo run -p terraforge-worldcore --release --example scorecard -- terraforge,alpha,kepler,beta standard 400 out.md
PREVIEW_TERRAIN_ONLY=1 cargo run -p terraforge-worldcore --release --example preview -- out/<seed> <seed> standard
```
