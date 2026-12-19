# R9: rescaled dynamic topography and thermal blanketing — design note

Status: implementation-ready design (Dec 2026). Branch `feature/r9-dynamic-topography`,
`ENGINE_VERSION` 0.15.9. Effort S (mostly constants and one filter). Base it on master after the
continent fix merges. Never merge; the owner reviews.

## 1. Problem
`tectonics/surface.rs` adds non-isostatic relief from three sources in `equilibrium()`:

| Source | Code | Amplitude today |
|---|---|---|
| 20 drifting mantle "blobs" | `blobs()`, `mantle_topo()` | 16 swells of +900 to +2100 m × (0.4–1.0); 4 sags of −300 to −800 m; radius 0.12–0.28 rad (≈ 760–1800 km); period 150–400 Myr |
| Hotspot swells | `mantle_topo()` hotspot loop | +900 m bell, radius 0.075 rad (≈ 480 km) |
| Supercontinent thermal blanketing | `BLANKET_M = 800`, `BLANKET_MYR = 70` | up to +800 m × b² over deep interiors |

Continents and oceans get the same expression. A continental cell under a strong blob plus full
blanketing can stand ≈ 2.9 km above its isostatic height. The field also has a **positive mean**
(16 swells against 4 sags), which shifts the whole hypsometry and the basin volume.

Scorecard symptoms: at 2000 Myr mean land is 1202–1259 m (Earth 797), land ≥ 1 km is 47–48 %
(Earth 26 %), and land with neighbour relief > 1 km is 23–28 % (Earth 8 %). Dynamic topography is
not the main cause (see R18), but it inflates every one of these numbers.

## 2. Physics
- **Oceans.** Residual-depth spot measurements show peak amplitudes of **±1 km** at wavelengths of
  **~10³ km**. Convection models predict ±2 km dominated by ~10⁴ km wavelengths. Hoggard, White &
  Al-Attar 2016, *Nat. Geosci.* 9:456,
  [doi:10.1038/ngeo2709](https://doi.org/10.1038/ngeo2709).
- **Continents.** Molnar, England & Jones 2015, *JGR* 120:1932,
  [doi:10.1002/2014JB011724](https://doi.org/10.1002/2014JB011724), argue for ≲ 100 m of
  convectively supported continental topography: southern Africa's height is mostly isostatic.
  Thick continental lithosphere filters the short-wavelength part of mantle flow; Braun 2010,
  *Nat. Geosci.* 3:825, [doi:10.1038/ngeo1020](https://doi.org/10.1038/ngeo1020), reviews the
  surface expressions.
- **Global sea-level effect.** Dynamic topography changes basin volume by less than 100 m of sea
  level (≈ 90 ± 20 m offset; Conrad & Husson 2009, *Lithosphere* 1:110; reviewed by Flament et al.
  2013, *Lithosphere* 5:189 *(DOIs to verify)*). A realistic field is close to mean-zero over the
  sphere.
- **Hotspot swells.** About 1–1.5 km high and ~1000 km wide on oceanic plates (Hawaii), scaling
  with buoyancy flux (Crough 1983, *Annu. Rev. Earth Planet. Sci.* 11:165; Sleep 1990, *JGR*
  95:6715). Our +900 m bell is reasonable for an average plume. It should scale with plume strength
  (R11).
- **Thermal blanketing.** Continental insulation warms the sub-supercontinent mantle by
  ≈ 100 K over ~100 Myr (Coltice et al. 2007, *Geology* 35:391 *(verify)*; Gurnis 1988, *Nature*
  332:695, [doi:10.1038/332695a0](https://doi.org/10.1038/332695a0)). With α ≈ 3 × 10⁻⁵ K⁻¹ over a
  ≈ 150 km warmed layer that is ≈ 450 m of uplift. Keep ≤ 500 m.

## 3. Design (all in `crates/worldcore/src/tectonics/surface.rs`)
1. **Amplitudes in `blobs()`:**
   - swells `(900 + 1200u)(0.4 + 0.6·cycle)` → `(400 + 600u)(0.4 + 0.6·cycle)`, so ≤ 1000 m;
   - sags `−(300 + 500u)·cycle` → `−(400 + 500u)·cycle`, so ≤ −900 m;
   - keep the 16:4 count, positions, drift and periods. Drift keeps the existing counter-hash
     draws, so seeds keep their geography.
2. **Mean-zero field.** In `mantle_topo` the bell `(1 − x²)²` over a cap of angular radius r has
   area integral ≈ π r²/3 on the unit sphere. Subtract the analytic global mean
   `Σ amp_i · r_i² / 12` (sum in blob index order) from every cell. It costs one scalar per step
   and keeps the field from biasing basin volume (which matters once R8 frees eustasy).
3. **Lithosphere filter.** Multiply the blob term by a crust-dependent expression factor:
   - oceanic 1.0;
   - continental, rift, arc 0.4;
   - craton 0.25;
   - orogen 0.5.
   Apply it per cell in `equilibrium()`, where `st.crust[c]` is available. Hotspot swells use 1.0
   on ocean and 0.6 on continents (continental swells such as the Hoggar exist; plume heads lift
   continents).
4. **Hotspot swell strength.** `mantle_topo` takes the active plumes with their strength (R11
   provides `Plume::strength` and the waning envelope; until R11 lands use the existing 0.5–1.5
   strength): `900 · strength^(1/3)` m, capped at 1500 m.
5. **Blanketing.** `BLANKET_M` 800 → 450. Keep `BLANKET_MYR = 70`, the b² convexity and the
   lateral spreading.
6. **Interface for R19.** Factor the blob sum behind `fn mantle_swell(st, t, p) -> f64` so R19 can
   replace the 20 blobs with its low-degree field and keep the filter and mean removal.

No new state fields. No changes to `sim.rs`.

## 4. Determinism
- Blob parameters stay counter-hash draws from `Key(st.dyn_seed)`; the mean is summed in index
  order; the filter is a per-cell lookup.
- `crate::math` only. Output changes: `ENGINE_VERSION` 0.15.9 in both places, re-bless goldens,
  SPEC §6.8b and changelog.

## 5. Scorecard metrics and targets

| Metric | Today (400 Myr) | Today (2000 Myr) | Target |
|---|---|---|---|
| `mean_land_m` | 657–733 | 1202–1259 | 400 Myr: 600–800; 2000 Myr: −100 to −250 m vs today |
| `land_above_1km_pct` | 17–21 % | 47–48 % | 400 Myr unchanged ±3 pts; 2000 Myr −5 to −10 pts |
| `relief_1km_pct` | 10–14 % | 23–28 % | 2000 Myr −2 to −5 pts |
| `elev_coast_500_m` (interior) | 611–696 | – | must not drop more than 100 m |
| `w1_ocean_m` | 1.1–1.4 km | | small improvement (narrower swell tail) |
| Relief gate: interior higher than coast | holds | | must hold |

R9 alone will not fix long-run hypsometry; R18 does most of that. R9's job is to remove
non-physical continental relief so R18 is calibrated against isostasy, not swells.

## 6. Tests
- `mantle_topo` mean over a Fibonacci sphere of 20 k points is within ±20 m of zero at t = 0, 500,
  1500 Myr.
- Peak |blob term| ≤ 1000 m on ocean cells and ≤ 400 m on continental cells, over a 1 Gyr Draft run
  sampled every 50 Myr.
- `BLANKET_M` contribution ≤ 450 m everywhere.
- Ignored scorecard runs at 400 and 2000 Myr (4 seeds, then terraforge/alpha); preview relief gate.

## 7. Risks
- **Interior heights at 400 Myr** are already below the ETOPO reference (611–696 vs 1025 m, warn on
  two seeds). Part of that gap is the ETOPO ice surface: Antarctica's interior stands at
  ≈ 2–3 km of ice. A rough estimate removing ≈ 8 M km² of Antarctic interior at 2.5 km brings
  Earth's > 500 km mean to ≈ 830 m. Recommend adding an ice-free variant of the relief-profile
  reference to the scorecard (mask latitude < −60° and the Greenland box) before judging R9.
- **"Interior higher than coast"** in the relief gate partly relies on blanketing. If it fails,
  steepen the inland end of `margin_target` (hops 10–15) by ≤ 0.3 km instead of restoring swells.
- **Chronicle/epochs:** fewer swell-driven transgressions; check epoch paleo flags.
