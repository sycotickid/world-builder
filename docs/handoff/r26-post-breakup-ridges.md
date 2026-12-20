# R26: ocean-floor production after a breakup (`feature/r26-post-breakup-ridges`)

Status: rebased onto master after #16 (R24) and R23 merged; released as engine 0.16.3 (SPEC
v0.4.12), goldens re-blessed, PR #22 retargeted to `master` and marked ready. Merging as is per
the owner's merge-train decision; the coordinator merges after CI. Design note:
`docs/research/r26-post-breakup-ridges.md` (its comparisons were measured on the pre-R23 base).

On master (0.16.3), record only:
- Flat-slab share (`examples/longrun`, 8 seeds, mean of 1–3 Gyr): 6.3 % of ocean–continent
  margin length (5.5–7.4 %), down from R23's 11.5 % measured before R24 and R26. R23's rule
  needs an overriding plate advancing on the trench; R26 slows plates. Earth ≈ 10 %.
- R7 scorecard (terraforge / alpha / kepler / beta): 400 Myr 0.821 / 0.894 / 0.778 / 0.893
  (mean 0.847, no hard failures, kepler land 23.0 %); 2000 Myr 0.816 / 0.811 / 0.794 / 0.869
  (mean 0.823).
- Relief gate coast 0–100 km: 252 / 309 / 218 / 290 m.

## What
`tectonics/sim.rs::update_kinematics`:
1. Trench resistance: each plate's drag adds `400 km / R × trench length` (subducting-side
   boundary cells). Slab-attached plates no longer speed up as they shrink.
2. Ridge push is a body force over every oceanic cell: the gradient of
   `min(age, 80) / 80` toward older floor on the same plate. Mature flanks push as before;
   young basins barely push.
3. Two unit tests: new floor matches the opening flux at 0–60° obliquity; ridge push grows with
   flank age. `examples/ridge_diag` prints new floor, consumption, ocean share, sea level,
   the supercontinent flag, and events (`EVENTS=1`).

## Why
- Kepler's mean-age collapse (67 → 32 Myr) starts before its breakup, and every seed shows it.
  It comes from oceanic plates spreading between each other, not from the new continental
  ridges, which stay slow (0.9–2.2 km²/yr).
- Slab-attached oceanic plates ran at 7–11 cm/yr (the angular cap) because drag scaled only
  with area.
- The gap accounting is exact on straight boundaries (synthetic test). Rifts, accretion and
  drowning are small.

## Results (research note §4)
- 400 Myr, 4 seeds: production 3.4–4.1 → 3.0–3.7 km²/yr; mean seafloor age 39–47 → 49–60 Myr.
- Kepler land 15.8 → 24.7 % (hard failure cleared); largest anomaly 805 → 316 m.
- Aggregate 0.826 → 0.807 (400 Myr), 0.893 → 0.845 (2000 Myr).
- Relief: coast band misses low on all 4 seeds (185 / 237 / 201 / 218 m); 8-seed mean coast
  271 → 229 m; land ≥ 2 km falls.
- Cadence: 0.92 assemblies/Gyr (1.08), share 0.12 (0.18); `continent_shape` passes.

## Left / open (owner decisions)
- Relief at the slower plate speeds: recalibrate how uplift and erosion scale with convergence,
  or choose another production lever.
- Production per unit plate speed is ≈ 1.3× Earth's. A weaker, or coherent, mantle drive did as
  much for seafloor age in one exploratory run (note §5.1).
- Migrating ridges keep only part of their opening between resamples.
- Re-measure with R10 (√age slab pull) and R25/R27. R13 REFs: recalibrate after the merges.

## Commands
```
cargo run -p terraforge-worldcore --release --example ridge_diag -- kepler 400 20
cargo run -p terraforge-worldcore --release --example supercontinent_cycle
cargo run -p terraforge-worldcore --release --example scorecard -- terraforge,alpha,kepler,beta standard 400 out.md
PREVIEW_TERRAIN_ONLY=1 cargo run -p terraforge-worldcore --release --example preview -- out/<seed> <seed> standard
```
