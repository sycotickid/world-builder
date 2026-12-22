# Handoff: R12c seasonal ocean mixed layer

Branch `feature/r12c-seasonal-mixed-layer`, PR #13, base `master`. **Status (2026-12-22):
rebased onto master 0.16.11 (R12, R12b and the eruption-clock fix merged) and released as engine **0.16.12** in
`crates/worldcore/src/lib.rs` and `packages/engine-api/src/config.ts`; goldens re-blessed;
SPEC v0.4.21. Merging as is per owner (merge train); the coordinator merges.

## What and why
R12b left Earth Köppen E at 17.0 % (target ≤ 15 %) and C at 8.8 % (target ≥ 11 %). The
diagnosis was the fixed 40 m ocean mixed layer: marginal seas freeze, 60–70°N summers are
too cold, W European winters too cold. `docs/research/r12c-seasonal-mixed-layer.md` has the
physics, citations, numbers and rejected trials.

## Done (code, all in `climate/`)
- `ebm.rs`:
  - Seasonal mixed-layer depth (`mld_months`, `mld_winter`, `MLD_*` constants):
    - 40 m in the tropics; 20 m in summer elsewhere (50 m poleward of 55° in a
      hemisphere with a circumpolar channel);
    - 200 m in winter at 40–60°, plus up to 250 m of convection where the ocean
      heat-transport heating is ≥ 60 W/m²; 40 m in polar seas.
  - Two-layer column with heat-conserving entrainment/detrainment (`mix_layers`). The
    subsurface temperature is part of the restart state (`Tiles::deep`).
  - Latent heat of 1.5 m of seasonal sea ice as an apparent heat capacity
    (`sea_ice_latent`).
  - `Surface::channel` (per hemisphere).
- `mod.rs`: fills `Surface::channel` from `ocean::overturning`.
- `atmosphere.rs`: `OLR_A` 225.5 → 228.5 (recalibrated to the Earth harness global mean).
- `quick.rs`: `ANNUAL_ALBEDO_OFFSET` 2 → 6.5 K (quick model stays within 1.2 K of the
  seasonal one).
- Docs:
  - SPEC v0.4.21 changelog, §6.6 mixed-layer bullet, scores line;
  - `docs/earth-validation.md` (new column, section 0.16.12, known biases);
  - `docs/research/README.md`.

## Numbers (R12b 0.16.10 → R12c 0.16.12)
- Earth:
  - Köppen A/B/C/D/E 18.4/31.1/8.8/24.6/17.0 → 18.0/28.7/11.8/26.5/15.1 (ET 6.5 → 4.7);
  - T RMSE all/land 1.66/1.67 → 1.26/1.97 K; global mean 15.05 → 14.23 °C;
  - Greenland 75 → 73 %, Antarctica 100 %;
  - Norwegian Sea Jan −8.9 → −10.4 °C (not fixed: annual heat deficit);
  - Namib/Atacama 99/169 → 139/259 mm.
- C target met. E at 15.1 %, just above the ≤ 15 % target.
- Seeds on master 0.16.11 → 0.16.12 (Standard; terraforge / alpha / kepler / beta), see the
  SPEC v0.4.21 entry for the full set: surface T 15.8 / 16.8 / 17.0 / 13.7 → 15.2 / 15.7 /
  16.0 / 15.0 °C (kepler and alpha move ≈ 1 K toward Earth's 14–15 °C); Köppen C 14.7 /
  17.5 / 10.4 / 12.0 → 19.4 / 19.3 / 13.1 / 16.3 %, E 22.6 / 13.3 / 20.0 / 34.5 → 18.8 /
  9.7 / 16.2 / 18.8 %; polar land ice N/S 47/37 / 0/16 / 39/1 / 94/53 → 49/22 / 0/26 /
  41/1 / 0/58 %. alpha still has no northern polar ice, and beta's northern ice sheet
  (94 % of its land > 60° N) no longer forms: beta warms 1.3 K instead of cooling.

## Verification
See the PR body for the check results of the branch head (fmt, clippy, tests, typecheck,
wasm-parity, relief gate, Earth harness, seed QA, stage_bench).

## What's left / owner decisions
1. Owner review after merge (merging as is per owner).
2. Decisions:
   - accept land ≈ 1 K too cold (land RMSE 1.67 → 1.97 K) for the better ocean and Köppen
     scores;
   - wetter fog deserts (Atacama 259 mm);
   - terraforge's larger northern ice sheet.
3. Next physics:
   - net overturning heat convergence in polar-connected seas (Norwegian Sea, W European
     winter);
   - seasonal upwelling in the summer layer (fog deserts);
   - prognostic sea-ice thickness (Greenland sensitivity);
   - zonally asymmetric subtropical highs.

Commands:
```
cargo test --release -p terraforge-worldcore --test earth_climate -- --ignored --nocapture
cargo run -p terraforge-worldcore --release --example climate_preview -- out <seed> standard precipitation   # [qa]
cargo run -p terraforge-worldcore --release --example preview -- out <seed> standard elevation               # [profile]
```
