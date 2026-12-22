# Handoff: R12b polar climate

Branch `feature/r12b-polar-climate`, PR #5, base `master`. **Status (2026-12-22): rebased
onto master 0.16.9 (R12 merged as c2c2834), released as engine 0.16.10 per the merge train,
goldens re-blessed, SPEC changelog v0.4.19. Merging as is per owner; the coordinator merges
after CI.** PR #13 (R12c mixed layer) is stacked on this branch.

## Merge-train record (master 0.16.9 → branch 0.16.10, 4 seeds, Standard)
`climate_preview` plus a scratch sea-ice probe (annual-mean `epoch.sea_ice` × cell area).

| Seed | T surface °C | T land °C | T poles (> 60°) °C | Equator–pole K | Polar land ice N/S % | Sea ice N+S M km² | P all / land mm |
|---|---|---|---|---|---|---|---|
| terraforge | 12.08 → 15.85 | 1.92 → 9.58 | −21.98 → −10.07 | 47.3 → 36.4 | 100/100 → 47/37 | 38.2 → 22.1 | 946/659 → 1045/747 |
| alpha | 14.25 → 16.15 | 13.82 → 17.30 | −9.16 → −6.39 | 34.5 → 32.8 | 74/98 → 0/17 | 43.6 → 37.0 | 927/909 → 989/1007 |
| kepler | 14.00 → 17.06 | 5.01 → 12.15 | −16.35 → −6.00 | 42.5 → 33.0 | 100/100 → 39/1 | 38.3 → 23.1 | 1025/757 → 1112/836 |
| beta | 12.06 → 13.69 | −0.69 → 2.45 | −22.62 → −16.62 | 47.9 → 42.2 | 100/100 → 94/50 | 33.7 → 24.2 | 1002/902 → 1049/952 |

Köppen A / B / C / D / E (% of land; ET / EF in brackets):

| Seed | master 0.16.9 | branch 0.16.10 |
|---|---|---|
| terraforge | 13.0 / 35.2 / 12.4 / 3.9 / 35.6 (3.5 / 32.1) | 14.9 / 33.8 / 14.8 / 14.0 / 22.6 (14.2 / 8.4) |
| alpha | 21.2 / 39.8 / 14.9 / 6.7 / 17.4 (5.3 / 12.2) | 23.6 / 37.7 / 16.8 / 13.6 / 8.3 (7.7 / 0.6) |
| kepler | 22.0 / 31.7 / 7.2 / 3.7 / 35.4 (3.9 / 31.6) | 22.6 / 30.3 / 10.4 / 16.6 / 20.0 (14.5 / 5.5) |
| beta | 20.3 / 23.4 / 9.8 / 8.0 / 38.5 (3.3 / 35.3) | 20.5 / 21.7 / 12.0 / 11.4 / 34.4 (7.5 / 26.9) |

Earth harness (`earth_climate --ignored`, both pass), master → branch: global T 14.78 →
15.05 °C (obs 14.20), land T 8.74 → 9.18 °C (obs 9.37), zonal RMSE T all/land 1.74/1.95 →
1.66/1.67 K, P all/land 328/183 → 334/178 mm, Köppen A/B/C/D/E 18.3/31.6/8.3/23.6/18.1 →
18.4/31.1/8.8/24.6/17.0, Greenland 91 → 75 % iced, ice elsewhere 1.15 → 0.23 % of land,
Norwegian Sea Jan −16.5 → −8.9 °C, Namib/Atacama 81/153 → 99/169 mm. These equal the
branch's pre-rebase numbers: R12 merged with the same climate code.

Golden stages that change: climate, hydrology, landforms, epoch, biomes, population (all
five seeds); history and terrain hashes are unchanged.

## Verification (2026-12-22, engine 0.16.10 on master c2c2834)
- `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets -- -D warnings`: clean.
- `cargo test --workspace --release`: 248 passed, 0 failed, 10 ignored.
- `pnpm typecheck`: pass. `pnpm test:ui`: 49/49 tests (15 files). `pnpm test:wasm-parity`:
  50/50 stage hashes (engine 0.16.10). `cargo audit`: pass.
- Relief gate and R7 scorecard not run: history and terrain are unchanged.

## Development history (pre-rebase)
## What and why
R12 left a polar bias. On the procedural seeds Köppen E was far too high (terraforge 28 %,
kepler 41 %, mostly EF ice sheet), D too low (kepler 2 %), and R12's fog-desert cap had
moved C toward B. The research note `docs/research/r12b-polar-climate.md` has the diagnosis,
the physics, citations, numbers and rejected trials.

## Done (code)
- `climate/icesheet.rs`:
  - With ice-age cycles, glacial sheets must survive the interglacial optimum
    (+1 K × (0.5 + 1.5·|sin φ|)). Today's bare-ground accumulation areas are then added and
    the extent re-settled without advancing.
  - Snowfall on raised ice follows Clausius–Clapeyron (7 % K⁻¹).
  - The albedo cooling scales with sheet size, `1 − exp(−R/400 km)`.
  - New unit test `albedo_share_small_cap_versus_sheet`.
- `climate/ocean.rs`:
  - The overturning drift reaches 65–80° in subpolar seas connected to the polar ocean.
  - The halocline cap uses the sea temperature the inflow itself sets.
  - New helper `ocean::overturning` (circumpolar-channel test), shared with the gyre code.
- `climate/ebm.rs` + `climate/mod.rs`: +15 % extratropical diffusivity in hemispheres with
  an overturning (`OVERTURNING_BOOST`).
- `climate/moisture.rs`: the subsidence term of the inversion proxy is gated by sea
  coldness (`INV_COLD_GATE` 2 K).
- Diagnostics:
  - `climate_preview` [qa] prints a per-|latitude|-band line (land %, E %, iced E %, D %);
  - `earth_climate` prints the ET/EF share per 10° band.
- Docs: SPEC v0.4.7 changelog, §6.6 ice-sheet/SST/inversion bullets and the scores line;
  `docs/earth-validation.md` (new column, section 0.15.24, known biases);
  `docs/research/README.md` (R12b note).

## Numbers (R12 head 0.15.12 → R12b 0.15.24)
- Earth:
  - Köppen A/B/C/D/E 18.3/31.6/8.3/23.6/18.1 → 18.4/31.1/8.8/24.6/17.0;
  - T RMSE all/land 1.74/1.95 → 1.66/1.67 K;
  - Greenland 91 → 75 %, ice elsewhere 1.15 → 0.23 %;
  - Norwegian Sea Jan −16.5 → −8.9 °C;
  - Namib/Atacama 81/153 → 99/169 mm.
- **Targets E ≤ 15 % and C ≥ 11 % are not met on Earth.** The rest of the gap is the
  60–70°N summer cold bias (marginal seas freeze) and the east-coast/W-Europe C deficit.
- Seeds, Köppen land %:

  | Seed | B | C | D | E |
  |---|---|---|---|---|
  | terraforge | 22.7 → 21.0 | 10.4 → 12.2 | 19.2 → 30.1 | 27.9 → 15.1 |
  | alpha | 20.4 → 17.9 | 14.2 → 16.8 | 36.1 → 41.3 | 11.6 → 4.0 |
  | kepler | 27.0 → 26.1 | 6.5 → 7.6 | 2.2 → 2.9 | 41.0 → 40.0 |
  | beta | 32.1 → 28.6 | 9.2 → 10.2 | 24.0 → 30.0 | 15.4 → 9.6 |

- kepler D stays < 5 %: it has a high polar plateau that is E even with no ice
  (owner's call whether that is acceptable).
- B is below R12 head everywhere, but above the R12 base (master 0.13.1) on terraforge,
  kepler and beta.

## Verification (2026-12-19, branch head)
- `cargo fmt --all -- --check`: clean.
- `cargo clippy --workspace --all-targets -- -D warnings`: clean.
- `cargo test --workspace --release`: 168 passed, 0 failed, 5 ignored.
- `pnpm typecheck` and `pnpm test:wasm-parity` (50/50 stage hashes, engine 0.15.24) pass.
- `pnpm test:ui`: not present on this base (it arrived on master later).
- Goldens re-blessed at 0.15.24 (31 hashes changed).
- `climate::tests::quick_annual_matches_and_is_fast` first failed: the full model warmed to
  14.83 °C while the 1D quick EBM stayed at 11.4 °C, past the 3 K tolerance. The quick
  EBM now applies the same overturning diffusivity (12.13 °C) and the test passes.
- Earth harness passes; numbers as above.
- Relief (`preview`, final surface; terraforge/alpha/kepler/beta):
  - coast 0–100 km: 274/299/321/278 m;
  - ≥ 2000 m: 7.1/6.6/10.0/7.2 %;
  - peaks: 6.7/6.3/8.2/7.8 km.

  All targets are met.
- Not measured: `stage_bench` climate time. The added cost is one extra settle pass of the
  ice search plus a component flood fill in the ocean model, which should be negligible.

## What's left
1. Coordinator merge after CI.
2. Next physics: a seasonal mixed layer with winter entrainment (the largest lever for
   E and C), zonally asymmetric subtropical highs, and a Priestley–Taylor PET.

Commands:
```
cargo test --release -p terraforge-worldcore --test earth_climate -- --ignored --nocapture
cargo run -p terraforge-worldcore --release --example climate_preview -- out <seed> standard precipitation   # [qa]
cargo run -p terraforge-worldcore --release --example preview -- out <seed> standard elevation               # [profile]
```
