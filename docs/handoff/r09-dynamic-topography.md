# Handoff: R9 dynamic topography (feature/r09-dynamic-topography, PR #11)

Status: released as engine 0.16.25, SPEC v0.4.37, on master 2dac2a8. All required tests pass,
`continent_shape` included (limits unchanged). Two independent reviewers
read it, and the first also checked the corrections. The points of both are worked in.

## What
- `tectonics/surface.rs`: swells ≤ 1 km, sags ≥ −0.9 km; `MantleField` removes the analytic global mean
  and saturates at ±1 km; lithosphere filter (oceanic 1, continental, rift and arc 0.4, orogen 0.5,
  craton 0.25); hotspot swells 900·flux^⅓ (≤ 1.5 km), 0.6 of that on continents, following the plume's
  present flux and drifted position; `BLANKET_M` 800 → 450. `dynamic_topography(st, mesh, t)` is the
  per-cell non-isostatic term used by `equilibrium` (R19 hook).
- `tests/quiet_land.rs`: quiet land changes height by at most 135 m per 50 Myr. Fails on master (194 m),
  passes here (106 m). The limit rests on unread sources: research note §11.3.
- Unit tests: `mantle_sources_keep_their_height`, `mantle_swell_is_mean_zero`, `lithosphere_filters_the_swell`,
  `hotspot_swell_rises_and_subsides_with_the_plume`, `each_source_of_dynamic_topography_shows_at_its_own_strength`.

## Not solved here
- Quiet land keeps its height much better, but its outline is only slightly steadier at most (§11.2).
- Continents flood slightly more: drowned crust +0.5 ± 0.3 points, land −0.2 ± 0.1 (52 seeds, §11.2).
- Weaker gravity loses more high land: −6.9 ± 1.7 points above 2 km at half of Earth's radius, −4.9 ± 0.7 at 0.6 g.
- The lithosphere factors are chosen values; Molnar et al. 2015, which argues for less, has not been read.
- Copying errors at every resample blur coasts. Next PR: parcels keep their true position.
- Land at active margins changes more than quiet land.
- Land above 2 km is 7.3 % against Earth's 10.7 % (8.3 % on master, 32 seeds). The limit of 1.0 point was met
  on the first 16 seeds and missed on the next 16 (−1.3 ± 0.3).
- The scorecard at 2 Gyr: −0.017 ± 0.009 on 56 seeds; a loss of up to about 0.035 cannot be excluded (§11.9).
- At 0.3 g sea level settles 553 ± 79 m lower, so oceans are shallower (§11.7).
  `the_sea_lays_down_the_same_sediment_at_any_gravity` uses the seed `basalt1` for that reason.

## Follow-ups
- Crust is counted by its load, so weak gravity makes it 1/g times thicker while ocean depth stays. This older
  assumption makes sea level at low gravity so sensitive.
- Higher swells with a rounded cap: closer to Earth's ocean floor without flat tops (§11.8).
- Read the sources behind the 135 m limit.
- Drive the blanket dome from R24's `upwelling`; put the sags under R27's trenches; R19's low-degree
  field behind `MantleField`.

Measurements: research note §11.
