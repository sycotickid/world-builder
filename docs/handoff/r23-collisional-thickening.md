# Handoff: R23, continental crust budget (recycling, flat slabs, retroarc shortening)

Branch `feature/r23-collisional-thickening`, PR #17, base `master`. Rebased on master after
R18 merged (35eb217, engine 0.16.0). This is a research PR: **never merge it**; the owner
reviews it.

## Status
- Engine 0.16.1, goldens re-blessed, SPEC v0.4.10. All required checks pass.
- Results and citations: `docs/research/r23-collisional-thickening.md`.
- Naming: "collisional thickening" in the branch name is R18's first label. The flux is
  mostly flat-slab far-field shortening and arc growth at ocean–continent margins. The
  R18 docs on master already carry the correction, and the R23 note explains it.

## What changed (owner decisions of 2026-12-20 applied)
- Root foundering threshold **52 km**.
- **Flat slabs** need a buoyant slab (young floor or plume plateau) **and** an overriding
  plate moving toward the trench (0 → 2 cm/yr). Flat share is 11.5 % (Earth ≈ 10 %), down
  from 52 % on master.
- **Missing process 1: retroarc shortening.** An advancing overriding plate thickens the
  crust 3–7 cells behind a steep-slab arc (Andes and Altiplano).
- **Missing process 2: lateral lower-crustal flow.** Half of an active belt's lower-crustal
  relaxation moves into thinner neighbours instead of leaving the model.

## Reproduce
```sh
CARGO_BUILD_JOBS=2 cargo build -p terraforge-worldcore --release --example longrun --example preview --example scorecard
target/release/examples/longrun /tmp/lr terraforge 3000 125              # ledger, stages, flat share
PREVIEW_TERRAIN_ONLY=1 target/release/examples/preview /tmp/p kepler     # relief gate
target/release/examples/scorecard terraforge,alpha,kepler,beta standard 2000 /tmp/s2000.md
```

## Left / open
- **Interior relief at 400 Myr** is still below master: interior land ≥ 1500 m is 0.8–5.3 %
  against 4.1–7.5 %, and the 400 Myr scorecard falls from 0.871 to 0.824. The 2000 Myr
  scorecard rises from 0.828 to 0.846, and long-run land matches Earth (788 vs 790 m).
  - Next process: dynamic topography under continents (R9).
  - After R24: longer collisional indentation before suturing.
- **`LATERAL_FLOW_SHARE = 0.5` is a calibration.** A share of 1.0 failed terraforge's coast
  (407 m).
- **R24 + R8 (PR #16).** Re-measure the flat share and retroarc strength after #16 merges:
  both read absolute plate velocities. R23 leaves the ocean-depth path (margin profile,
  sea-level solve, ridge subsidence) alone.
- **Not addressed:** back-arc extension under retreating upper plates; collisional-margin
  losses; craton-to-orogen conversion over Gyr.
