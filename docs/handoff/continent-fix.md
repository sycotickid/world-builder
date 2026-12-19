# Handoff: continental coherence over long timelines (branch `wip/continent-fix`)

## What and why
The owner's report: worlds run for more than about 1000 Myr "spaghettify". Continents break down into thin, curving ribbons and arms. They should keep solid, compact shapes over billions of years, the way cratons last about 3 Gyr while their margins grow and rift. The Earth-likeness scorecard (PR #1, `feature/r7-earth-scorecard`) adds a second symptom: at 2000 Myr the **land** mask has thinned and the hypsometry has drifted, while the total crust area stays stable. Mean land elevation is 1.2–1.3 km (Earth: 0.8 km), and 47–48 % of land is above 1 km (Earth: 26 %).

## Root causes (measured on the history mesh: 4 seeds — terraforge, alpha, kepler, beta — run for 3–4 Gyr)
1. **Trailing-edge crust smear.** In `advect` a gap cell that held continental crust became `Rift` crust whenever it had ≥ 3 continental neighbours. So every continent drifting away from a cell left a copy of its trailing edge behind. After resampling, that copy rode with the plate, healed back to full thickness (Rift → Continental, then the ef relaxation thickened it), and the next gap repeated the process. Advection *gained* +1300 to +2300 continental cells per 250 Myr (out of ≈ 14 300). The area regulator then drowned 2500–4000 coastal cells per 250 Myr to compensate. Net effect: every continent kept extruding ribbons while its broad coasts were eaten away.
2. **Arc ribbons protected, cratons eaten.** Intra-oceanic arcs add ≈ 1000–2600 cells per 500 Myr of `VolcanicArc` crust, which later becomes orogen or continental crust. The regulator's surplus drowning skipped arcs and orogens and removed passive-margin cells evenly. Over about 1 Gyr, compact cores were replaced by arc and orogen belts. In the crust maps, the remaining thin arms are almost entirely Orogen.
3. **Rifting cuts slivers.** `rift_continent` cut along one great circle across the whole plate, and the balance test counted all continents on that plate. A cut could therefore shave a thin strip off one continent while another continent on the same plate satisfied the balance. Cuts also crossed cratons freely, including three-armed rifts straight through a single big craton. `rift_ocean` sliced small continents in two.
4. **Long-run relief drift (the scorecard's land and hypsometry symptom).** Mean continental thickness crept from 36 to 46 km over 3 Gyr. In the end 55 % of continental crust was thicker than 40 km and 60 % was belt crust (orogen or arc). Thickened belts relaxed only through the 250 Myr lower-crust flow, even long after their convergence stopped. Sea level is solved for a fixed ocean fraction, so the low interiors drowned and the high belts stayed as land, which is where land spaghetti comes from. Average sediment on continents also grows to 2.5–3.4 km (SED_LIFT 0.3, so roughly 0.8 km of extra lift). This is **not fixed yet** (see "Left to do").

## Done (all in `crates/worldcore/src/tectonics/sim.rs` unless noted)
- **Gaps:** a gap gets Rift crust only when the continent is *torn*, meaning there is continental crust on another plate next door. A rounding hole inside one plate's continent keeps its crust (src = MAX; its volcanic record and strata are kept). Otherwise the gap becomes new ocean floor.
- **`regularize`:** a surplus drowns the narrowest crust first. The weight comes from the continental share of the two-ring neighbourhood: 1.0 below 0.45, then 0.35, then 0.1. Belts (orogen, arc) drown only as strips. Cratons and active boundaries never drown. One-cell spurs drown, except island arcs.
- **`rift_continent`:** works on the plate's largest continental block, with 24 candidate cuts. Cuts that leave a strip on either side are rejected (more than 40 % of a half's cells on its coast or rift). Craton crossing costs 4× area in the score. A cut through more than 3 craton cells is refused, except on blocks of at least 2·a_min (6 % of the sphere), where it is allowed with probability 0.5. A three-armed rift whose arms cross more than 4 craton cells falls back to a single line. Other continental blocks on the plate stay whole, with the plate most of their area fell on.
- **`rift_ocean`:** each continental block goes whole to its majority side.
- **Idle-belt collapse:** Orogen and VolcanicArc crust with no convergence within 8 hops relaxes toward the margin target with `IDLE_BELT_FLOW_MYR = 80` (was 250).
- **Plate id reuse (`new_plate`):** reuses the lowest dead id that no cell carries and clears its contact entries. Rift events now record the real new id.
- **`history.rs`:** checkpoints leave out the event log. `state_at` rebuilds it from the head's events up to the checkpoint time. Checkpoints are thinned once there are more than 64 (`MAX_CHECKPOINTS`; every other one in the older part, keeping the newest 16). Output does not depend on which checkpoints exist.
- **New module `tectonics/shape.rs`:** `ShapeMetrics` covers `cont_frac`, fragments, major, `largest_share`, ipq, `core_frac` (two-ring opening), `thin_frac`, depth (mean distance inland in cells), `deep_frac`, and **fatness** (each fragment's mean depth over an equal-area disk's R/3, area-weighted). Fatness is the metric that separates the old and new behaviour regardless of fragment count.
- **New example `examples/longrun.rs`** (shape metrics, straddle, crust-column stats, hypsometry, PNG frames). `examples/preview.rs` now honours a `PREVIEW_MYR` env var.
- **New test `tests/continent_shape.rs`:** terraforge on Draft for 3000 Myr (≈ 60 s in release). It asserts area drift < 0.02, core > 0.70, thin < 0.042 and fatness > 0.42. Master scores ≈ 0.33 fatness here; this branch scores 0.50–0.62.
- `surface.rs` header comment corrected to n = 2. ENGINE_VERSION bumped to **0.14.0** (`lib.rs` and `packages/engine-api/src/config.ts`).

## Numbers (crust mask, history mesh; from runs *before* the final idle-belt and plate-id changes, except where marked)
Fatness by time (Myr):

| seed | t | master | branch |
|---|---|---|---|
| terraforge | 1000 / 2000 / 3000 | 0.34 / 0.34 / 0.34 | 0.66 / 0.55 / 0.54 |
| alpha | 1000 / 2000 / 3000 | 0.49 / 0.35 / 0.33 | 0.33 / 0.44 / 0.33 (1 supercontinent at 3000) |
| kepler | 1000 / 2000 / 3000 | 0.31 / 0.35 / 0.34 | 0.43 / 0.53 / 0.44 |
| beta | 1000 / 2000 / 3000 | 0.55 / 0.33 / 0.34 | 0.57 / 0.55 / 0.65 |

- Final test run (terraforge, all changes in): fatness 0.62 / 0.53 / 0.50, core 0.76 / 0.76 / 0.75, thin 0.035 / 0.033 / 0.032, area 0.3525 → 0.3506.
- Long-run hypsometry for kepler at 3000 Myr: master land mean 1526 m with 58 % ≥ 1 km; branch 1088 m with 38 % ≥ 1 km. Mean thickness: master 46.0 km, branch 40.3 km.
- Default worlds (Standard, 400 Myr, `[profile]`): terraforge coast 0–100 km mean 376 m (master 303), alpha 214 m (master 316; alpha stays a supercontinent longer, with wide shelves). ≥ 2000 m is 9.4 % / 7.7 %. Max elevation 8748 / 9869 m (alpha is slightly above 9 km). Interior ranges 14 / 11.
- History-stage time: min of 4 Draft runs, old 6.85 s vs new 6.65 s, so no slowdown. The machine was heavily loaded, so these timings are noisy.
- Frames (local only): `C:/Users/sycot/AppData/Local/Temp/claude/s/826984435309/scratchpad/longrun/{before,n1,expI,...}/`.

## Status (final)
Finished. Fast-forwarded into the local integration line (`integration/master`) and pushed as `feature/continent-fix`; the coordinator handles the master merge with the owner (a pre-push hook allows only `feature/*`).

Relief fix before merging (default worlds, Standard, 400 Myr):
- **Gravitational collapse:** belt crust above `COLLAPSE_KM` = 65 km relaxes with `COLLAPSE_MYR` = 20 even while convergence goes on. Crust > 75 km disappears and plateaus stall near 70 km; synth peaks fall from 8.7–10.1 km to 8.0–8.3 km.
- **Supercontinents tear:** the craton refusal in `rift_continent` lets blocks ≥ 2·a_min tear with probability 0.85 (was 0.5). alpha no longer stays one supercontinent with wide shelves; its coast mean rises from 214 to 254 m.
- `clippy::needless_range_loop` is allowed in `crates/worldcore/Cargo.toml`, and a `pdf.rs` loop was rewritten. Both are identical to the worldcore-audit branch.

Relief gate (`PREVIEW_TERRAIN_ONLY=1 … preview -- out <seed> standard`, first `[profile]` line):

| seed | coast 0–100 km | ≥ 2000 m | max | 300–700 km / > 1500 km |
|---|---|---|---|---|
| terraforge | 301 m | 9.3 % | 7978 m | 1184 / 518 m |
| alpha | 254 m | 10.4 % | 8161 m | 1254 / 545 m |
| kepler | 286 m | 6.4 % | 8334 m | 789 / 597 m |
| beta | 292 m | 10.7 % | 8051 m | 1249 / 503 m |

After the full pipeline (`[final]`, hydro and epoch erosion included), the coast means are 224 / 287 / 254 / 320 m, the peaks 6529 / 6266 / 7689 / 6676 m, and ≥ 2000 m is 7.5 / 9.4 / 5.6 / 10.1 %. terraforge's final coast (224 m) is below 250 m, as master's was (268 m).

Fatness (crust, `longrun`, at 1000 / 2000 / 3000 Myr):
- terraforge 0.57 / 0.63 / 0.52 (`continent_shape` test)
- alpha 0.45 / 0.52 / 0.70
- kepler 0.70 / 0.56 / 0.63
- beta 0.62 / 0.58 / 0.59

Master scores ≈ 0.33. Land hypsometry at 2–3 Gyr: mean land 0.8–1.2 km and 27–41 % ≥ 1 km.

## Still open (follow-ups, not blockers)
- The long-run sediment budget (R5): sediment on continents reaches 1.8–2.6 km at 3 Gyr.
- The final-pipeline coast mean can drop below 250 m (terraforge); the gate is measured on the synthesized terrain.
