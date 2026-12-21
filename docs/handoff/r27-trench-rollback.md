# R27: trench rollback and back-arc basins (`feature/r27-trench-rollback`)

Status: rebased onto master 1b08f25 (engine 0.16.5, R13) and released as engine 0.16.6 in the merge
train (merging as is per owner). R13's carbon module reads the volcanism arc flux; R27 does not change
that coupling, only the tectonics feeding it. Design note and all numbers:
`docs/research/r27-trench-rollback.md`. Owner-approved follow-up T7 to R25 (its note §9.3–10).

## What
`tectonics/sim.rs`:
- `trench_kinematics` / `TrenchMotion::of`: neutral trench velocity `0.5 v_sub − 2.3 √(min(age,
  50)/50)` cm/yr (Lallemand et al. 2008). The trench takes up half of the overriding plate's
  departure from it; the other half shortens or extends the overriding plate.
- Retroarc shortening and flat slabs are driven by that shortening rate (full at 1.5 and 2 cm/yr)
  instead of the overriding plate's absolute trenchward speed.
- `extend_back_arcs`: extension beyond 0.5 cm/yr is shared over cells 4–6 hops behind each
  trench cell on a straight path away from the trench. Continental and arc crust thins into
  `Rift` crust (ocean floor below 18 km); oceanic back-arcs get new zero-age floor on the opened
  area; cratons do not stretch.
- Trench suction acts only where the slab rolls back; a shortening margin pushes back on its plate.
- Ledger trench and back-arc statistics, `SimState::backarc`, `back_arc_basins`; printed by
  `examples/ridge_diag` and `examples/longrun`. Two unit tests.

## Numbers (8 seeds, master 0.16.3 → R27 on 0.16.3; R14 in 0.16.4 does not touch tectonics)
- Trench length retreating 72 → 69 % (Earth 62–78 %); mean trench velocity −1.2 → −1.0 cm/yr.
- Extending margins 3.7 → 4.7 %, shortening 89 → 86 %. About 25 active back-arc basins (7 major)
  over 1.5 M km²; back-arc floor 0.009 km²/yr; continental thinning 0.18 km³/yr.
- Flat-slab share (longrun, 1–3 Gyr): 6.2 → 8.6 % (Earth ≈ 10 %).
- Relief gate coast terraforge / alpha / kepler / beta: 252 / 309 / 218 / 290 → 208 / 275 / 217 /
  311 m; 8-seed mean 261 → 256 m; peaks ≤ 8.42 km (alpha 10.67 → 7.49).
- Coast profile (scorecard, 8 seeds, Earth 333 / 735 / 1018 m): 400 Myr 328 / 864 / 717 →
  317 / 891 / 780; 2000 Myr 339 / 915 / 682 → 329 / 1021 / 821.
- R7 aggregate: 400 Myr 0.833 → 0.819; 2000 Myr 0.805 → 0.827 (8-seed means). No hard failures.
  Kepler 400 Myr drops to 0.613 (18.2 % land, history-sensitive sea level; see note §4.5).
- Seafloor age: mean 55.5 → 62.1 Myr at 2000 Myr (Earth 64); scorecard p99 310 → 382 Myr
  (Earth 180).
- Supercontinents: 0.88 → 1.12 assemblies/Gyr, tenure 197 → 137 Myr, spacing 883 → 823 Myr,
  minimum 300 → 190 Myr, share assembled 0.17 → 0.15.

## Checks (release 0.16.6 on master 1b08f25)
fmt, workspace clippy, `cargo test --workspace --release` (242 passed, 0 failed), `pnpm typecheck`,
`pnpm test:ui` (49), `pnpm test:wasm-parity` (50/50, engine 0.16.6) and `cargo audit` all pass.

Record only (merge train, non-blocking): relief gate coast 0–100 km terraforge / alpha / kepler /
beta 208 / 275 / 217 / 311 m (unchanged from R27 on 0.16.4; R13's default output is unchanged),
land ≥ 2000 m 3.3 / 11.1 / 8.8 / 10.6 %, peaks 6.70 / 7.49 / 6.95 / 8.42 km. R7 scorecard
aggregate at 400 Myr 0.808 / 0.929 / 0.613 / 0.858 (mean 0.802), at 2000 Myr 0.918 / 0.911 /
0.689 / 0.773 (mean 0.823), no hard failures. Tectonic-mode CO₂ after R27 is recorded in
`docs/handoff/r13-carbon-cycle.md`.

## Left / open (owner decisions)
- Overriding plates advance on their trenches at a median ≈ 3 cm/yr, so few margins extend.
  Candidate next process: slab-anchor resistance to trench-normal plate motion (Scholz & Campos
  1995). Not done here.
- p99 seafloor age got worse (old floor survives at the slower overriding plates); fold into the
  open p99 old-floor follow-up.
- Terraforge and kepler still miss the relief-gate coast band low; kepler's 400 Myr land is near
  its hard-fail edge.
- Coupling ½, yield 0.5 cm/yr and the HS3 rollback constant are model choices (note §5).
- If R25 (PR #21) merges first, its trench ages should gate rollback too (a new slab cannot roll
  back before it reaches depth).
