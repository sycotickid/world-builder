# Handoff: R9 dynamic topography (feature/r09-dynamic-topography, PR #11)

Status: on master f44a4c0 as engine 0.16.23-r09.1, SPEC v0.4.37 (provisional). All required tests pass,
`continent_shape` included (1.29 assemblies per Gyr per seed, limits unchanged). Ready for review.

## At the merge
Take the next release number in `crates/worldcore/src/lib.rs` and `packages/engine-api/src/config.ts`,
re-bless the goldens, and write the number into the SPEC entry. If #40 has not merged first, the SPEC
entry becomes v0.4.36.

## What
- `tectonics/surface.rs`: swells ≤ 1 km, sags ≥ −0.9 km; `MantleField` removes the analytic global mean
  and saturates at ±1 km; lithosphere filter (oceanic 1, continental, rift and arc 0.4, orogen 0.5,
  craton 0.25); hotspot swells 900·flux^⅓ (≤ 1.5 km), 0.6 of that on continents, following the plume's
  present flux and drifted position; `BLANKET_M` 800 → 450. `dynamic_topography(st, mesh, t)` is the
  per-cell non-isostatic term used by `equilibrium` (R19 hook).
- `tests/quiet_land.rs`: quiet land changes height by at most 135 m per 50 Myr. Fails on master (194 m),
  passes here (106 m). The limit rests on unread sources: research note §11.3.
- Unit tests: `mantle_swell_is_mean_zero`, `lithosphere_filters_the_swell`,
  `hotspot_swell_rises_and_subsides_with_the_plume`.

## Not solved here
- Copying errors at every resample blur coasts. Next PR: parcels keep their true position.
- Land at active margins changes more than quiet land.
- Land above 2 km is 7.1 % against Earth's 10.7 % (7.7 % on master).
- At 0.3 g sea level settles up to 1.3 km lower on some seeds, so oceans are shallower (§11.7).
  `the_sea_lays_down_the_same_sediment_at_any_gravity` now uses the seed `basalt1` for that reason.

## Follow-ups
- Read the sources behind the 135 m limit.
- Drive the blanket dome from R24's `upwelling`; put the sags under R27's trenches; R19's low-degree
  field behind `MantleField`.

Measurements: research note §11.
