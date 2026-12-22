# R10: plate speeds and seafloor-age diagnostics (`feature/r10-plate-speeds-seafloor-age`)

Status: rebased onto master 1997620 (engine 0.16.6, R27) and released as engine 0.16.7 in the merge
train (merging as is per owner). Design note: `docs/research/r10-plate-speeds-seafloor-age.md`.

## What
1. The scorecard's "Plate kinematics" group (`scorecard/kinematics.rs`, `Frame::plate_w`) was already on
   master: R24 cherry-picked it. It is not part of this commit.
2. `tectonics/sim.rs::update_kinematics`:
   - slab pull ∝ √(min(age, 80)/80), was 0.5 + 0.5 min(age, 120)/120;
   - `K_SLAB_CM_YR` changed from 4.5 to 5.5;
   - an RMS speed cap by continental fraction (20 → 10 cm/yr, × 0.8 when the craton share is above
     25 %), from a per-plate second moment;
   - the old 11 cm/yr angular cap kept as an outer bound.
   R26's trench resistance (drag per trench length), its ridge-push body force and R27's rollback
   suction stay as master has them; the slab weight only replaces the age factor.
3. R10's triangular initial ocean ages are dropped: R24's `steady_state_floor` already does the same
   thing (Parsons triangle, oldest 180 Myr).
4. SPEC §6.2 step 7 describes the driving forces, including R26 and R27, and the emergent aging.
   Changelog v0.4.16.
5. Ignored test `tests/plate_kinematics.rs` (Draft, 1000 Myr, 2 seeds).

## Numbers (ridge_diag, 4 seeds × 500/1000/1500/2000 Myr, master 0.16.6 → 0.16.7)
- Median plate RMS speed 2.58 → 3.06 cm/yr (Earth 4). R26 expected √age pull to slow plates further.
  It speeds them up instead. With the higher gain, the new pull exceeds the old one for slabs older
  than about 17 Myr, which is most subducting floor.
- Ridge production (young floor) 3.10 → 3.25 km²/yr (Earth ≈ 3). New floor made 4.21 → 4.43. Full
  spreading rate 4.35 → 4.79 cm/yr.
- Mean seafloor age 70.2 → 63.8 Myr (Earth 64). p99 393 → 369 Myr (Earth ≈ 180).
- Flat-slab share 8.9 → 10.1 % (Earth ≈ 10 %).

## Left / open
- p99 seafloor age is still about twice Earth's. This is the open old-floor follow-up.
- The R13 `*_REF` constants read ridge production. Recalibrate them once the train has merged.

## Checks (release 0.16.7 on master 1997620)
fmt, workspace clippy, `cargo test --workspace --release` (244 passed, 0 failed), `pnpm typecheck`,
`pnpm test:ui` (49), `pnpm test:wasm-parity` (50/50, engine 0.16.7) and `cargo audit` all pass.

These are recorded only and do not block the merge train. Each pair is 0.16.6 → 0.16.7.
- Relief-gate coast 0–100 km, terraforge / alpha / kepler / beta: 208 / 275 / 217 / 311 → 253 / 372 / 216 / 302 m.
- Land ≥ 2000 m: 8.9 / 15.3 / 8.4 / 10.3 %.
- Peaks: 7.16 / 9.71 / 7.32 / 7.70 km. Alpha is above the 9 km gate.
- R7 aggregate at 400 Myr: 0.904 / 0.869 / 0.696 / 0.894, mean 0.841 (was 0.802).
- R7 aggregate at 2000 Myr: 0.856 / 0.885 / 0.738 / 0.903, mean 0.846 (was 0.823).
- No hard failures.
