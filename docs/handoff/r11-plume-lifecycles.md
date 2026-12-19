# Handoff: R11 plume lifecycles (`feature/r11-plume-lifecycles`)

Status: implemented, all required checks pass, PR open against `master`. **Never merge; the owner
reviews.** Design and implementation notes: `docs/research/r11-plume-lifecycles.md` (§8 lists the
departures from the design).

## What
- `tectonics/volcanism.rs`: plume schedule as a pure function of (mantle seed, initial hotspots,
  mantle heat), keyed by birth index: Poisson births (1 per 18 Myr at mantle heat 1, thinned by
  heat / 4), lives 70–350 Myr, strength 0.2–4, drift, ramp/pulses/fade, flood-basalt head with
  volume ∝ strength^1.5, 70 % of births on generation-zone rings around two antipodal centres.
  `active_plumes`, `plume_stats`, `PlumeStats`; head volume is exactly step-independent.
- `EventKind::LargeIgneousProvince` + `lip` timeline marker (engine-api `Marker` kind, UI style).
- `SimState::mantle_heat` (init + refreshed each step).
- `sim.rs` plume thickening scales with the plume envelope.
- Scorecard: `HistoryTrace::plumes`, group *Plumes & LIPs* (`plume_metrics`).
- ENGINE 0.15.11 (both files), goldens re-blessed, SPEC v0.4.9 changelog and §6.2.

## Checks (run on this branch)
fmt, clippy `-D warnings`, `cargo test --workspace --release` (206 passed, 0 failed, 7 ignored),
`pnpm typecheck`, `pnpm test:ui` (44), `pnpm test:wasm-parity` (50/50, engine 0.15.11).

## Left / for the owner
- After merge (with PR #2): set R13 `PLUME_REF` ≈ 0.51 (measured mean of the same quantity over
  the calibration runs; the current 0.219 matches the old engine exactly).
- R19 should replace `pgz_centres` with its degree-2 upwellings.
- If PR #2 (R17 `secular::vigour`) merges first, multiply the acceptance in `plumes()` by vigour(t).

## Commands
```
CARGO_BUILD_JOBS=2 cargo test -p terraforge-worldcore --release --lib volcanism
TERRAFORGE_BLESS=1 cargo test -p terraforge-worldcore --release --test golden
cargo run -p terraforge-worldcore --release --example scorecard -- terraforge,alpha,kepler,beta standard 400 out.md
```
