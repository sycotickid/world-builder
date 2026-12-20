# R26: ocean-floor production after a breakup (`feature/r26-post-breakup-ridges`)

Status: done, PR open against `feature/r24-ridge-production` (depends on #16). It is a research
PR: it waits for the owner's review and is never merged by an agent. Engine tag `0.16.0-r26`
(owner's version scheme; the release number is set at merge). Goldens re-blessed for the tag,
SPEC changelog entry added. Design note: `docs/research/r26-post-breakup-ridges.md`.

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
