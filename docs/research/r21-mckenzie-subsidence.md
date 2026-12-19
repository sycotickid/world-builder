# R21: McKenzie stretching and post-rift thermal subsidence — design note

Status: implementation-ready design (Dec 2026). Branch `feature/r21-post-rift-subsidence`,
`ENGINE_VERSION` 0.15.21. Effort S–M. Do it **after** R8+R16 and R18: it adds a term next to the
sediment helper R8 introduces in `surface.rs::local_eq`, and it uses the margin-relaxation rule
R18 rewrites. Never merge; the owner reviews.

## 1. Problem
- Rifting (`sim.rs`: `Rift` crust thins until breakup; `rift_continent`, `rift_ocean`) thins the
  crust, and Airy isostasy (`isostasy()`) gives the **full, final** crustal subsidence at once.
- There is no thermal state: a fresh rift is not buoyed by hot asthenosphere, and an old margin
  does not keep subsiding for ≈ 100 Myr afterwards.
- Passive margins are instead shaped by a hand-set ramp (`margin_target`: 30.8 km at hop 1 rising
  to 36.9 km inland) plus 18 Myr relaxation toward it.
- Consequences: no thermal sag basins, no slowly deepening margins that trap thick sediment
  wedges, and shelves whose depth comes from a table rather than from rift history.

## 2. Physics
- **Uniform stretching** (McKenzie 1978, *EPSL* 40:25,
  [doi:10.1016/0012-821X(78)90071-7](https://doi.org/10.1016/0012-821X(78)90071-7)): stretching
  by β thins crust and lithosphere by 1/β and raises hot asthenosphere.
  - Initial (syn-rift) subsidence S_i depends on tc/a; for tc = 35 km, a = 125 km, β = 2 it is
    ≈ 2 km water-loaded.
  - Thermal subsidence: `S(t) = E₀ · (β/π) · sin(π/β) · (1 − e^(−t/τ))`, with
    `E₀ = 4 a ρm α Tm / (π² (ρm − ρw)) ≈ 3.2 km` (water-loaded) and `τ = a²/(π²κ) ≈ 50–63 Myr`.
  - β = 2 adds ≈ 2.0 km of thermal subsidence over ≈ 100–200 Myr; sediment loading amplifies the
    total 2–3×.
- **Consistency with the ocean:** as β → ∞, (β/π)sin(π/β) → 1 and S → E₀ ≈ 3.2 km, the same order
  as the ridge-to-old-floor subsidence of GDH1 (5651 − 2600 ≈ 3.05 km). The continental and
  oceanic thermal models meet at the continent–ocean transition.
- **Finite rifting duration** (Jarvis & McKenzie 1980, *EPSL* 48:42): if stretching lasts longer
  than ≈ 20 Myr, part of the thermal subsidence happens during rifting. Our rifts last tens of Myr
  (thinning ≈ 1.5 km/Myr), so start the thermal clock at the onset and let it run.
- Also: Royden & Keen 1980 (*EPSL* 51:343, depth-dependent stretching); Steckler & Watts 1978
  (*EPSL* 41:1, Atlantic margin subsidence).
- **Air-loaded equivalent:** our continental raw datum is air-loaded. Convert water-loaded
  subsidence by (ρm − ρw)/ρm ≈ 0.69 for cells that end up above sea level; for submerged cells use
  the water-loaded value. Use the crust-type rule from R8 (continental crust → air-loaded factor
  0.69 applied once; the sea-level-dependent amplification is left to the loads).

## 3. Design

### 3.1 State (advected with the crust)
Add two per-cell f32 fields to `SimState`, `CrustRef` and every path that moves crust properties:
`write_back`, `advect` (gap cells: copy from the source parcel; new ocean: β = ∞ is not stored,
oceanic cells use GDH1), `resample`, and `upsample.rs` (barycentric for β, nearest for the clock):
- `beta`: cumulative stretching factor, 1.0 for unstretched crust;
- `rift_myr`: time since stretching started (or `f32::INFINITY` if never rifted).
The continent-fix branch rewrote `advect`; base on master after it merges to avoid replaying those
hunks.

### 3.2 Recording β
- Where `Rift` crust thins (the rift thinning step in `sim.rs` and breakup in `rift_continent`),
  multiply `beta *= th_before / th_after` and set `rift_myr = 0` at onset (when β first exceeds
  1.05).
- When a rift fails or matures into continental crust (`Rift → Continental`, the `dt/40` hash
  rule), keep β and let `rift_myr` keep ageing.
- Collision or thickening (`th` rising) divides β back toward 1 (`beta = max(1, beta·th_before/th_after)`),
  so sutured margins lose their thermal anomaly.

### 3.3 Thermal buoyancy term (`surface.rs::local_eq`)
Add to continental cells:
`U_th = 0.69 · E₀ · (β/π)·sin(π/β) · e^(−t/τ)` with E₀ = 3200 m, τ = 62.8 Myr (Parsons & Sclater),
`t = rift_myr`. The Airy term already gives the long-term subsidence of the thinned crust; this
term holds the margin up while the lithosphere is hot and lets it sink with τ, which is
equivalent to McKenzie's thermal subsidence. Put it in its own helper `thermal_uplift(st, c)` so
it does not touch R8's `sediment_lift`.

### 3.4 Margins from rift history instead of the ramp
- With β recorded, the passive-margin profile no longer needs to be imposed. In the relaxation
  block (as rewritten by R18: downward-only), drop the hop-based target for cells with β > 1.2 and
  let their thickness stay what rifting left. Keep `margin_target` for margins that never rifted
  (initial continents, accreted margins), so default worlds at t = 0 still have shelves.
- Coordinate with R16 (R8's PR), which flattens hops 1–2 of `margin_target`.

## 4. Determinism
- No randomness. β and the clock are updated in existing sequential loops; advection and
  resampling copy them along existing source maps (cell-id tie-breaks unchanged).
- `crate::math::sin`, `exp`. Output changes: `ENGINE_VERSION` 0.15.21, re-bless goldens.

## 5. Metrics and targets
- **Margin subsidence:** a margin rifted with β = 2–4 subsides 2–4 km (water-loaded, with
  sediment) within 100 Myr of breakup. New trace metric: mean thermal term on margins aged
  50–150 Myr.
- **Shelves:** `shelf_pct` and `shelf_width_km` (R7) move toward Earth (4.7 %, 56 km); expect
  +0.3 to +0.8 points of shelf share on worlds with young margins (after R8+R16).
- **Sediment:** passive-margin wedges thicker than 3 km exist on ≥ 3 of 4 seeds at 400 Myr.
- No regression: `land_pct`, continent-health gates, relief gate (coast 0–100 km 250–350 m).

## 6. Tests
- Unit: β = 2 gives thermal subsidence ≈ 0.69 × 2.04 km in the air-loaded datum as t → ∞, and
  half of it at t = τ·ln 2.
- Unit: β → large reproduces ≈ 0.69 × 3.2 km.
- Advection: β and `rift_myr` survive a resample bitwise for interior cells; gap cells take their
  source's values.
- History (Draft, 600 Myr, a seed with a breakup): margin cells' surface falls monotonically after
  breakup, ≈ 63 % of the thermal term gone by τ.
- Goldens, `continent_shape`, scorecard at 400 Myr.

## 7. Risks
- **Two new advected fields** (+320 KB at Draft) in the most delicate code path (advect/resample);
  the continent fix just stabilised it. Run `continent_shape` and the 3 Gyr `longrun` on 4 seeds.
- **Double counting** with the margin ramp if §3.4 is skipped: margins would sink twice. Implement
  §3.4 in the same commit.
- **Rift frequency:** the continent fix made rifting block-based and craton-aware; if rifts are
  rare, few cells carry β and the effect is small. That is fine physically.
