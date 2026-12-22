# Handoff: R12 climate bias fixes (+ R15 Budyko/Fu runoff)

Branch `feature/r12-climate-biases`, PR #3. **Status (2026-12-22): rebased onto master 63a1ab3
(engine 0.16.8, R11 merged), released on the branch as engine 0.16.9, all required checks pass. Merging as is
per the owner's merge-train decision; the coordinator merges via the API after CI.**

## What this is and why
This is feature **R12** from the research cycle (`docs/research/README.md`, R12 and R15;
details in `docs/research/climate-coupling.md` §C3/C5/C6/C9 and `docs/research/hydrology.md`
HY-4). It fixes, with physically based terms, climate biases that the Earth harness
(`crates/worldcore/tests/earth_climate.rs`) measures. No Earth-specific hacks: the same physics
runs on procedural worlds.

## What's in it (code)
- `climate/moisture.rs`:
  - **C3 marine-inversion cap.** An `EIS*` proxy over the subtropical sea combines sea
    coldness against the zonal mean with subsidence divergence. A 10-step semi-Lagrangian
    tracer carries it onshore and fades it over 800 km. On land it caps the lift and convective
    rain rates by `exp(−(EIS*·(1+0.8·z_km) − 1.5)⁺/1.2)`.
  - **C6 eddy-mixing barrier.** A `CubeZ` cube-map relief lookup feeds the barrier: tap
    weight × `exp(−(Δz−300)/1500)`, and the blocked share goes back to the advected tap.
  - **C9 shared slant budget.** Front plus warm advection, saturating at 2 day⁻¹.
- `hydro/water.rs`: **R15**. Annual runoff comes from Fu's equation (ω 2.6) instead of the
  monthly soil bucket. Since the rebase it uses master's shared Thornthwaite PET
  (`biome::pet_thornthwaite_f64`, planet obliquity, exact declination) instead of the
  branch's old private copy. Unit test `hydro::water::budyko::runoff_follows_budyko_fu`.
- `tests/earth_climate.rs`: monthly P and Jan/Jul wind for the coast boxes, `EARTH_STRIPS=1`
  longitude strips, a hydrology pass (no erosion) with the land runoff ratio asserted in
  0.25–0.45.
- `examples/climate_preview.rs`: `[qa]` Köppen group shares (A–E, ET, EF) and a `[metrics]`
  line (global, land, equatorial and polar surface temperature, equator–pole contrast, P).

## Rebase onto master (2026-12-22)
- Second rebase onto 63a1ab3 (R11 plume lifecycles, 0.16.8): only the SPEC changelog
  conflicted (R12 is now v0.4.18). R11 changes the history, so the worlds differ; the
  climate numbers below were re-measured against 63a1ab3. Relief and scorecard numbers are
  from the first rebase (master 5490528, 0.16.7); R12 does not change the history or the
  synthesized terrain.
- The branch's five commits were squashed and rebased from 3d4ddd0 (engine 0.13.1) onto
  5490528 (0.16.7). Conflicts: `moisture.rs` (master now reuses the `Cell` array and reads
  winds through `Winds::at`; the inversion tracer runs on the refilled array),
  `water.rs` (shared PET, above), version files, goldens, SPEC, `earth-validation.md`.
- **CO₂ wiring (R13).** The climate reads CO₂ once, through `World::co2_ppm()`: the carbon
  cycle's value when `co2Evolution` is `tectonic`, otherwise `atmosphere.co2Ppm`. That value
  replaces the configured CO₂ in `Radiative::with_co2` (one `co2_forcing` term next to CH₄ and
  pressure), so greenhouse forcing is not counted twice. R12 does not touch radiation or
  CO₂. The carbon cycle's weathering runoff comes from its own quick climate
  (`climate::quick`), not from `hydro/water.rs`, so the Fu runoff does not feed back into
  CO₂.
- R14 rivers, R24 water-volume sea level and the R10/R23/R26/R27 tectonics need no changes:
  R12 acts only on the finished climate and hydrology, after the history. The history and
  the synthesized terrain are bit-identical to master (relief `[profile]` and `[synth]` lines
  match on all four seeds). The finished surface changes through the final hydrology pass,
  and R14's trunk-river detail follows the new discharge.

## Numbers (master 63a1ab3 → this branch, Standard)
Climate (`climate_preview`, full pipeline):

| Seed | T surface °C | T land °C | Equator–pole K | P all / land mm |
|---|---|---|---|---|
| terraforge | 12.16 → 12.08 | 2.07 → 1.92 | 47.31 → 47.27 | 979 / 785 → 946 / 659 |
| alpha | 14.36 → 14.25 | 13.88 → 13.82 | 34.62 → 34.53 | 960 / 1032 → 927 / 909 |
| kepler | 14.08 → 14.00 | 5.17 → 5.01 | 42.54 → 42.51 | 1058 / 913 → 1025 / 757 |
| beta | 12.19 → 12.06 | −0.50 → −0.69 | 47.92 → 47.90 | 1051 / 1087 → 1002 / 902 |

Biome shares of land, desert / xeric / forest / grass+savanna / tundra+ice / other (%):

| Seed | master | branch |
|---|---|---|
| terraforge | 10.8 / 13.9 / 17.0 / 19.4 / 35.6 / 3.3 | 12.4 / 11.2 / 15.7 / 20.9 / 35.6 / 4.3 |
| alpha | 17.6 / 12.1 / 32.1 / 16.1 / 17.6 / 4.6 | 20.2 / 11.2 / 29.5 / 17.2 / 17.5 / 4.5 |
| kepler | 16.5 / 9.4 / 21.4 / 13.0 / 35.2 / 4.5 | 17.9 / 8.7 / 19.2 / 14.3 / 35.3 / 4.5 |
| beta | 8.9 / 6.1 / 29.7 / 12.4 / 38.3 / 4.7 | 11.6 / 5.3 / 26.7 / 13.2 / 38.2 / 5.0 |

Köppen A / B / C / D / E (% land): terraforge 12.7/34.8/12.9/3.9/35.6 → 13.0/35.2/12.4/3.9/35.6;
alpha 21.1/34.8/19.5/7.0/17.6 → 21.2/39.8/14.9/6.7/17.4; kepler 22.5/29.1/9.2/3.8/35.3 →
22.0/31.7/7.2/3.7/35.4; beta 20.5/20.7/12.2/8.1/38.5 → 20.3/23.4/9.8/8.0/38.5.

Land precipitation falls 12–17 % on every seed (fog-desert cap, mountain barriers), B rises
0.4–5.0 points and C falls 0.5–4.6. Temperatures barely move (0.06–0.19 K cooler); R12 is a
moisture change. The polar bias (E far above Earth's ≈ 21 % on three seeds, D far below) is
not R12's target; R12b (PR #5) and R12c (PR #13) work on it.

Relief gate (`preview`, measured on the 0.16.7 base): the terrain `[profile]` is identical to master (coast 0–100 km
253 / 372 / 216 / 302 m, ≥ 2000 m 8.9 / 15.3 / 8.4 / 10.3 %, peaks 7.2 / 9.7 / 7.3 / 7.7 km,
interior above the coast on all seeds; alpha's coast and peak misses are master's). `[final]`:
coast 185 / 323 / 148 / 308 → 185 / 317 / 160 / 305 m, ≥ 2000 m 7.1 / 14.0 / 6.1 / 8.7 →
7.9 / 14.5 / 6.7 / 9.1 %, highest point 5.2 / 7.3 / 6.1 / 6.8 → 6.4 / 8.0 / 6.4 / 6.9 km (Fu
runoff is lower in cold and dry mountains, so the final pass cuts less).

R7 scorecard (4 seeds, mean aggregate, 0.16.7 base): 400 Myr 0.841 → 0.850 (0.904/0.869/0.696/0.894 →
0.916/0.859/0.725/0.898); 2000 Myr 0.846 → 0.853 (0.856/0.885/0.738/0.903 →
0.854/0.883/0.770/0.906). No hard failures either side.

## Verification (2026-12-22, engine 0.16.9)
- `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets -- -D warnings`: clean.
- `cargo test --workspace --release`: 247 passed, 0 failed, 10 ignored (golden,
  determinism, continent_shape included).
- `pnpm typecheck`, `pnpm test:ui` (49 tests), `pnpm test:wasm-parity` (50/50 stage hashes),
  `cargo audit`: pass.

Earth harness: `cargo test --release -p terraforge-worldcore --test earth_climate -- --ignored --nocapture`

## What's left
1. CI on the PR, then the coordinator's merge.
2. Perf: `stage_bench` climate time against master on a quiet machine (estimate ≲ 0.3 s).
3. Follow-ups (separate PRs): the procedural polar bias (R12b, R12c), and a zonally
   asymmetric subtropical-high belt for the east coasts and India.
