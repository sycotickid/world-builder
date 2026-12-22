# Integration audit 4: how the 0.16.x merges interact

Scope: the plate step (`crates/worldcore/src/tectonics/`: `sim`, `volcanism`, `carbon`, `secular`,
`surface`), the climate EBM and quick climate (`climate/`), and the hydrology water balance
(`hydro/water.rs`), read for interactions between the features merged in quick succession since 0.15.x:
R18, R23, R24 + R8, R26, R14, R13 + R17, R27, R10, R11, R12, R12b, the eruption-age fix and R12c.
Base: `origin/master` bc120e9, engine 0.16.12. Branch: `feature/audit-4-integration`, released as
engine 0.16.13. Line numbers refer to this branch.

Findings are numbered INT4-NN in three groups:

- **Fixed:** in this branch, with tests. Default output is unchanged (same golden hashes); histories
  with a non-default `stepMyr` change, hence the version bump.
- **Held back:** clear bugs whose fixes change default output. They are written and tested on
  `feature/audit-4-substep-rates`, but that branch fails the required `continent_shape` test (see
  below), so they are not in this PR.
- **Owner items:** design or calibration questions, unchanged.

## Sanity runs

`examples/longrun` (3000 Myr, every 250 Myr) and `examples/supercontinent_cycle` (3000 Myr, every
10 Myr) on terraforge, alpha, kepler and beta, on master (0.16.12) and on the full fix set (all fixed
and held-back findings). No NaN or infinite value, no explosion, no stuck state: continental crust area
stays at 0.348–0.354 of the sphere, land 0.20–0.31, largest-landmass core fraction 0.65–0.88, 10–16 live
plates, events of every kind through 3 Gyr. The fixes in this PR leave default output bit-identical, so
master's numbers stand for it.

| 3 Gyr, 4 seeds | assemblies per Gyr per seed | mean tenure | mean spacing | share assembled | dispersed fatness min |
|---|---|---|---|---|---|
| master 0.16.12 | 1.00 | 135 Myr | 1099 Myr | 0.135 | 0.297 |
| full fix set | 1.17 | 201 Myr | 1082 Myr | 0.234 | 0.347 |

## Fixed

**INT4-01 Volcanic activity threshold was per step** (`tectonics/volcanism.rs:126`, `:681`, `:738`).
`ACTIVE_M = 10 m` erupted in a step restarted a parcel's eruption clock, and the eruption-age fix
(0.16.11) reused it for spill onto flanks. At a 0.5 Myr step that meant 20 m/Myr; at 10 Myr, 1 m/Myr.
It is now `ACTIVE_RATE = 5 m/Myr` × the step, identical at the default 2 Myr. Test:
`activity_threshold_is_a_rate`.

**INT4-02 Smoothed uplift memory was per step** (`tectonics/sim.rs:315`, `:1420`). `uplift` kept 0.6 of
its value per step; it now keeps 0.6 per 2 Myr, with weights bit-identical to the old ones at 2 Myr.
Test: `uplift_memory_is_set_in_myr`.

**INT4-03 Stale EBM heat capacity** (`climate/ebm.rs`). R12c replaced the fixed 40 m ocean heat capacity
with the seasonal mixed layer; `heat_capacity()` and `C_OCEAN` were left public and unused. Removed.

**INT4-04 SPEC drift** (`docs/SPEC.md` §6.2). The body did not describe R27's trench kinematics, flat
slabs, retroarc shortening and back-arc extension (only the changelog did); step 7 called the
post-rift and new-plate boosts "collision boosts" (a collision zeroes them); step 6 described the
per-step activity threshold. Updated.

## Held back (fix ready, blocked by `continent_shape`)

`feature/audit-4-substep-rates` holds INT4-01 … INT4-03 plus the four fixes below, with tests
(`collisions_do_not_depend_on_the_substep_count`, `spill_keeps_the_edifice_composition`,
`back_arc_spreading_makes_bare_floor`). On it, `tests/continent_shape.rs` fails: terraforge's worst
`core_frac` at 1000/2000/3000 Myr is 0.696 against the 0.70 floor. Without INT4-05 it still fails at
0.6989. The test checks one seed, and the metric is chaotic at that level:

| core_frac at 1000 / 2000 / 3000 Myr | terraforge | alpha | kepler | beta | 4-seed mean |
|---|---|---|---|---|---|
| master | 0.750 / 0.726 / 0.736 | 0.753 / 0.660 / 0.656 | 0.705 / 0.686 / 0.709 | 0.732 / 0.751 / 0.656 | 0.735 / 0.706 / 0.689 |
| full fix set | 0.740 / 0.696 / 0.696 | 0.732 / 0.712 / 0.704 | 0.767 / 0.715 / 0.749 | 0.669 / 0.660 / 0.651 | 0.727 / 0.696 / 0.700 |

On master three of the four seeds already dip below 0.70; only the tested seed passes. The owner's R9
decision (multi-seed mean) would make the test robust, but with these seeds the mean is near 0.70 on
both master and the fix set. The test was not loosened. These fixes should land with or after R9.

**INT4-05 Collision stacking and suture contact depend on the substep count of the fastest plate**
(`tectonics/sim.rs:614`, `:1025`, `:1093`, `:2217`). `SimState::step` splits a step into
`nsub = ceil(max ω · dt / 0.7 spacing)` advection substeps, set by the fastest live plate anywhere on
the globe. Each substep re-copies crust from the Lagrangian reference, so the collision stacking
`0.012 · h · thick` (h = dt / nsub) does not add up across substeps: a step stacks 1/nsub of the
intended crust. The suture contact, in contrast, adds the overlap area on every substep, so it grows
nsub× as fast, and then decays by a fixed 0.85 per step. A probe over 2000 Myr on the four seeds found
nsub = 3 in 95–96 % of steps, 2 in ≈ 1 % and 7 or more in 2–3 % (the steps after a microplate is born
spinning at 15–40 cm/yr, see INT4-09). So collisions in fast-plate epochs weld early and stack little,
and the rates move whenever R10's speed limits or R26/R27's forces change plate speeds. The fix stacks
once per step at 0.4 %/Myr of the underthrust crust, and the contact gains 1.5 × the overlap area per
Myr and keeps 85 % per 2 Myr: the values the 3-substep norm gave, without the dependence. Relief gate
(400 Myr, terrain only) master → full fix set:

| seed | coast 0–100 km | land ≥ 2000 m | highest |
|---|---|---|---|
| terraforge | 269 → 270 m | 4.9 → 4.9 % | 6953 → 6953 m |
| alpha | 212 → 274 m | 7.9 → 14.6 % | 7995 → 8199 m |
| kepler | 180 → 190 m | 4.4 → 5.7 % | 6522 → 6087 m |
| beta | 267 → 278 m | 9.0 → 11.7 % | 8789 → 7076 m |

Interiors stay higher than the coast on every seed; kepler's coast is below the 250 m floor on both.

**INT4-06 Spill off an overfull edifice loses its silicic share** (`tectonics/volcanism.rs:715`, `:738`).
The edifice's silicic part is scaled down with the excess, but the flanks receive the spill as pure
basalt: a rhyolite caldera's overflow turns into basalt and the silicic volume vanishes.

**INT4-07 Back-arc spreading keeps the old floor's cover** (`tectonics/sim.rs:1829`). R27 renews ocean
floor behind intra-oceanic arcs by resetting age and thickness only, so the "new" floor keeps the
pelagic clay and ooze (R8/R16) and any volcanic pile (R11) of the floor it replaces, unlike new ridge
floor. The fix also clears sediment, strata, exhumation and the pile.

**INT4-08 Flood lava vanishes when its crust stops being continental in the same step**
(`tectonics/volcanism.rs:720`, `tectonics/surface.rs:800`). `volcanism::step` (inside `interact`)
routes continental flood basalt to `basalt_pending`, but `lose_crust`, the over-thinned-rift rule
(`sim.rs:1412`) and `regularize` run before `surface::step`, which lays the basalt only on continental
crust. Lava of a rift that became ocean floor, or of a drowned spur, is dropped. The fix keeps it as
volcanic pile.

## Owner items (unchanged)

**INT4-09 New microplates bypass R10's speed caps for one step** (`tectonics/sim.rs:2395`). A
microplate is born in `plate_events` with a spin of 15–40 cm/yr (and a subduction-start plate with a
3–6 cm/yr boost), after `update_kinematics` has capped every plate, so it advects one full step
uncapped. This is what drives the steps with 7 or more substeps (2–3 % of steps). Question: should a
newborn plate obey the caps at birth?

**INT4-10 Carbon `*_REF` calibration is stale** (`tectonics/carbon.rs:69-80`). Owner decision: recalibrate
after the open PRs merge. Measured on the full fix set (`carbon::tests::calibration`, Draft, 4 seeds,
60–600 Myr, means; reference in brackets): ridge 0.00748 (0.01331, −44 %), arc 0.955 (1.078, −11 %),
plume 0.536, median 0.270 (0.219, +145 %, R11 heads), rift 0.0512 (0.01237, +314 %), orogen 0.00828
(0.00815), denudation 22.8 m/Myr (17.98), land weathering at 280 ppm 0.00700 (0.00635). Mean CO₂
350 ppm, median 322, for a 280 ppm setting; the rift source reaches its cap of 8 at times. The rift jump
is mostly R27: back-arc extension turns crust into `Rift`, which erupts at the continental-rift rate and
outgasses as a rift. Question for the recalibration: should back-arc rift crust count as a rift source?

**INT4-11 Outgassing is attributed by the pile's dominant source, not the source of the current flux**
(`tectonics/carbon.rs:207-216`). `Volc::source` names whatever built most of the pile; a plume tail
erupting onto an old arc pile counts as arc outgassing until it builds 30 % of the pile. The shares
differ (arc 0.35, plume 0.1), so this matters. Tracking the recent flux per source would fix it, at the
cost of state per parcel.

**INT4-12 Arc piles may be counted twice in elevation** (`tectonics/volcanism.rs:671`,
`tectonics/surface.rs:285`). Arc growth in `interact` thickens the crust for arc magmatism, and the arc's
eruptions also build a volcanic pile that the surface stands on as a load. The code acknowledges the
double count only at maturation (an extinct arc pile is not added to the crust). Question: is the arc
pile part of the arc growth (then it should not load the surface), or extra?

**INT4-13 Two runoff models** (`tectonics/carbon.rs:172`, `hydro/water.rs:62`). The weathering sink uses
its own `P² / (P + 1500)` runoff; the hydrology uses the R15 Budyko–Fu curve with Thornthwaite PET.
`W_LAND_REF` is calibrated against the former, so switching belongs with INT4-10.

**INT4-14 Mantle-heat scaling of plume crust and arc CO₂** (`tectonics/sim.rs:1324`,
`tectonics/carbon.rs:231`). The plume root under a continent thickens at `0.05 · dt · min(env, 2)` with
no mantle-heat factor, while plume eruptions in `volcanism` scale by √mantle heat (aged by secular
cooling). Arc CO₂ also scales with the secular `degas` melt factor, although arc carbon is mostly
slab-derived.

**INT4-15 Suture test compares unlike quantities** (`tectonics/sim.rs:2145`). `spreading_area > contact`
compares an instantaneous boundary area with the contact, a decaying sum (≈ 6.7× the steady overlap
area per substep, × nsub today). Kept as calibrated.

**INT4-16 Remaining step-count cadences** (`tectonics/sim.rs:225`, `:1543`). Resampling every 5 steps and
the shard-drowning check every 5 steps follow the step count. Numerical only at the default step; listed
for completeness.

## Determinism

No `HashMap`/`HashSet`, no std transcendental calls (only `sqrt`, which is exact), no non-counter RNG,
and no parallel float reductions in the audited code; per-plate and per-pair maps are `BTreeMap`; the
`Instant` uses are in tests.
