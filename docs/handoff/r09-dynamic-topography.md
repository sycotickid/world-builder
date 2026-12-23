# Handoff: R9 dynamic topography (feature/r09-dynamic-topography, PR #11)

Status: rebased onto master be82dc5, engine 0.16.15, SPEC v0.4.27. **Not ready to merge alone: one
required test fails.** `continent_shape` measures 0.54 supercontinent assemblies per Gyr per seed against
its floor of 0.59 (13 in 24 seed-Gyr; 15 would pass). The test is unchanged.

## Decision needed
Merge R28 (PR #24, mantle flow toward past subduction) before R9, or both together. R28 on top of R9
gives 1.25 per Gyr per seed on the test's seeds in a scratch build. Evidence: research note §10.4.

## What
- `tectonics/surface.rs`: swells ≤ 1 km, sags ≥ −0.9 km; `MantleField` removes the analytic global mean
  and saturates at ±1 km; lithosphere filter (oceanic 1, continental, rift and arc 0.4, orogen 0.5,
  craton 0.25); hotspot swells 900·flux^⅓ (≤ 1.5 km), 0.6 of that on continents, following the plume's
  present flux and drifted position; `BLANKET_M` 800 → 450. `dynamic_topography(st, mesh, t)` is the
  per-cell non-isostatic term used by `equilibrium` (R19 hook).
- Tests: `mantle_swell_is_mean_zero`, `lithosphere_filters_the_swell`,
  `hotspot_swell_rises_and_subsides_with_the_plume`.

## The two earlier failures
- `magmatism_builds_piles_and_age_progressive_tracks` passes unchanged. Master's eruption-clock fix
  (0.16.11) removed the cause.
- `continent_shape` compactness passes on master's eight-seed test; the cadence check now fails.

## Follow-ups
- Re-run `continent_shape` once R28 is in.
- Drive the blanket dome from R24's `upwelling`; put the sags under R27's trenches; R19's low-degree
  field behind `MantleField`.
- About 2 in 100 000 volcanic piles over 300 m thick still read as never erupted, because they grew more
  slowly than the activity rate (master too).

Checks, measurements and the record-only gates: research note §10 and the PR body.
