# R8 + R16: GDH1 ocean depth, physical eustasy and one shelf break — design note

Status: implementation-ready design (Dec 2026). Branch `feature/r8-r16-ocean-depth-eustasy`,
`ENGINE_VERSION` 0.15.8. Base it on master **after** `wip/continent-fix` (0.14.0) and
`wip/worldcore-audit-fixes` (0.14.1) merge. The audit branch adds `crates/worldcore/src/consts.rs`
(`SHELF_BREAK_M = 130`, `WAVE_BASE_M = 80`) and already points Phase F `hydro/erosion.rs` at them,
which is half of R16. Never merge; the owner reviews.

## 1. Why this is first

On the R7 scorecard (engine 0.13.1, Standard, 400 Myr, seeds terraforge/alpha/kepler/beta):

| Metric | Earth (ETOPO on mesh) | Good band | Seeds today | Status |
|---|---|---|---|---|
| `mean_ocean_depth_m` (hard) | 3687 m | 3292–4130 | 4784–5080 | warn on all 4 |
| `w1_ocean_m` | 0 | ≤ 250 m | 1098–1396 | **fail on all 4** |
| `shelf_pct` | 4.69 % | 2.93–7.51 | 2.00–2.73 | warn on all 4 |
| `shelf_width_km` | 55.7 km | 34.8–89.1 | 29.8–46.9 | warn on 1 |
| mean ocean depth at 2000 Myr | 3687 m | | 5331–5391 | warn |

The W₁ distance between two depth CDFs is at least the difference of their means, so the ocean
W₁ failure is almost entirely the ≈ 1.2 km mean offset. Fixing the mean fixes most of W₁.

## 2. Physics

### 2.1 Depth of oceanic lithosphere with age
- **Half-space cooling** (Turcotte & Oxburgh 1967; Davis & Lister 1974): d = d_r + c·√t with
  c ≈ 350 m/√Myr. It keeps deepening forever.
- **Parsons & Sclater (1977)** ([doi:10.1029/JB082i005p00803](https://doi.org/10.1029/JB082i005p00803)):
  d = 2500 + 350√t (t ≲ 70 Myr); d = 6400 − 3200·e^(−t/62.8) for old floor. A plate model: old
  floor flattens because the plate has a finite thickness (≈ 125 km).
- **GDH1, Stein & Stein (1992)** ([doi:10.1038/359123a0](https://doi.org/10.1038/359123a0)),
  a joint fit to depth and heat flow (plate 95 km thick, 1450 °C, α = 3.1 × 10⁻⁵ K⁻¹):
  - d = 2600 + 365·√t for t < 20 Myr;
  - d = 5651 − 2473·e^(−0.0278·t) for t ≥ 20 Myr.
  - The branches meet within 2 m at 20 Myr (4232 vs 4234 m). The coefficients are the commonly
    reproduced ones (sea-level-and-isostasy.md §3 says to verify them against the primary text).
- **Our curve** (`tectonics/sim.rs::isostasy`, oceanic branch): 2600 + 345√t up to 80 Myr, then
  +4 m/Myr linear, capped at 6500 m. Computed for this note:

  | Age (Myr) | 20 | 60 | 80 | 120 | 180 | 250 |
  |---|---|---|---|---|---|---|
  | Ours (m) | 4143 | 5272 | 5686 | 5846 | 6086 | 6366 |
  | GDH1 (m) | 4233 | 5185 | 5383 | 5563 | 5634 | 5649 |
  | Ours − GDH1 | −90 | +88 | +302 | +283 | +451 | +717 |

  Mean over a triangular age–area distribution with t_m = 180 Myr: ours 4935 m, GDH1 4844 m. For
  a rectangular 0–180 Myr distribution: ours 5340 m, GDH1 5153 m. The linear tail is what costs us
  on old floor, and the gap grows with the age of the oldest floor.

### 2.2 Why Earth's *mean* ocean depth is 3.69 km and not GDH1's 4.84 km
Earth's ocean (71 % of the surface) is not all age-controlled abyssal floor:
- **Submerged continental crust.** Continental crust covers ≈ 41 % of the surface (Cogley 1984,
  [doi:10.1029/RG022i002p00101](https://doi.org/10.1029/RG022i002p00101)) and land 29 %. So
  ≈ 12 % of the surface (≈ 17 % of the ocean) is shelf, slope and rise on continental crust, with a
  mean depth of roughly 1–1.5 km.
- **Sediment.** The depth–age curves use sediment-corrected basement depths. Real old floor carries
  hundreds of metres of pelagic and turbidite sediment (GlobSed, Straume et al. 2019, G³ 20:1756,
  doi:10.1029/2018GC008115 *(DOI to verify)*): several hundred metres on abyssal plains and more
  than 10 km on some margins. A sediment column s raises the seafloor by
  s·(ρm − ρs)/(ρm − ρw) ≈ 0.44–0.6·s (water-loaded, ρs ≈ 1.9–2.3 g/cm³;
  sea-level-and-isostasy.md §3).
- **Plateaus, seamounts and hotspot swells.** GDH1 excludes them. Stein & Stein found that most
  anomalies above +500 m sit on hotspots and plateaus.

### 2.3 Our depth budget (estimate; Step 0 measures it)
With crust at 35 % (the default `continental_crust_fraction`) and land pinned at ≈ 30 %, only
≈ 5 % of the surface (7 % of the ocean) is submerged continental crust. Earth's share is 17 % of the
ocean.

| Term | Effect on mean ocean depth (estimate) |
|---|---|
| Today: 93 % oceanic floor at ≈ 5.1 km + 7 % margins at ≈ 0.5–1 km | ≈ 4.8–5.0 km (matches the scorecard) |
| GDH1 instead of the linear tail | −0.1 to −0.3 km (larger if the floor is old; see R10) |
| Pelagic sediment (≈ 3 m/Myr, ≈ 250 m mean column, × 0.44) | ≈ −0.1 km |
| Water-loaded factor for existing ocean sediment (0.30 → 0.44) | −0.02 to −0.05 km |
| Trench trough width 110 → 60 km (Phase F) | ≈ −0.04 km |
| Continental crust 35 → 40 % (owner decision, §5) | ≈ −0.3 km |
| Seafloor age closer to Earth's triangle (R10) | 0 to −0.2 km |

Steps 1–3 alone should land at ≈ 4.4–4.6 km, which is still a warning. Reaching the good band
(≤ 4.13 km) needs either more submerged continental crust (§5) or a younger floor (R10). The PR
therefore ships Step 0 first, so it reports the measured budget instead of this estimate.

### 2.4 Eustasy (R8 proper)
- **Ridge-volume eustasy.** The Late Cretaceous sea level stood ≈ 170 m above present (range
  85–270 m), per Müller et al. 2008
  ([doi:10.1126/science.1151540](https://doi.org/10.1126/science.1151540)); see also Hays &
  Pitman 1973.
- **Our own sensitivity** (sea-level-and-isostasy.md §7.2): a mean floor age falling from 60 to
  40 Myr raises sea level ≈ 140 m; from 60 to 30 Myr, ≈ 240 m. Both include the hydro-isostatic
  factor.
- **Hydro-isostasy.** Added water loads the floor, so the observed sea-level change is the
  basin-volume change × (ρm − ρw)/ρm ≈ 0.69 (Pitman 1978, GSA Bull. 89:1389; Kominz 1984, AAPG
  Mem. 36). *(Citations come from the topic notes; page numbers not re-verified.)*
- **Dynamic topography** changes basin volume by less than 100 m of sea level (Conrad & Husson
  2009, Lithosphere 1:110; via Flament et al. 2013). That term belongs to R9 (mean-zero swells).
- **Rates:** long-term eustasy runs at 1–10 m/Myr.
- **Today,** `surface.rs::solve_sea_level` takes the level for the configured ocean area. It adds a
  volume-conserving anomaly, clamped to `EUSTASY_M = ±80 m`, and relaxes the anomaly over 60 Myr.
  - The clamp is 2–3× below the Earth range.
  - The 60 Myr relaxation erases the supercontinent signal (Pangea lowstand, Cretaceous
    highstand).

### 2.5 Shelf break and shelf width (R16)
- **Shelf break** ≈ 120–140 m, inherited from glacial lowstands. The global mean shelf-break depth
  is ≈ 130 m (Shepard 1963, *Submarine Geology*; secondary sources, *verify*).
- **Shelf widths** (Harris et al. 2014, Mar. Geol. 352:4,
  [doi:10.1016/j.margeo.2014.01.011](https://doi.org/10.1016/j.margeo.2014.01.011)): passive
  margins ≈ 88 km, active margins ≈ 31 km, global mean ≈ 57–80 km. ETOPO on our Standard mesh has a
  55.7 km mean width and 4.7 % of the surface between 0 and −200 m.
- **What shelves are.** They are prograding sediment wedges, planed to wave base and bevelled by
  glacio-eustatic swings. The shelf top grades from wave base (≈ 80 m here) to the break
  (≈ 130 m).
- **Why our shelf share is half of Earth's.** Shelf share = mean width × coastline length.
  - Our width is ≈ 0.68 × Earth's (38 vs 56 km).
  - Our coastline is ≈ 0.73 × Earth's (shoreline development 7.3 vs 9.97).
  - 0.68 × 0.73 ≈ 0.5, which is the observed ratio (2.3 vs 4.7 %).
  - R16 can fix the width. Coastline length is a separate coast-roughness item (box dimension
    1.19–1.23 against 1.31) and is out of scope here.
- **Our constants today:**
  - history `SHELF_DEPTH = 80` (the fill-to depth);
  - Phase F `SHELF = 300` (130 on the audit branch);
  - deltas 80 (`WAVE_BASE_M` on the audit branch).
- **Our margin profile.** The history's `sim.rs::margin_target` is a one-cell ramp: hop 1 at
  30.8 km (raw ≈ −230 m) and hop 2 at 32.2 km (≈ −20 m). The shelf is therefore about one 110 km
  Draft ring wide, and only part of it lies in the 0 to −200 m band.

## 3. Design

### Step 0 — ocean-depth decomposition (diagnostic only, no output change)
Add an info block to `scorecard.rs` (R7, `crates/worldcore/src/scorecard.rs`). Score an entry only
where an Earth value exists.
- **`ocean_on_cont_pct`:** share of ocean area on continental crust. Earth ≈ 17 % of the ocean
  (Cogley's 41 % minus 29 % land). There is no ETOPO value; use a literature band of 12–22 %.
- **Mean depth** of ocean on oceanic crust and on continental crust, separately.
- **Seafloor age:** histogram in 10 Myr bins, plus the mean and 99th-percentile age. This is shared
  with R10: if R10 lands first, reuse its `SeafloorAge` struct.
- **Mean ocean sediment thickness.**

It needs `Geology::crust`, `crust_age` and `sediment_m` on the finished mesh; all three exist.

### Step 1 — GDH1 (`tectonics/sim.rs::isostasy`)
```rust
fn ocean_depth_gdh1(age_myr: f32) -> f32 {
    let t = f64::from(age_myr.max(0.0));
    let d = if t < 20.0 { 2600.0 + 365.0 * math::sqrt(t) }
            else { 5651.0 - 2473.0 * math::exp(-0.0278 * t) };
    d as f32
}
```
- It replaces the `a <= 80` branch and the 6500 m cap. Keep the plateau term
  `(thick − OCEAN_THICKNESS).max(0)·lift`.
- Thermal subsidence is a density ratio and does not depend on gravity. Leave it unscaled by
  `g_rel`, as now.
- Use `math::exp` and `math::sqrt` from `crate::math` only (clippy bans the std versions).
- `isostasy` is also used by `terrain.rs::simulated_relief` (the fallback) and by `raw_elevation`,
  so the change reaches both the history and Phase F.

### Step 2 — water-loaded sediment on oceanic crust (`surface.rs::local_eq`)
- Today `local_eq = isostasy + SED_LIFT/g · sed`, with `SED_LIFT = 0.30` (subaerial, ρs ≈ 2.31).
- Under water the same sediment lifts the floor by (ρm − ρs)/(ρm − ρw) =
  (3300 − 2310)/(3300 − 1030) ≈ 0.44. Add `SED_LIFT_SUBMARINE = 0.44`.
- Choose the factor by **crust type** (oceanic → submarine), not by sea level. `equilibrium` runs
  before the sea-level solve, so this avoids a circular dependency and stays deterministic.
- Put the choice in one helper, `sediment_lift(crust, g)`. R18 can then change only the continental
  branch without editing the same lines (see next-batch.md, file ownership).

### Step 3 — pelagic sediment rain (`surface.rs::step`, after marine deposition)
- Oceanic cells gain `PELAGIC_M_PER_MYR · dt`, with a carbonate-compensation switch:
  - 1 m/Myr below ≈ 4.5 km (red clay) and 10 m/Myr above it (carbonate ooze), blended by
    `smoothstep(4800, 4200, depth)`.
  - Earth ranges: clay ≈ 1 mm/kyr, ooze 10–50 m/Myr (textbook values; check against GlobSed
    thickness).
  - *Target:* floor aged 150–180 Myr carries ≈ 300–600 m.
- Record it in `strata`: `Lith::Shale` for clay, `Lith::Carbonate` for ooze.
- Sediment already advects with the parcel (`st.sed`) and is lost at trenches together with the
  crust.
- No new randomness; pure per-cell arithmetic.

### Step 4 — eustasy without the clamp (`surface.rs::solve_sea_level`)
- `surface::init` already calibrates the volume `V₀` at t = 0 from the configured ocean fraction.
- **New level.** Take `sl_vol = level_for_volume(V₀)`, which is exact and uses `Hyps`. Then apply
  hydro-isostasy: `sl = sl_ref + 0.69 · (sl_vol − sl_ref)`, where `sl_ref` is the
  configured-fraction level of the same step. This is a scalar hydro-isostatic correction, as in
  Pitman 1978 and Müller 2008.
- **Clamp.** Replace the ±80 m clamp with a wide safety clamp of ±300 m and remove the 60 Myr
  re-anchoring, **or** keep a slow re-anchor (see the owner decision below). When the clamp binds,
  record a `SeaLevelExtreme` diagnostic in the trace (not an event).
- **Window.** The `Hyps` window is ±1200 m around the previous level. A level outside the window
  already falls back to the exact `water_volume`; add a test that covers that path.

**Owner decision (user-facing).** With a free eustasy, the *present-day* ocean fraction drifts
from the configured value by roughly ±3–5 points (+100 m floods ≈ 4–6 % of the globe).
- **Option A (recommended default, no UX change):**
  - free eustasy within ±300 m, plus a slow re-anchor toward the configured fraction with
    τ = 250 Myr instead of 60 Myr;
  - Phase F keeps re-solving the finished map to the configured fraction
    (`terrain.rs::synthesize`), so the user's number still holds today while the history shows
    100–250 m swings.
- **Option B:**
  - fully conserved water; "ocean fraction" becomes "ocean fraction at the start of history";
  - needs a config doc string, a UI label change, and the finished map using the history's own
    level.

Implement A, with no flag for B, and ask the owner in the PR body.

### Step 5 — one shelf break (R16)
1. **History marine deposition** (`surface.rs::step`, the `room = sl − SHELF_DEPTH − hm[c]` loops):
   - fill the first sea cell to `WAVE_BASE_M` (80 m), as now;
   - then **prograde**: once a cell is full, fill the next cell seaward to `SHELF_BREAK_M` (130 m)
     before the load goes to the slope and rise;
   - this flattens and widens the shelf top. Use `crate::consts` (from the audit branch), cast to
     f32.
2. **Margin profile** (`sim.rs::margin_target`):
   - flatten hops 1–2 so their surfaces sit within ≈ 0 to −200 m of a typical sea level, e.g.
     31.8 / 32.6 / 33.4 km (raw ≈ −80 / +40 / +160 m) instead of 30.8 / 32.2 / 33.4;
   - **coordinate with R18**, which removes the *upward* relaxation of eroded crust in the same
     block. R16 changes only the target table; R18 changes only the relaxation rule.
3. **Phase F trench:** narrow the `terrain.rs` trench trough `2600·exp(−(d/110)²)` to a 60 km
   width. Earth's trenches are 50–100 km wide; the 110 km Gaussian deepens a ≈ 200 km band.
4. **Scorecard:** add `shelf_width_passive_km` and `shelf_width_active_km`.
   - A coastline edge counts as active when it lies within 300 km (scaled by radius) of a
     `Subduction` or `Convergent` boundary.
   - Bands: passive 88 km ×/÷ 1.8, active 31 km ×/÷ 2.5. They are wide because the Standard mesh
     spacing is 55 km, so active shelves are barely resolved.

## 4. Determinism
- No new random draws. All new terms are per-cell arithmetic with `crate::math`.
- `Hyps` already sorts by (height, cell id). Keep every area and volume sum in cell order: no rayon
  `sum()` on floats; collect, then sum sequentially, as `water_volume` does.
- Output changes:
  - bump `ENGINE_VERSION` to 0.15.8 in `crates/worldcore/src/lib.rs` and
    `packages/engine-api/src/config.ts`;
  - re-bless the goldens;
  - update SPEC §6.2 step 7 and the §6.8b changelog.

## 5. Owner decision: default continental crust fraction
`TectonicsConfig::continental_crust_fraction` defaults to 0.35 (`config.rs`), against Earth's 0.41
(Cogley 1984; R17 recommended 0.41). PR #2 (R13/R17) does **not** change it.
- Raising it to 0.40 adds ≈ 5 % of the surface as submerged margins. That is worth ≈ −0.3 km of
  mean ocean depth, and adds shelf.
- It also changes every default world's look: bigger continents and wider shelves.
- Put it in a **separate commit** on this branch so the owner can take or drop it. Report the
  scorecard with and without it.

## 6. Scorecard targets (4 seeds, Standard, 400 Myr; and terraforge/alpha at 2000 Myr)

| Metric | Today | Target after R8+R16 | With crust 0.40 |
|---|---|---|---|
| `mean_ocean_depth_m` | 4784–5080 | ≤ 4500 (no hard fail) | 3500–4130 (pass) |
| `w1_ocean_m` | 1098–1396 | ≤ 700 | ≤ 400 |
| `shelf_pct` | 2.0–2.7 % | ≥ 3.0 % (pass) | ≥ 3.5 % |
| `shelf_width_km` | 30–47 km | 45–70 km | 45–70 km |
| History sea-level range per Gyr (new trace metric) | ≤ 160 m (clamped) | 80–300 m | same |
| `land_pct` (hard) | 29.5–30.3 % | unchanged ±0.5 (Phase F re-solves) | same |
| Relief gate (preview) | holds | must hold | must hold |

## 7. Tests
- **`isostasy`** (unit test in `sim.rs`): GDH1 is continuous at 20 Myr (|Δ| < 5 m), monotonic in
  age, tends to 5651 m as t → ∞, and has the ridge at 2600 m.
- **`sediment_lift`:** the oceanic factor is 0.44/g and the continental factor 0.30/g.
- **Pelagic rain:** a synthetic ocean cell at 150 Myr ends with 200–600 m of sediment.
- **Eustasy** (synthetic `Hyps` test): replace a strip of 150 Myr floor with an equal area of
  10 Myr floor. The level must rise by the hand-computed amount × 0.69 (±5 %).
- **Volume conservation:** with the re-anchor off, `solve_sea_level` conserves `V₀` exactly
  (relative error < 1e-9).
- **History** (Draft, 1000 Myr, terraforge): the sea-level range stays within 80–300 m and the
  clamp never binds.
- **Scorecard** (ignored run, `tests/earth_scorecard.rs`): the four seeds keep every hard gate and
  meet §6. Record the tables in the PR and in `docs/scorecard.md`.
- **Regression:** goldens re-blessed; `tests/continent_shape.rs` still passes.

## 8. Risks
- **Relief gate.** Changing the margin table moves coastlines, and the mean elevation 0–100 km from
  the coast must stay at 250–350 m. Tune hops 1–2 only.
- **Phase F shelf fill.** Marine deposition in `hydro/erosion.rs` now uses 130 m, so shelves may
  silt up into new coastal land. The audit branch's `DELTA_DEPTH = WAVE_BASE_M` guard stays.
- **Epochs.** `epoch/mod.rs` builds paleo sea levels and land bridges from the history. Larger
  swings expose more shelf and so more land bridges. Check `epoch::tests` and the LGM test.
- **R13 (PR #2).** The carbon cycle reads ridge production (young-floor area) and weathering area.
  A free sea level changes the land area and so the weathering. Recalibrate R13's `*_REF`
  constants after both merge.
- **Carbonate strata.** Larger highstands flood more platform, so the carbonate share rises.
  Check the layered-landform counts.
