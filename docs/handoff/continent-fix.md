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

## Left to do
1. **Not yet run:** `cargo clippy --workspace --all-targets -- -D warnings` (only a collapsible-if in `longrun.rs` was reported, and it is fixed), `cargo test --workspace --release`, `pnpm typecheck` and `pnpm test:wasm-parity`.
2. **Re-bless goldens** (output changes intentionally): `TERRAFORGE_BLESS=1 cargo test --workspace --release`, then run it again without the variable.
3. **Remaining hypsometry drift:** land mean is still ≈ 1.0–1.1 km at 3 Gyr. Candidates:
   - Sediment never returns to crust and accumulates 2.5–3 km on continents (research R5: a sediment → crust budget).
   - Margin relaxation (`th < tgt − 2` → 18 Myr) regrows eroded crust.
   - Active belts keep thickening toward the 80 km cap (R6: orogenic collapse).

   Check with `examples/longrun.rs` (its `geo` / `hyp` lines) and the R7 scorecard at 2000 Myr.
4. alpha's coast mean (214 m) is below the 250–350 m target, and its peaks are slightly above 9 km. Re-check after step 3, or soften the craton refusal (probability 0.5 / 2·a_min in `rift_continent`).
5. Update `docs/SPEC.md`:
   - §6.2 step 4/5: torn-only rifts in gaps, craton-aware block rifting, strip-first area regulation, idle-belt collapse.
   - §6.3: checkpoints without the event log, thinned past 64.
   - Changelog v0.4.6: engine 0.14.0.

## Verify
```
cargo run -p terraforge-worldcore --release --example longrun -- out terraforge 3000 500 0,1000,2000,3000
cargo test -p terraforge-worldcore --release --test continent_shape -- --nocapture
PREVIEW_TERRAIN_ONLY=1 cargo run -p terraforge-worldcore --release --example preview -- out terraforge standard   # [profile] line
cargo clippy --workspace --all-targets -- -D warnings
TERRAFORGE_BLESS=1 cargo test --workspace --release && cargo test --workspace --release
pnpm typecheck && pnpm test:wasm-parity
```

## Merge criteria
- ENGINE_VERSION 0.14.0 in both places (done).
- Goldens re-blessed, and the whole workspace test suite passes, including `continent_shape`.
- clippy is clean; typecheck and wasm-parity pass.
- Relief targets on default worlds: coast 0–100 km mean 250–350 m, ≥ 2000 m ≤ 15 %, peaks 6–9 km, interior ranges present.
- SPEC updated.
- Then merge to master (the coordinator asked for this once those pass).
