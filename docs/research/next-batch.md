# Next research batch: R8+R16, R9, R10, R11, R18, R19, R20, R21 — plan and priorities

Status: plan (Dec 2026). One design note per feature; each is implementation-ready (physics with
citations, exact code locations, determinism, scorecard targets, tests, risks). Each feature goes
on its own branch as a PR and is **never merged** until the owner reviews it.

| Feature | Note | Branch | ENGINE | Effort |
|---|---|---|---|---|
| R8 + R16 GDH1 depth, eustasy, shelf break | [r08-r16-eustasy-ocean-depth-shelf.md](r08-r16-eustasy-ocean-depth-shelf.md) | `feature/r8-r16-ocean-depth-eustasy` | 0.15.8 | M |
| R9 dynamic topography and blanketing | [r09-dynamic-topography.md](r09-dynamic-topography.md) | `feature/r9-dynamic-topography` | 0.15.9 | S |
| R10 plate speeds, √age slab pull, seafloor age | [r10-plate-speeds-seafloor-age.md](r10-plate-speeds-seafloor-age.md) | `feature/r10-plate-speeds` | 0.15.10 | S |
| R11 plume lifecycles and LIP cadence | [r11-plume-lifecycles.md](r11-plume-lifecycles.md) | `feature/r11-plume-lifecycles` | 0.15.11 | S |
| R18 erosion calibration, uplift decay | [r18-erosion-calibration-uplift-decay.md](r18-erosion-calibration-uplift-decay.md) | `feature/r18-erosion-calibration` | 0.15.18 | S–M |
| R19 degree-1/degree-2 mantle modes | [r19-mantle-convection.md](r19-mantle-convection.md) | `feature/r19-mantle-modes` | 0.15.19 | M |
| R20 variable-Te flexure | [r20-flexure.md](r20-flexure.md) | `feature/r20-flexure` | 0.15.20 | L |
| R21 McKenzie post-rift subsidence | [r21-mckenzie-subsidence.md](r21-mckenzie-subsidence.md) | `feature/r21-post-rift-subsidence` | 0.15.21 | S–M |

ENGINE patch numbers follow the existing convention (R12 → 0.15.12, R13 → 0.15.13); reconcile when
the owner merges.

## Preconditions
- Start all of these **after** `wip/continent-fix` (0.14.0) and `wip/worldcore-audit-fixes`
  (0.14.1) merge. The continent fix rewrites `advect`, `regularize`, `rift_continent` and the
  continental relaxation block in `tectonics/sim.rs`; the audit branch adds
  `crates/worldcore/src/consts.rs` (`SHELF_BREAK_M = 130`, `WAVE_BASE_M = 80`).
- R7 (PR #1, scorecard) should be on master first: every note scores itself with
  `crates/worldcore/src/scorecard.rs` and extends `HistoryTrace`.
- Each PR re-runs the scorecard (4 seeds at 400 Myr; terraforge and alpha at 2000 Myr), the relief
  gate (`examples/preview`), `tests/continent_shape.rs`, the goldens and all required checks, and
  puts before/after tables in the PR body.

## What the scorecard says (R7, engine 0.13.1)
- **Fails on every seed:** ocean depth W₁ (1.1–1.4 km); warns on every seed: mean ocean depth
  (4.8–5.1 km vs 3.69), shelf share (2.0–2.7 % vs 4.7 %). → R8 + R16.
- **Long-run hypsometry (2000 Myr):** mean land 1.2–1.26 km (797), land ≥ 1 km 47–48 % (26 %),
  150–500 km band 1.57–1.67 km (746 m), relief > 1 km 23–28 % (8 %). The code review in the R18
  note finds a crust **source**: margin relaxation regrows eroded crust within 18 Myr, while the
  eroded rock stays on the continents as sediment that lifts the surface 2× more per metre than
  rock. → R18 (with R9 removing non-isostatic continental swells).
- **Unmeasured:** seafloor age, plate speeds, LIP cadence, supercontinent cycle. → diagnostics in
  R10, R11, R19.

## Priority order
1. **R8 + R16** — the only metric failing on all seeds, plus two warnings on all seeds; effort M.
   Ships a diagnostic first (ocean-depth decomposition). Contains one owner decision (eustasy mode)
   and one optional commit for the owner (continental crust fraction 0.35 → 0.40).
2. **R18** — the owner's explicit long-run complaint; five metrics out of band at 2000 Myr; effort
   S–M. Its first commit is a mass ledger that measures the regrowth term.
3. **R10** — cheap; its seafloor-age diagnostics validate R8 (age distribution drives ocean depth),
   and triangular initial ages shallow the ocean further.
4. **R9** — cheap; removes non-physical continental swells and makes the swell field mean-zero so
   R8's free eustasy is not biased. Calibrate together with R18's long-run numbers.
5. **R11** — cheap and isolated; long histories get LIPs throughout (and CO₂ pulses for R13).
6. **R21** — after R8+R16 and R18; replaces the hand-set margin ramp with rift history and adds
   thermal sag; helps shelves.
7. **R19** — after R9, R10, R11 (it replaces the OU drive, the blob field and seed-time plume
   zones); gives an emergent supercontinent cycle.
8. **R20** — P2 and resolution-limited at the Draft history spacing (α ≈ 0.4–1.8 cells); last.

## Parallel work: file ownership
Research PRs are never merged together, so "parallel" means: the branches can be built at the same
time and the owner can merge them in any order with only mechanical conflicts. Every PR also
touches `lib.rs`/`config.ts` (ENGINE_VERSION), `tests/golden/hashes.txt` and the SPEC changelog;
those conflicts are always resolved by re-blessing at merge time.

| Feature | Owns (functions / regions) | Shares with |
|---|---|---|
| R8+R16 | `sim.rs::isostasy` (oceanic branch), `sim.rs::margin_target` (table), `surface.rs::local_eq` → new `sediment_lift`, `surface.rs::solve_sea_level`, marine-deposition loops in `surface.rs::step`, `terrain.rs` trench term, scorecard ocean/shelf metrics | R18 (`surface.rs::step`, other region), R21 (`local_eq`) |
| R9 | `surface.rs::blobs`, `mantle_topo`, `BLANKET_M`, blanket line in `equilibrium` | R19, R20 (`equilibrium`) |
| R10 | `sim.rs::update_kinematics` (cap, slab weight), `init.rs` ocean ages, scorecard seafloor/plate metrics | R19 (`update_kinematics`) |
| R11 | `volcanism.rs::plumes`, `active_hotspots`, `Plume`; `init.rs` hotspot list; new event kind | R19 (PGZ hook) |
| R18 | `sim.rs` continental relaxation rule, `surface.rs::step` erosion/routing constants, burial-to-crust in `surface.rs`/`strata.rs`, scorecard ledger metrics | R8 (`surface.rs::step`), R21 (relaxation block) |
| R19 | new `tectonics/mantle.rs`; `update_kinematics` drive; rift hazard; swell and PGZ hooks | R9, R10, R11 |
| R20 | new `tectonics/flexure.rs`; flexure block of `equilibrium` | R9 |
| R21 | `SimState`/`CrustRef` fields, `advect`/`resample`/`write_back`, rift thinning, `local_eq` → new `thermal_uplift`, relaxation block | R8, R18 |

**Wave 1 (start together):** R8+R16, R18, R10, R11, R9. R8 and R18 both edit `surface.rs::step` and
`sim.rs` but in disjoint regions (marine deposition / sea level vs erosion / relaxation rule); the
notes split the shared lines on purpose (R8 owns `sediment_lift`, R18 owns the relaxation rule,
R16 only the `margin_target` table). On the 4-core machine, run at most two compiling at once; give
R8+R16 and R18 the cores first.

**Wave 2:** R21, stacked on R18 (PR base = R18's branch) if R18 is still open, so its diff shows
only R21's changes.

**Wave 3:** R19, stacked on R10 (or on master if the owner merged R9/R10/R11).

**Wave 4:** R20.

## Scorecard extensions shared by several PRs
R8, R10, R11 and R18 each add diagnostics to `scorecard.rs` (`HistoryTrace` and new metrics). They
are pure diagnostics with no effect on world output. **Owner decision:** allow one small
"scorecard diagnostics" PR (seafloor age, plate speeds, sea-level range, denudation ledger, plume
counts) to merge to master as an R7 follow-up, so the feature PRs stop conflicting in
`scorecard.rs` and each reports against the same baseline. Without that, each PR appends its
metrics in its own function and the owner resolves list conflicts at merge.

## Owner decisions collected from the notes
1. Eustasy mode (R8): A — free within ±300 m with a 250 Myr re-anchor, finished map keeps the
   configured ocean fraction (recommended); or B — ocean fraction means "at the start of history".
2. Default continental crust fraction 0.35 → 0.40 (R8, separate commit): needed to reach the
   mean-ocean-depth good band; changes every default world.
3. Whether the shared scorecard-diagnostics PR may merge to master.
4. Whether the scorecard's relief profile should get an ice-free Earth reference (R9 risk: ETOPO's
   Antarctic ice surface inflates Earth's > 500 km interior mean from ≈ 830 m to 1025 m).

## Interactions with open PRs
- **PR #2 (R13 carbon + R17 planet age):** R8 (land area), R10 (ridge production), R11 (plume and
  LIP outgassing) and R18 (erosion supply) all change carbon-cycle inputs. Recalibrate R13's
  `*_REF` constants after whichever of them the owner merges. R11 uses R17's `secular::vigour` to
  thin plume births if PR #2 is merged first.
- **PR #3 (R12 climate), PR #4 (R14 rivers-first detail):** no overlap with these files.
