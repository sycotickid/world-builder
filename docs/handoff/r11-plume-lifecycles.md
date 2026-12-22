# Handoff: R11 plume lifecycles (`feature/r11-plume-lifecycles`, PR #9)

Status: rebased onto master 5490528 (engine 0.16.7) for the merge train as release **0.16.8**
(goldens re-blessed, SPEC v0.4.17). The `landforms::tests::capped_and_local` failure is resolved
per the owner's decision (test domain widened, physics unchanged); all required checks pass.
Ready for the coordinator to merge after CI. Design and
implementation notes: `docs/research/r11-plume-lifecycles.md` (§8 lists the departures from the
design).

## What
- `tectonics/volcanism.rs`: plume schedule as a pure function of (mantle seed, initial hotspots,
  mantle heat, secular-cooling clock), keyed by birth index: Poisson births (1 per 18 Myr at
  mantle heat 1, thinned by heat × vigour / 4), lives 70–350 Myr, strength 0.2–4, drift,
  ramp/pulses/fade, flood-basalt head with volume ∝ strength^1.5, 70 % of births on
  generation-zone rings around two antipodal centres. `active_plumes`, `plume_stats`,
  `PlumeStats`; head volume is exactly step-independent.
- `EventKind::LargeIgneousProvince` + `lip` timeline marker (engine-api `Marker` kind, UI style).
- `SimState::mantle_heat` (the run's configured heat) and `SimState::mantle_clock`
  (`secular::Clock`), set at init and refreshed each step from the un-aged parameters.
- `sim.rs` plume thickening scales with the plume envelope.
- Scorecard: `HistoryTrace::plumes`, group *Plumes & LIPs* (`plume_metrics`).

## Integration with master (rebase onto 0.16.7)
- **R17 secular cooling:** master's `step` ages the parameters before use, so storing the aged
  heat in `SimState::mantle_heat` made the whole birth schedule shift every step. The state
  now keeps the configured heat plus a `secular::Clock`, and each candidate birth is accepted
  with heat × `vigour` at its own birth time (the follow-up this handoff asked for). Default
  output (cooling off) is unchanged by this.
- **R13 carbon:** `carbon::solve` reads volcanism flux tagged `Hotspot` and `FloodBasalt`; R11
  keeps those tags, so the wiring is unchanged. Before/after CO₂ is in
  `docs/handoff/r13-carbon-cycle.md`: plume raw mean 0.238 → 0.546 (2.5× `PLUME_REF`), all-seed
  median 306 → 302 ppm, mean 329 → 360, kepler peak 965 → 1601 ppm. `PLUME_REF` unchanged
  (owner: recalibrate after the train; R11's suggestion ≈ 0.51 matches the measured 0.546).
- **R24 supercontinent upwelling:** separate mechanisms, not merged. R24's upwelling is a
  degree-1 flow under the current or last supercontinent that drives dispersal. R11's plumes
  come from a fixed, seed-derived pair of antipodal generation zones (LLSVP edges) on their
  own schedule. Plumes do not gather under supercontinents and the upwelling does not
  trigger LIPs. On Earth, breakup LIPs such as CAMP are linked to supercontinents. R19's
  degree-2 upwellings could tie one generation zone to the supercontinent upwelling later.

## Record (non-blocking)
- LIP rate, 8 seeds, Standard, 100–3000 Myr: 5.3–6.1 per 100 Myr (mean ≈ 5.6, one per
  ≈ 18 Myr); large LIPs (≥ 10⁶ km³) 3.1–4.0 per 100 Myr (one per ≈ 25–32 Myr; Earth ≈ one
  per 20–30 Myr). Active plumes median 8–9; volume span 1.9 decades
  (2 × 10⁵ – 1.7 × 10⁷ km³); generation-zone head share 0.65–0.74.
- Supercontinent cadence (`supercontinent_cycle`, 8 seeds, 3000 Myr), master 0.16.7 → R11:
  assemblies 1.00 → 0.83 per Gyr per seed, mean tenure 120 → 160 Myr, mean spacing 544 →
  1001 Myr, min spacing 170 → 250 Myr, share assembled 0.120 → 0.133, dispersed fatness min
  0.301 → 0.317 (Earth: assembly every 500–700 Myr, assembled 100–200 Myr).

## Resolved: `landforms::tests::capped_and_local`
On the rebased branch (Draft world `ridge-9`) cell 22614 rose 542 → 567 m outside every
process domain. `ice::run` aggrades outwash on the order-4 trunk cell 24321 by 24.6 m
(541.98 → 566.57). That cell is the outlet of a nine-cell tributary flat at ≈ 542 m, and
`basins::resolve` fills the flat behind the new dam to the spill level. The test allowed only
two cells of spill-over behind new dams.

Owner decision: the test's domain accepts basin fill behind any dam a process created, at any
size; the physics stays. Implemented as:
- `basins::resolve` returns `Depressions { lakes, fills }`. Each `BasinFill` is a cell the pass
  filled plus the spill outlet of its basin (the first cell outside the depression on the flood
  path). `Landforms::basin_fills` carries the record. Elevations are unchanged (goldens and
  wasm parity match 0.16.8).
- `capped_and_local` adds a filled cell to the allowed domain when its spill outlet was raised
  (final elevation above the pre-stage elevation). The check is applied after the two-ring
  spill-over expansion, so it doesn't widen anything else. On ridge-9 it accepts 71 of the 99
  filled cells, among them the flat behind outlet 24321. Fills behind outlets that were not
  raised, and every other change outside the process domains, still fail.

## Record (0.16.8, non-blocking)
Relief gate (`PREVIEW_TERRAIN_ONLY=1` first `[profile]` line; full-run `[final]`):

| Seed | 0–100 km | 100–300 km | 300–700 km | > 1500 km | interior ≥ 1500 m | `[final]` land, median, max, ≥ 2000 m |
|---|---|---|---|---|---|---|
| terraforge | 269 m | 783 m | 887 m | 992 m | 6.5 % | 28.1 %, 581 m, 5806 m, 3.9 % |
| alpha | 284 m | 1005 m | 1180 m | 705 m | 9.4 % | 25.5 %, 491 m, 5574 m, 10.7 % |
| kepler | 180 m | 500 m | 625 m | 680 m | 3.6 % | 22.3 %, 302 m, 4527 m, 3.2 % |
| beta | 261 m | 911 m | 1111 m | 724 m | 6.5 % | 26.4 %, 500 m, 6433 m, 7.6 % |

Gate shortfalls: kepler coast band 180 m (< 250) and kepler, terraforge and alpha peaks under
6 km (4.5, 5.8, 5.6 km).

R7 scorecard (70 metrics, Standard), aggregate (pass/warn/fail), hard failures 0 everywhere:
- 400 Myr: terraforge 0.831 (55/13/2), alpha 0.951 (59/11/0), kepler 0.790 (51/18/1),
  beta 0.849 (52/17/1); mean 0.855. Fails: land ≥ 3 km on terraforge (0.97 %) and kepler
  (0.51 %); ice-covered land on terraforge (35.1 %) and beta (38.2 %).
- 2000 Myr: terraforge 0.808 (48/21/1, Köppen L1 57 pts), alpha 0.872 (53/17/0).

## Left / for the owner
- Coordinator: merge after CI.
- Post-train recalibration: R13 `PLUME_REF` ≈ 0.55 (measured mean above).
- R19 should replace `pgz_centres` with its degree-2 upwellings.

## Commands
```
CARGO_BUILD_JOBS=2 cargo test -p terraforge-worldcore --release --lib volcanism
TERRAFORGE_BLESS=1 cargo test -p terraforge-worldcore --release --test golden
cargo test -p terraforge-worldcore --release --lib calibration -- --ignored --nocapture
cargo run -p terraforge-worldcore --release --example supercontinent_cycle
cargo run -p terraforge-worldcore --release --example scorecard -- terraforge,alpha,kepler,beta standard 400 out.md
```
