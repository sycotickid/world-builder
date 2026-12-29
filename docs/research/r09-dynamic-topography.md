# R9: rescaled dynamic topography and thermal blanketing — design note

Status: released as engine 0.16.25, SPEC v0.4.37, on master 2dac2a8 (after R25, R28 and the
small-ocean climate). All required tests pass, `continent_shape` included; one existing test now uses
another seed (§11.7). §11 has the current numbers; its history and terrain figures were measured on
f44a4c0, and the climate change since then alters neither (same golden hashes). §8, §9 and §10 were
measured on older bases; the cadence failure of §10.4 is gone.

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
  convectively supported continental topography: southern Africa's height is mostly isostatic. We
  have not read the paper, only summaries of it.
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

   Apply the factor per cell in `equilibrium()`, where `st.crust[c]` is available. Hotspot swells use
   1.0 on ocean and 0.6 on continents (continental swells such as the Hoggar exist; plume heads lift
   continents).

   The factors are chosen values, not taken from a source. With swells of up to 1 km they allow
   250–500 m, more than the ≈ 100 m Molnar et al. argue for.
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

## 8. Results (engine 0.15.9, Standard, default config)
Implemented as designed, plus one addition: the mean-zero mantle field saturates at ±1 km
(`SWELL_MAX_M`), because overlapping sources otherwise stack past the measured residual-depth
peaks (one orogen cell reached 0.5 × 1035 m). The hotspot strength uses the existing
`Plume::strength` (0.5–1.5) through `volcanism::plumes`, so `volcanism.rs` is untouched. The blob
sum, mean removal and filter sit behind `MantleField::at(dyn_seed, t).swell(p)` and
`dynamic_topography(st, mesh, t)` for R19.

Scorecard (cells: baseline 0.14.1 → R9; w = warn, F = fail), 400 Myr:

| metric | terraforge | alpha | kepler | beta |
|---|---|---|---|---|
| `aggregate` | 0.851 (34/14/1) → 0.831 (32/16/1) | 0.919 (43/5/1) → 0.923 (43/5/1) | 0.824 (34/14/1) → 0.769 (31/16/2) | 0.894 (39/9/1) → 0.876 (37/11/1) |
| `mean_land_m` | 686 m → 562 m | 723 m → 653 m | 577 m → 491 m w | 728 m → 542 m |
| `mean_ocean_depth_m` | 4907 m w → 4980 m w | 4856 m w → 4887 m w | 4753 m w → 4768 m w | 4796 m w → 4829 m w |
| `land_above_1km_pct` | 19.0% → 14.8% w | 17.3% → 16.1% | 12.1% w → 11.8% w | 19.1% → 14.8% w |
| `land_above_2km_pct` | 7.63% → 5.59% w | 9.45% → 8.96% | 5.64% w → 5.43% w | 10.2% → 7.25% |
| `land_above_3km_pct` | 2.69% w → 1.68% w | 4.76% → 4.36% | 2.40% w → 2.43% w | 5.11% → 3.41% |
| `w1_land_m` | 130 m → 230 m w | 95.8 m → 137 m | 220 m w → 301 m w | 67.7 m → 249 m w |
| `w1_ocean_m` | 1218 m F → 1292 m F | 1165 m F → 1196 m F | 1064 m F → 1079 m F | 1106 m F → 1139 m F |
| `shelf_pct` | 2.43% w → 2.77% | 2.40% w → 2.75% | 1.84% w → 1.91% w | 2.29% w → 2.26% w |
| `largest_share` | 0.43 → 0.41 | 0.51 → 0.50 | 0.56 → 0.56 | 0.53 → 0.52 |
| `elev_coast_0_150_m` | 367 m → 346 m | 423 m → 432 m | 347 m → 330 m | 436 m → 362 m |
| `elev_coast_150_500_m` | 1066 m → 909 m | 1055 m → 1032 m | 727 m → 742 m | 1096 m → 886 m |
| `elev_coast_500_m` | 598 m w → 460 m w | 660 m → 560 m w | 559 m w → 419 m w | 638 m → 419 m w |
| `relief_1km_pct` | 12.1% w → 9.71% w | 12.5% w → 11.3% w | 8.45% → 8.58% | 13.7% w → 11.9% w |
| `koppen_l1` | 30.7 pts w → 28.5 pts w | 18.1 pts → 18.6 pts | 48.8 pts w → 61.7 pts F | 28.3 pts w → 25.0 pts w |
| `crust_drift` | 1.31 %/Gyr → 0.82 %/Gyr | 0.62 %/Gyr → 0.46 %/Gyr | 0.95 %/Gyr → 0.77 %/Gyr | 0.47 %/Gyr → 0.32 %/Gyr |
| `crust_fragments` | 7.00 → 7.00 | 4.00 → 4.00 | 6.00 → 5.00 | 6.00 → 6.00 |
| `crust_largest_share` | 0.82 → 0.61 | 0.50 → 0.50 | 0.56 → 0.56 | 0.50 → 0.49 |
| `crust_median_km` | 891 km → 853 km | 919 km → 919 km | 851 km → 853 km | 739 km → 736 km |
| `crust_p90_km` | 2243 km → 2242 km | 2432 km → 2440 km | 1932 km → 1907 km | 2268 km → 2225 km |

2000 Myr, terraforge:

| metric | terraforge |
|---|---|
| `aggregate` | 0.772 (40/17/3) → 0.862 (36/12/1) |
| `mean_land_m` | 968 m → 723 m |
| `mean_ocean_depth_m` | 5263 m w → 5271 m w |
| `land_above_1km_pct` | 35.7% → 23.0% |
| `land_above_2km_pct` | 13.9% → 10.2% |
| `land_above_3km_pct` | 5.09% → 3.89% |
| `w1_land_m` | 200 m w → 68.6 m |
| `w1_ocean_m` | 1575 m F → 1583 m F |
| `shelf_pct` | 2.55% w → 2.58% w |
| `largest_share` | 0.23 w → 0.36 |
| `elev_coast_0_150_m` | 481 m → 434 m |
| `elev_coast_150_500_m` | 1350 m w → 1052 m |
| `elev_coast_500_m` | 888 m → 600 m w |
| `relief_1km_pct` | 17.7% w → 16.0% w |
| `crust_drift` | 0.06 %/Gyr → 0.01 %/Gyr |
| `crust_fragments` | 9.00 → 9.00 |
| `crust_largest_share` | 0.35 → 0.36 |
| `crust_median_km` | 552 km → 646 km |
| `crust_p90_km` | 1339 km → 1462 km |

History-state diagnostics (history head, raw state; not the finished world the scorecard scores).
"Ridge depth" is the depth of zero-age ridge crests below the history sea level (Earth ≈ 2600 m);
it measures how far the area-pinned history sea level has risen above the ridge datum.

| Seed (Myr) | ridge depth m | depth over oceanic crust m | water over continental crust m | mean land m | land ≥ 1 km % |
|---|---|---|---|---|---|
| terraforge (400) | 3536 → 3367 | 4977 → 5138 | 177 → 136 | 778 → 629 | 21.1 → 17.0 |
| alpha (400) | 3350 → 3244 | 4970 → 4993 | 173 → 129 | 824 → 738 | 19.2 → 17.8 |
| kepler (400) | 3533 → 3427 | 4960 → 4940 | 280 → 307 | 561 → 489 | 13.2 → 13.1 |
| beta (400) | 3391 → 3422 | 5013 → 5053 | 233 → 204 | 766 → 594 | 20.0 → 17.1 |
| terraforge (2000) | 3714 → 3625 | 5398 → 5418 | 199 → 156 | 1034 → 774 | 36.4 → 24.3 |

Dynamic topography after R9 (m at Earth gravity, history head): mean over continental crust
+101 to +115 m at 400 Myr and +47 m at 2000 Myr (blanketing and hotspots included; R8 measured
≈ +260 m before). Ocean: p1/p50/p99 ≈ −0.3/−0.02/+0.65 km, RMS 105–135 m, max |·| 0.93–1.37 km
(hotspot on swell). Earth's oceanic residual depth peaks at ±1 km (Hoggard et al. 2016), so the
peaks match, but most ocean floor sits outside every blob: the field is patchy rather than the
long-wavelength pattern Earth shows. That is R19's job (degree-1/2 field behind `MantleField`).

Relief gate (preview, `PREVIEW_TERRAIN_ONLY=1` `[profile]`; base → R9):

| Seed | coast 0–100 km | 700–1500 km | > 1500 km | synth peak | final peak | ≥ 2 km (final) |
|---|---|---|---|---|---|---|
| terraforge | 299 → 265 | 568 → 410 | 519 → 404 | 7064 | 5689 | 5.6 % |
| alpha | 256 → 251 | 714 → 599 | 544 → 424 | 8195 | 5965 | 9.0 % |
| kepler | 287 → 286 | 521 → 383 | 600 → 303 | 7521 | 6721 | 5.4 % |
| beta | 298 → 265 | 618 → 393 | 506 → 283 | 7670 | 6145 | 7.3 % |

### Reading
- **Long runs improve most** (the target): terraforge 2000 Myr aggregate 0.772 → 0.862, mean land
  968 → 723 m (Earth 790), land ≥ 1 km 35.7 → 23.0 % (Earth 25.5), W₁ land 200 → 69 m (pass),
  elev 150–500 km 1350 → 1052 m (now pass), 3 fails → 1.
- **400 Myr interiors drop more than the note allowed**: `elev_coast_500_m` −100 to −219 m
  (target: no more than −100 m), now warn on all four seeds (460–560 m vs ETOPO 1018 m); mean land
  −70 to −186 m; land ≥ 1 km −0.3 to −4.3 pts (target ±3; terraforge and beta exceed). The deep
  interior (> 1500 km) loses 120–300 m: that is mostly blanketing (800 → 450 m). Interiors still
  stand above coasts on every seed, but kepler and beta only by ≈ 20 m.
- **Ocean depth is not fixed by R9**: finished-world `mean_ocean_depth_m` +15 to +73 m (deeper):
  the history sea level falls 60–170 m relative to ridges (continents lower), but the oceanic
  swell no longer has a positive mean, so the floor sinks by about the same. The ≈ 1 km
  sea-level offset R8 found is continental thickness growth (R18), not swells.
- Shelf share improves on three seeds (2.43 → 2.77, 2.40 → 2.75 pass on alpha).
- kepler's Köppen L1 crosses into fail (48.8 → 61.7 pts): climate follows the lower relief
  (B 38.5 → 44.5 %, D 10.4 → 6.3 %).
- Continent shape does not regress: the `continent_shape` test passes; crust fragments unchanged
  (±1), crust interior distances within ±5 % at 400 Myr and wider at 2000 Myr (median 552 →
  646 km, p90 1339 → 1462 km). terraforge's largest-crust share at 400 Myr moves 0.82 → 0.61
  (assembly timing, not fragmentation).

## 9. On master (engine 0.16.8, rebased onto 5490528)
R9 rebased onto master with R10, R13 + R17, R14, R23, R24, R26 and R27. The R9 change stays inside
`surface.rs` (`MantleField`, `dynamic_topography`, `BLANKET_M` 450 m); nothing in those merged
items is altered.

### How R9 relates to R24 and R27
- **R24's degree-1 dispersal upwelling** (`SimState::upwelling`, `upwelling_center`,
  `dispersal_flow`, the `warming` factor of the rift probability) is kinematic only: it sets
  plate rotations and rifting odds and adds no relief. R9's thermal blanketing (`st.blanket`,
  ≤ 450 m) is the only surface expression of the warm mantle under a supercontinent. The two
  describe the same Earth process (insulation plus the girdle's return flow; Zhong et al. 2007)
  through two separate state variables: R24's strength relaxes over `WARMING_MYR` (100 Myr) toward
  `INSULATION_SHARE + 0.65 × girdle share` at the supercontinent's centroid, while R9's blanket
  relaxes over 70 Myr toward a per-cell target that grows with distance from the sea. **No
  uplift is counted twice.** The R9 random blobs are independent of the supercontinent, so a
  blob can sit on top of the blanket dome, but that is two different sources (whole-mantle
  plume heads and the sub-continental thermal anomaly), each capped (±1 km filtered to
  0.25–0.5 on land; 450 m). Follow-up (not needed for correctness): drive the blanket dome's
  height from R24's `upwelling` so the uplift and the dispersal force rise and fall together.
- **R27's slabs and back-arcs** change relief only through crust thickness (Airy isostasy:
  back-arc thinning and new back-arc floor, flat-slab shortening). R27 adds no dynamic
  subsidence over slabs, and R9's sags (−0.9 km) are mantle-frame blobs that are not tied to
  where slabs sink. **No double count.** The physically expected link, dynamic subsidence above
  sinking slabs (Western Interior Seaway, Sundaland), is missing from both; a follow-up could
  place R9's sags under R27's trenches and drop the random sag blobs at the same time, so the
  subsidence is not counted twice then.
- **R13 + R17**: R9's hotspot swells use `Plume::strength` only; R17's age-adjusted
  `mantle_heat` scales plume melt (volcanism) but not the swells, as before R9. Scaling the
  swells with `mantle_heat` is a possible follow-up, left out to keep R17's behavior unchanged.

### `continent_shape` failure on 0.16.8
`long_run_cycles_supercontinents_and_keeps_continents_compact` (terraforge, 3000 Myr) fails:
`core_frac` 0.680 at 3000 Myr against the 0.70 floor (master 0.16.7: 0.712). All its other
assertions pass (3 assemblies, spacing 920 Myr, tenures ≤ 130 Myr, assembled share 0.086, thin
share ≤ 0.040, dispersed fatness 0.36 / 0.52).

Trace (terraforge, `dt` 2 Myr): crust thickness first differs at 2 Myr (7 cells; erosion
responds to the changed surface height), crust *type* first at 60 Myr: cell 40554, continental
crust thickening behind an arc, crosses the 38 km arc/orogen relabel threshold (`sim.rs`,
`thick > 38.0`) at 60 Myr on master (38.07 km) but at 62 Myr with R9 (37.48 km at 60 Myr). From
there the two histories are different realizations of the same statistics. `core_frac` sampled
every 10 Myr to 3000 Myr on four seeds (mean / share of samples below 0.70):

| seed | master 0.16.7 | R9 0.16.8 |
|---|---|---|
| terraforge | 0.755 / 0 % | 0.729 / 33 % |
| alpha | 0.746 / 15 % | 0.746 / 4 % |
| kepler | 0.738 / 9 % | 0.751 / 0 % |
| beta | 0.742 / 1 % | 0.743 / 11 % |

Four-seed mean by 1000 Myr bin: master 0.783 / 0.738 / 0.716 / 0.706 (at 3000), R9 0.783 /
0.735 / 0.709 / 0.716. Master itself would fail the test with alpha (0.671 at 3000 Myr) and
kepler (0.694 at 2000 Myr). Trapped remnant seas explain little of the terraforge drop (coast
beside seas < 1 % of the sphere: 2.8 % of continental area with R9, 2.1 % on master); the rest is
open-ocean coastline of a more fragmented late history (4–6 fragments after the 2960 Myr
assembly). The test sits ≈ 0.01 above its floor on master for this seed, so any change to the
surface history can push it either way.

### Record-only gates (master 0.16.7 → R9 0.16.8; master numbers from the R10 handoff, same tree)
Relief gate (`PREVIEW_TERRAIN_ONLY=1`, first `[profile]` line, 400 Myr), terraforge / alpha /
kepler / beta:
- coast 0–100 km: 253 / 372 / 216 / 302 → 211 / 309 / 212 / 267 m (terraforge and kepler below
  the 250 m band edge);
- land ≥ 2000 m: 8.9 / 15.3 / 8.4 / 10.3 → 6.5 / 12.6 / 7.1 / 9.9 % (alpha back under 15 %);
- peaks: 7.16 / 9.71 / 7.32 / 7.70 → 6.60 / 8.44 / 6.16 / 7.80 km (alpha back inside 6–9 km,
  kepler just below 6 km);
- interior above coast on all four seeds (100–300 km belt 623–1130 m).

R7 aggregate: 400 Myr 0.904 / 0.869 / 0.696 / 0.894 → 0.878 / 0.846 / 0.799 / 0.914, mean
0.841 → 0.859; 2000 Myr 0.856 / 0.885 / 0.738 / 0.903 → 0.873 / 0.833 / 0.912 / 0.892, mean
0.846 → 0.878. No hard failures.

## 10. On master be82dc5 (engine 0.16.15)

### 10.1 What changed in the rebase
- The four-seed compactness test this branch carried is dropped; master's eight-seed test (R30)
  replaces it and is used unchanged.
- **Hotspot swells follow the plume's present flux.** The height was 900·strength^⅓ from the moment a
  plume passed the activity threshold until it fell below it, so a swell of up to 1.4 km vanished
  in one 2 Myr step when its plume died; drops under 600 m were booked as recent subsidence. Master
  does the same with a fixed 900 m. The height is now 900·flux^⅓ (≤ 1.5 km) with R11's flux
  (strength × envelope), so it rises with a new plume and subsides over the plume's waning phase.
  Swell height scales with present buoyancy flux on Earth (Crough 1983; Sleep 1990).
  `hotspot_swell_rises_and_subsides_with_the_plume` checks this over 1 Gyr of plumes.

### 10.2 Interactions with what merged since
- **R30 (cratons, arcs, drowning).** The craton rule (≥ 30 km, 1400 Myr quiet) and the drowning limits
  (14 and 18 km) compare crust *thickness*, not elevation, so dynamic topography cannot trip them
  directly. It acts only through erosion. Craton share is unchanged (15.3 → 15.2 % at 3 Gyr). When a
  cell becomes craton its swell filter steps from 0.4 to 0.25: at most 150 m, once.
- **R11 (plumes).** A swell is the mantle's support; the volcanic pile, underplating and plateau
  thickening are crust carried off by the plate. They are different loads and are not counted twice.
- **R12 and sea level.** The sea level is solved from a conserved water volume on the full surface.
  The mantle field has zero mean, so it moves water only through the continent filter.
- **R24 and R27.** As in §9: R24's upwelling adds no relief, R27 acts through crust thickness.
- **Elevation thresholds.** The 1100 m flexural-load threshold uses the isostatic height alone. Wave
  base, shelf break and coast rules are relative to the sea level solved on the same surface.
- **Plate forces** read no elevation, so R9 can reach plate motion only through crust thickness and type.

### 10.3 The two tests that failed on the old base
- `magmatism_builds_piles_and_age_progressive_tracks` **passes unchanged**: near-plume mean age
  6.3 Myr, far 23.0 Myr. The cause was an engine defect: a flank built by lava spilling off a full
  shield never restarted its eruption clock. Master fixed it in 0.16.11. Taking that fix out on this
  branch makes the test fail again (28.6 against 23.4 Myr).
- `continent_shape`: the compactness check that failed **passes** (eight-seed mean core 0.737 / 0.729 /
  0.710 at 1 / 2 / 3 Gyr, worst world 0.658; strips 0.037 / 0.037 / 0.040, worst 0.045). The test now
  **fails on the cadence**: 13 assemblies in 24 seed-Gyr, 0.54 per Gyr per seed, against 0.59–2.19.

### 10.4 The cadence failure
| assemblies per Gyr per seed | master | R9 | paired difference |
|---|---|---|---|
| 8 test seeds | 1.08 | 0.54 | −0.54 ± 0.27 |
| 36 seeds not used by the tests | 0.96 ± 0.10 | 0.78 ± 0.07 | −0.19 ± 0.10 |
| all 44 | 0.98 ± 0.09 | 0.73 ± 0.06 | −0.25 ± 0.09 |

- **Whether R9 lowers the rate is not settled.** The unused seeds show a drop at 1.9 standard errors.
  The share of time assembled does not move (0.124 → 0.117, −0.007 ± 0.014).
- **No mechanism was found.** On 16 of the unused seeds the quantities that drive the cycle do not
  change: rifts 50.2 → 49.9 and sutures 86.4 → 86.9 per 3 Gyr, mean largest-landmass share
  0.475 → 0.481 ± 0.013, plates 13.3 → 13.3, mean continental thickness 35.16 → 35.20 ± 0.10 km.
- **Both builds are at or below Earth's 1.0–1.67.** Nothing on master gathers dispersed continents
  (R28 §1), so the test sits close to its floor for any build.
- **R28 supplies the missing process** (mantle flow toward the slab graveyards). R28's change applied on
  top of R9 in a scratch build gives 1.25 assemblies per Gyr per seed on the eight test seeds, mean core
  0.752 / 0.738 / 0.730 (worst 0.695), mean strips ≤ 0.039 (worst 0.045): inside every core, strip and
  cadence bound. Area drift, tenure and fatness were not checked for that build.
- **The test is not changed.** Its bound measures the right thing. Adding seeds would not help: the band
  narrows as the sample grows, and R9's rate over all 44 seeds would miss it too.
- **Recommendation:** merge R28 before R9, or the two together.

### 10.5 Against master, 36 seeds not used by the tests
3 Gyr, history mesh, sampled every 50 Myr, paired difference ± standard error.

| quantity | 400 Myr | 3000 Myr | mean 400–3000 Myr |
|---|---|---|---|
| core share | 0.771 → 0.770 | 0.722 → 0.720 | 0.735 → 0.733 (−0.002 ± 0.003) |
| strip share | 0.034 → 0.034 | 0.039 → 0.040 | 0.0379 → 0.0381 (± 0.0003) |
| land share of the sphere | 25.4 → 24.7 % | 25.4 → 24.9 % | 25.4 → 25.3 % (−0.1 ± 0.2) |
| mean land (m) | 802 → 789 | 992 → 936 | 918 → 885 (−33 ± 15) |
| coast, < 150 km (m) | 330 → 343 | 387 → 382 | 370 → 369 (−1 ± 5) |
| 150–500 km (m) | 1049 → 1120 | 1378 → 1338 | 1273 → 1262 (−11 ± 23) |
| 500–1000 km (m) | 786 → 724 | 964 → 865 | 876 → 812 (−64 ± 16) |
| > 1000 km (m) | 837 → 678 | 768 → 646 | 755 → 645 (−111 ± 16) |
| land above 2 km | 8.8 → 10.2 % | 15.6 → 14.9 % | 13.4 → 13.1 % (−0.2 ± 0.4) |
| highest point (m) | 4916 → 5013 | 5342 → 4958 | 5219 → 4974 (−245 ± 35) |

- Sea-level swing (highest minus lowest, 400–3000 Myr): 298 → 293 m (−4 ± 13).
- First breakup of a starting supercontinent (48 other seeds, 29 start assembled): mean 182 → 171 Myr
  (−11 ± 8), median 180 on both, longest 330 → 320 Myr.
- **Real effects:** lower deep interiors and lower highest points. The rest is within noise.

### 10.6 Record only: relief gate and scorecard (terraforge / alpha / kepler / beta)
Relief gate (400 Myr), master → R9:
- coast 0–100 km 194 / 234 / 226 / 301 → 217 / 206 / 152 / 244 m: all four below the 250–350 m band
  (three on master);
- land ≥ 2 km 6.7 / 8.8 / 9.4 / 8.9 → 3.7 / 5.8 / 5.4 / 10.6 %;
- peaks 7.12 / 8.53 / 7.08 / 8.34 → 6.84 / 7.32 / 6.86 / 7.59 km;
- interiors stay above the coast on every seed.

R7 aggregate, master → R9:
- 400 Myr 0.919 / 0.963 / 0.707 / 0.877 → 0.801 / 0.870 / 0.696 / 0.858, mean **0.867 → 0.806**;
- 2000 Myr 0.851 / 0.844 / 0.884 / 0.902 → 0.866 / 0.862 / 0.758 / 0.864, mean **0.870 → 0.838**.
- **One hard failure:** kepler's land share at 400 Myr is 17.0 % against a fail edge of 17.1 % (17.9 % on
  master).
- The 400 Myr losses are high land (above 1, 2 and 3 km), mean land and the climate shares that follow
  them. On the 36 unused seeds land above 2 km does not fall at 400 Myr (+1.4 ± 0.5 points on the history
  mesh), so that loss belongs to these four seeds; the lower interiors do not.

## 11. On master f44a4c0 (engine 0.16.23-r09.1)

### 11.1 The merge
Only the version, the goldens and the SPEC conflicted. The physics is the change of §10, untouched.
`continent_shape` passes with its limits unchanged: 1.29 assemblies per Gyr per seed (31 in 24
seed-Gyr, band 0.59–2.19), mean core share 0.784 / 0.780 / 0.804 at 1 / 2 / 3 Gyr, mean strip share
0.030 / 0.029 / 0.026. R28 supplies the gathering process that §10.4 found missing.

### 11.2 Criteria and result
The criteria were written down before the first run on this master. Seeds `basalt1` to `basalt16` were
never used before. Draft, default settings, 200–2000 Myr in windows of 50 Myr, master against R9, paired
by seed, ± one standard error over seeds. *Quiet land* is land whose tectonothermal clock (`stable_myr`)
shows no orogeny, arc, rift, eruption, active margin or plate boundary for the whole window.

| Quantity | master → R9 | difference | criterion | met |
|---|---|---|---|---|
| Height change of quiet land against the sea, per 50 Myr | 200 → 107 m | −93 ± 5 | ≤ 135 m and > 2 SE below master | yes |
| Land overlap after 50 Myr, continents that touch no other | 0.771 → 0.787 | +0.017 ± 0.009 | not lower by > 1 SE | yes, slightly better at most; the goal of 0.80 is missed |
| Land share of the sphere | 25.6 → 25.6 % | +0.0 ± 0.2 | within 1.0 point | yes |
| Mean land (Earth 797 m) | 810 → 753 m | −57 ± 14 | at most 50 m further from Earth | yes (31 m further) |
| Land above 2 km (Earth 10.7 %) | 7.65 → 7.08 % | −0.57 ± 0.32 | at most 1.0 point lower | **missed on later seeds**, see below |
| Continental crust under the sea | 26.8 → 26.8 % | −0.0 ± 0.6 | within 2.0 points | yes |
| Residual topography, ocean: 99th percentile | 1098 → 536 m | −562 ± 16 | 500–1100 m | yes, near the lower edge |
| Residual topography, ocean: mean | +64 → +5 m | −59 ± 2 | within 50 m of zero | yes |
| Residual topography, continents: RMS | 300 → 107 m | −193 ± 7 | ≤ 200 m | yes |

Residual topography is what isostasy and flexure do not explain: swells, hotspots and blanketing.

Other numbers from the same runs:
- Land above 1 km falls from 28.2 to 23.9 % (−4.3 ± 0.9 points; Earth 25.5 %); land above 3 km stays at
  2.6 %. The highest point falls from 4806 to 4656 m (−150 ± 44).
- **Continents flood slightly more.** The table shows no change on `basalt1` to `basalt16`, but 20 other seeds of a
  review (`plover1` to `plover20`, same span) lose 0.40 ± 0.17 points of land, and their drowned share of
  continental crust grows by 1.14 ± 0.49 points. Pooled with our 32 seeds: land **−0.17 ± 0.11** points, drowned
  crust **+0.47 ± 0.32** points. Sea level falls with the continents (234 → 200 m on the isostasy datum, −34 ± 20),
  which makes up for most of their lower height. Land below 100 m grows from 11.2 to 12.0 % (+0.8 ± 0.4 points).
- **Height is clearly steadier, the outline slightly better at most.** The review finds the same for height
  (199 → 109 m) and +0.009 ± 0.005 for the overlap of quiet land and sea.
- **The criterion for high land is missed.** Met on the first 16 seeds, missed on the next 16 (`gneiss1` to
  `gneiss16`, run later for §11.8: −1.3 ± 0.3 points against 1.0, 8.9 → 7.5 %), at the limit over all 32
  (−1.0 ± 0.2, 8.3 → 7.3 %). Every other criterion holds on those
  seeds too. Mean land over all 32: 856 → 797 m, Earth's value.
- In 200–700 Myr land above 2 km falls by 0.9 ± 0.5 points (7.1 → 6.1 %), after 1300 Myr by
  0.5 ± 0.4 points. **High land was already short of Earth and R9 makes it slightly shorter.** Swells had
  been covering part of a shortage of thick crust. Its cause lies in mountain building and erosion.
- Largest residual topography: ocean 1906 → 1169 m, continents 1863 → 679 m. These are the highest cell of each
  sampled time (every 50 Myr), averaged over times and then seeds. The highest cell of all ocean samples stands at
  2199 m: the ±1 km cap holds the mantle swells only, and hotspot swells (up to 1.5 km) come on top. In most worlds
  the ocean residual peaks at 1.5–2.1 km over a hotspot. Ocean residuals on Earth peak at about ±1 km (Hoggard et al. 2016).
- 99th percentile of residual topography over continents: 1204 → 339 m (−865 ± 21), averaged the same way.
- **Weaker gravity loses more high land.** Four seeds each, 200–500 Myr, measured by a review: land above 2 km falls by
  6.9 ± 1.7 points at half of Earth's radius (28.4 → 21.5 %) and by 4.9 ± 0.7 points at 0.6 g (22.4 → 17.5 %).

### 11.3 The quiet-land test
`tests/quiet_land.rs` follows each parcel for 50 Myr and averages the absolute height change of quiet land
over eight seeds, 200–400 Myr. R9 gives 106 m (seeds 65–140), and the same test on master, which is R9's
change reverted, **fails** at 194 m (seeds 158–212). It adds about 80 s on a busy 4-core machine.

Where the limit of 135 m comes from, per 50 Myr:

| Process | Published | per 50 Myr |
|---|---|---|
| Mantle topography | passive margins sank up to 350 ± 150 m in 140 Myr (Müller et al. 2018, Gondwana Research); New Jersey 105–180 m in 70 Myr (Müller et al. 2008, Science 319:1357) | 125 m |
| Sea level | 170 m (85–270) above today in the Late Cretaceous (Müller et al. 2008) | 105 m |
| Denudation of old interiors after rebound | 2.5–5 m/Myr; the surface falls by 0.15 of it | 30 m |

Their root sum of squares is 166 m, and a normal distribution of that width has a mean absolute value of
0.8 × 166 ≈ 135 m.

What this limit is worth:
- **The sources are unread.** The figures come from search summaries of the papers and their abstracts;
  the papers could not be opened. Read them before relying on the number for anything else.
- **The limit was proposed after the first results were known** (about 196 m on master and 95 m with R9
  in the diagnosis). It was not chosen blind. The derivation uses no result of ours, and the limit was
  not changed afterwards.
- **It is generous.** It treats the largest published margin subsidence as typical. A typical Earth value
  is probably lower, so passing does not prove that quiet land is as steady as Earth's.

### 11.4 What R9 does not solve
- **Copying errors.** Every resample moves crust to the nearest cell, and plate events trigger about eight
  per 50 Myr. That alone lowers the land overlap to about 0.85. A separate change will let parcels keep
  their true position.
- **Active margins.** Land near subduction zones changes more than quiet land does: about 16 % of the land of
  an isolated continent is lost or gained there in 50 Myr, against 10 % on quiet ground (diagnosis on
  master 0.16.22, 8 seeds). Continental crust there is still thinned toward the passive-margin profile
  while arcs thicken it.
- **The pattern of the swells.** Most ocean floor still lies outside every swell. A long-wavelength field
  is R19's task.

### 11.5 Images
Elevation maps of terraforge, alpha, kepler and basalt1 at Standard quality, before and after. The round
domes that single swells raised inside continents (alpha, basalt1) and the pale bulges on the
ocean floor are gone. Mountain belts, shelves and coasts look alike, and no artifacts were seen. The
histories drift apart, so continents stand in other places. basalt1 is clearly lower with R9: 52 % of its
land lies below 200 m, against 39 %.

### 11.6 Record only: relief gate and scorecard
Four seeds (terraforge / alpha / kepler / beta), Standard, master → R9. Single histories that differ in
their tectonics, so read single seeds with care.

| | 400 Myr | 2000 Myr |
|---|---|---|
| R7 aggregate | 0.942 / 0.959 / 0.859 / 0.866 → 0.919 / 0.929 / 0.871 / 0.920 | 0.896 / 0.870 / 0.895 / 0.904 → 0.918 / 0.861 / 0.761 / 0.909 |
| mean aggregate | 0.907 → 0.910 | **0.891 → 0.862** |
| mean land (m) | 813 / 731 / 523 / 976 → 833 / 701 / 522 / 800 | 949 / 782 / 622 / 967 → 768 / 642 / 613 / 649 |
| land ≥ 2 km (%) | 7.0 / 7.6 / 5.2 / 12.4 → 7.7 / 6.8 / 5.3 / 7.8 | 9.3 / 5.2 / 6.1 / 6.7 → 7.9 / 4.2 / **2.4** / 4.4 |
| failed metrics | 3 → 0 | 3 → 4 |

- The 2000 Myr drop is measured on 40 seeds in §11.9.
- Relief gate at 400 Myr: coast 0–100 km 208 / 213 / 151 → 235 / 203 / 163 m (terraforge / alpha /
  kepler), all below the 250–350 m band on both builds; peaks 6.8 / 7.5 / 8.2 → 7.0 / 7.0 / 6.8 km; land ≥ 2 km
  7.5 / 8.4 / 5.9 → 7.7 / 7.6 / 6.5 %. Interiors stand above the coast on every seed.

### 11.7 Side effect: shallower oceans at low gravity
At 0.3 g sea level settles lower with R9, and oceans are shallower. After 30 Myr:

| 0.3 g | master | R9 | difference |
|---|---|---|---|
| Sea level, 13 seeds of the review | | | −678 ± 104 m |
| Sea level, `gneiss1` to `gneiss16` | −1167 m | −1618 m | −451 ± 112 m |
| Sea level, all 29 seeds | | | **−553 ± 79 m** (−27 to −1253 m) |
| Median depth over oceanic crust, `gneiss` seeds | 3828 m | 3476 m | −352 ± 111 m |
| Worlds with the sea below a new ridge crest | 1 of 29 | 9 of 29 | |
| Oceanic crust above the sea, `gneiss` seeds | 1.3 % | 0.4 % | −0.9 ± 0.2 points |

- **Cause:** the starting sea level is solved for the requested ocean share (71 %). At 0.3 g that share falls
  in a sparse stretch between continents and ocean floor, where little area spans kilometers of height.
  Small changes in relief then move sea level far. The old 2 km swells had partly filled the stretch.
- **Older root cause, a follow-up:** crust is counted by its load, so a planet with weak gravity starts with crust that
  is 1/g times thicker, while the depth of the ocean floor does not change. That stretches the gap on small planets. Master is just as
  sensitive: its own seeds span 2.7 km of sea level at 0.3 g.
- **Effect:** land starts at 29 % on both builds. In 9 of 29 worlds the sea lies below the height of an
  unloaded new ridge crest (−2600 m), so ridges can stand as land. Less oceanic crust is dry than on master
  all the same, because fewer swells lift it. At 1 g and 2 g median depths change by less than 70 m
  (four seeds).
- **A test needed another world.** `the_sea_lays_down_the_same_sediment_at_any_gravity` needs more than 20
  cells of deep floor at 0.3 g. By its own filter (deeper than 4900 m) its old world has 62 on master and
  none with R9. (An earlier version of this note said 39, counted below 5100 m.) It now uses the seed
  `basalt1`, and all its limits are unchanged.

### 11.8 A variant with the old swell heights, not adopted
The variant keeps the old source heights (swells 0.9–2.1 km, sags 0.3–0.8 km) and takes the cap, the mean
removal, the lithosphere filter, the hotspots and the blanketing of R9. The rule was written down before the
runs: adopt it only if it meets every criterion of §11.2, brings the ocean floor closer to Earth's ±1 km,
looks natural, and does not lower the scorecard by more than one standard error. Seeds `gneiss1` to `gneiss16`, as in §11.2:

| Quantity | master | R9 | variant | variant − R9 |
|---|---|---|---|---|
| Height change of quiet land per 50 Myr | 194 m | 110 m | 120 m | +10 ± 2 |
| Land overlap | 0.785 | 0.789 | 0.798 | +0.009 ± 0.011 |
| Land share | 26.9 % | 26.8 % | 27.1 % | +0.3 ± 0.1 |
| Mean land | 901 m | 840 m | 847 m | +7 ± 10 |
| Land above 2 km | 8.9 % | 7.5 % | 7.6 % | +0.0 ± 0.3 |
| Continental crust under the sea | 23.2 % | 23.4 % | 22.5 % | −0.9 ± 0.4 |
| Ocean residual, 99th percentile | 1060 m | 521 m | 936 m | +415 ± 6 |
| Ocean residual, RMS | 216 m | 108 m | 188 m | +80 ± 2 |
| Ocean residual, mean | +61 m | +4 m | +2 m | −2 ± 1 |
| Continental residual, RMS | 289 m | 110 m | 129 m | +19 ± 2 |
| Ocean floor flattened at the cap | – | 0.01 % | 1.0 % | |
| Largest flat patch, median width | – | 0 km | 1290 km (up to 2240) | |
| Sea level at 0.3 g against master | – | −451 ± 112 m | −166 ± 30 m | |
| Scorecard at 2 Gyr (14 seeds, climate of 0.16.23) | 0.862 | 0.879 | 0.837 | −0.042 ± 0.017 |

**R9 stays as it is.** The variant fails two conditions:
- **High land:** it loses 1.3 points of land above 2 km, over the limit of 1.0. R9 misses the limit equally on
  these seeds, so this does not separate the two.
- **Natural look, the reason that separates them:** maps of the residual relief show flat-topped discs about 1300 km wide wherever a swell
  is cut off at the cap; almost every sampled time has one. Elevation maps of four worlds hide them under the
  texture of the floor.

It meets both numeric limits set for the flat patches: 1.0 % of the ocean floor lies at the cap (limit 2 %), and
the median patch is 1290 km wide (limit 1500 km).

**The scorecard is no reason against it.** 40 seeds were planned and 14 finished. On those the variant scores
0.042 ± 0.017 below R9, but R9 itself scores 0.033 ± 0.013 below master on the review's 24 seeds, and both are 2.5
standard errors between histories that differ by 0.07 anyway (§11.9). On the same continents (40 seeds) the variant
scores **0.003 ± 0.001 better** than R9.

**What speaks for it:** its ocean floor is closer to Earth's range, and the low-gravity shift shrinks by
two thirds. Four of the 16 `gneiss` worlds and two of the 16 `basalt` worlds lie below 500 m with R9. A cap
that rounds the swells off instead of cutting them could keep both advantages; it was not tested.

### 11.9 The scorecard at 2000 Myr
A review measured 0.875 → 0.841 (−0.035 ± 0.013, failed metrics 29 → 37) on 24 seeds without kepler, so the
drop is not one world's. Repeated on this engine with those seeds, 16 `gneiss` seeds and 16 further seeds from that
review's later check, Draft:

| R7 aggregate | seeds | master → R9 | difference | failed metrics |
|---|---|---|---|---|
| Review's first seeds | 24 | 0.874 → 0.841 | −0.033 ± 0.013 | 30 → 40 |
| `gneiss` seeds | 16 | 0.861 → 0.877 | +0.016 ± 0.019 | 21 → 22 |
| Review's later seeds | 16 | 0.867 → 0.841 | −0.025 ± 0.017 | 18 → 22 |
| **All** | 56 | 0.868 → 0.851 | **−0.017 ± 0.009** | 69 → 84 |

**Direct and indirect.** Swapping only the topography at 2000 Myr, with crust, plates and positions kept and the
sea level solved again for the same water, shows what R9 costs directly. The rest is indirect: R9 changes the
course of the history.

| Part | seeds | difference |
|---|---|---|
| Direct, on master's histories | 40 | −0.008 ± 0.002 |
| Direct, on master's histories | review's later 16 | 0.000 ± 0.003 |
| Direct, on R9's histories | review's later 16 | −0.007 ± 0.003 |
| Direct, on master's histories | all 56 | −0.006 ± 0.002 |
| Indirect (total less the line above) | all 56 | −0.011 ± 0.009 |

- **The swap shows only the direct cost.** It says nothing about what R9 does to the history before.
- **The indirect part is not distinguishable from scatter.** After 2 Gyr the two builds have different
  continents, and one pair differs by 0.07 (standard deviation), up or down. That does not show it to be zero:
  **a real total loss of up to about 0.035 cannot be excluded** (two standard errors).
- **The direct cost on 40 seeds** is hypsometry (−0.022 ± 0.004: land above 2 km −0.8 points, land above 1 km
  −3.0 points, shelf area −0.35 points) and the ocean group (−0.019 ± 0.004: passive shelves 10 ± 1 km
  narrower). Climate does not move (+0.002 ± 0.004).
- **Most of the additional failures on 40 seeds are climate and land above 3 km:** the Köppen distance fails 2 → 6
  times, land above 3 km 4 → 9, although its mean does not change (2.3 %).
- **Latitude explains little.** With R9, 1.8 ± 1.3 points more of the land lies poleward of 60°. Across the 40
  pairs that shift explains 1 % of the variation in the climate score and 5 % in the aggregate.
- Plate forces read no elevation, so no route by which R9 would steer continents poleward is known.
