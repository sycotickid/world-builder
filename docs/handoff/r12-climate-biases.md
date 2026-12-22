# Handoff: R12 climate bias fixes (+ R15 Budyko/Fu runoff)

Branch `feature/r12-climate-biases`, PR #3. **Status (2026-12-19): finished, ready for review. Do not
merge**: the owner must review before anything merges into master.

## What this is and why
This is feature **R12** from the research cycle (`docs/research/README.md`, R12 and R15;
details in `docs/research/climate-coupling.md` §C3/C5/C6/C9 and `docs/research/hydrology.md`
HY-4). The aim is to fix, with physically based terms, the climate biases that the Earth
harness (`crates/worldcore/tests/earth_climate.rs`) measures. No Earth-specific hacks: the
same physics runs on procedural worlds. Engine version: **0.15.12** in
`crates/worldcore/src/lib.rs` and `packages/engine-api/src/config.ts`.

## What's done (code)
- `climate/moisture.rs`:
  - **C3 marine-inversion cap.** An `EIS*` proxy over the subtropical sea combines sea
    coldness against the zonal mean with subsidence divergence. It is carried onshore by a
    10-step semi-Lagrangian tracer that fades over 800 km. On land it caps the lift and
    convective rain rates by `exp(−(EIS*·(1+0.8·z_km) − 1.5)⁺/1.2)`.
  - **C6 eddy-mixing barrier.** A `CubeZ` cube-map relief lookup feeds the barrier: tap
    weight × `exp(−(Δz−300)/1500)`, and the blocked share goes back to the advected tap.
  - **C9 shared slant budget.** Front plus warm advection, saturating at 2 day⁻¹.
- `hydro/water.rs`: **R15**. Annual runoff now comes from Fu's equation (ω 2.6) instead of
  the monthly bucket. New unit test `hydro::water::budyko::runoff_follows_budyko_fu`
  passes.
- `tests/earth_climate.rs`:
  - prints monthly P and Jan/Jul wind for the coast boxes;
  - `EARTH_STRIPS=1` prints per-longitude strips;
  - runs hydrology (no erosion) and reports and asserts the land runoff ratio
    (0.25–0.45).
- Docs updated: SPEC changelog v0.4.6, §6.6 moisture bullets, §6.7 runoff, the scores
  line, and `docs/earth-validation.md` (new column, "0.15.12 (R12)" section,
  tried-and-rejected list, rewritten known biases).
- Rejected experiments were removed from the code: Sverdrup ascent, Bowen heat lows,
  summer SST-pressure boost, baroclinic storm scaling, Rodwell–Hoskins descent kernel. Their
  numbers are in `earth-validation.md`.

## Numbers (Earth harness, master 0.13.1 → this branch)
- P RMSE all/land: 335/215 → 328/183 mm. Land 40–50°N: 1.81× → 1.49×.
- Namib/Atacama: 508/458 → 81/153 mm. Tibet: 373 → 202. Siberia: 592 → 513.
  Canada: 758 → 688.
- Polar P ratio N/S: 0.51/0.49 → 0.52/0.54. Monsoon lag: −0.11 → −0.14 mo.
- Köppen A/B/C/D/E: 18.5/28.5/9.6/24.9/18.6 → 18.3/31.6/8.3/23.6/18.1. **C regressed.**
- Not fixed: India 634 → 615 (obs 1124). SE China/SE USA/E Aus ≈ 391/399/353
  (obs 1500/1300/1000).
- Runoff ratio: 0.42 (296 mm) with Fu; the old bucket gave 0.36.
- Seeds (climate_preview [qa], before → after; all of these predate the Fu change):
  - polar land ice: alpha N 12 → 11, S 100 → 76; beta N 68 → 62, S 93 → 89;
    terraforge S 81 → 78; kepler 100/100 unchanged;
  - kepler S polar P: 229 → 171;
  - BW rises 2–4 points on every seed.
- Relief (preview [profile]), measured before the Fu change: coast 0–100 km 257–313 m,
  ≥2000 m 6.6–10.1 %, peaks 6.1–8.2 km. All targets met.

## Verification (2026-12-19, after the Fu change)
- Goldens re-blessed at 0.15.12; the bless run left `hashes.txt` unchanged (already current).
- `cargo fmt --all -- --check`: clean after a `cargo fmt` commit (master code was unformatted
  for the installed rustfmt).
- `cargo clippy --workspace --all-targets -- -D warnings`: clean. clippy 1.97 flags
  `needless_range_loop` across master code, so this branch carries the same allowance as the
  worldcore audit branch (`[lints.clippy] needless_range_loop = "allow"` in
  `crates/worldcore/Cargo.toml`, plus the `pdf.rs` zip/enumerate loop) to merge cleanly.
- `cargo test --workspace --release`: 167 passed, 0 failed, 5 ignored (perf_standard passed).
- `pnpm typecheck`, `pnpm test:wasm-parity`: pass. Earth harness re-run: unchanged (P RMSE
  328/183 mm, Köppen 18.3/31.6/8.3/23.6/18.1, runoff 296 mm / 0.42). (`pnpm test:ui` is not on this branch's base;
  it arrived on master later.)
- Relief (preview [profile], final surface; terraforge/alpha/kepler/beta): coast 0–100 km
  253/303/311/277 m; ≥2000 m 7.2/6.6/10.0/7.3 %; peaks 6.7/6.1/8.2/7.8 km. All targets met.
- `climate_preview` seed QA now also prints Köppen group shares (A–E, ET, EF). Base 3d4ddd0
  (master climate 0.13.1) → this branch, land %:

  | Seed | A | B | C | D | E (EF) | polar ice N/S |
  |---|---|---|---|---|---|---|
  | terraforge | 20.4→19.7 | 19.0→22.7 | 12.4→10.4 | 19.5→19.2 | 28.8→27.9 (23.8→23.1) | 98/81→98/78 |
  | alpha | 16.3→17.7 | 18.6→20.4 | 16.9→14.2 | 36.3→36.1 | 11.8→11.6 (7.0→7.2) | 12/100→12/76 |
  | kepler | 23.8→23.3 | 24.2→27.0 | 8.7→6.5 | 2.2→2.2 | 41.1→41.0 (38.9→39.0) | 100/100→100/100 |
  | beta | 19.6→19.3 | 27.9→32.1 | 11.5→9.2 | 24.5→24.0 | 16.5→15.4 (12.0→11.0) | 68/93→62/89 |

  R12 does **not** fix the procedural polar bias: E stays far above Earth's ≈ 13 % on
  terraforge and kepler (mostly EF ice sheets), D barely moves, and C falls 2–2.7 points on
  every seed while B rises 1.8–4.2 (the fog-desert cap). The polar bias needs its own work
  (ice hysteresis/albedo, polar moisture supply); see follow-ups.

## What's left
1. Owner review of PR #3. **Do not merge without it.**
2. Perf: `stage_bench` climate time against master on a quiet machine (estimate ≲ 0.3 s; the
   machine was shared by six agents, so it is still unmeasured).
3. Rebase onto master once the continent fix (0.14.0) and worldcore fixes (0.14.1) land, then
   re-bless and re-run seed QA and relief: those changes move the terrain under the climate.
4. Follow-ups (separate PRs):
   - procedural polar bias (E too high, D too low, C regressed): ice hysteresis, polar
     moisture supply, a Priestley–Taylor PET;
   - a zonally asymmetric subtropical-high belt for the east coasts and India.

Earth harness: `cargo test --release -p terraforge-worldcore --test earth_climate -- --ignored --nocapture`
