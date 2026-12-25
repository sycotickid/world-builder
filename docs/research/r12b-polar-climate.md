# R12b: polar climate (ice-sheet hysteresis, ocean overturning, fog-desert gate)

Follow-up to R12 (`climate-coupling.md` §C3/C6/C9, PR #3). R12 left a polar bias. On the
procedural seeds Köppen E is far too high: terraforge 28 % and kepler 41 %, almost all of it
EF ice sheet, against Earth's ≈ 13 %. D is too low (kepler 2 %). R12's marine-inversion cap
also moved C (−2 to −2.7 points) to B (+1.8 to +4.2, mostly BW). On the Earth harness the
Köppen shares A/B/C/D/E were 18.3/31.6/8.3/23.6/18.1 against Peel et al. (2007)
19.0/30.2/13.4/24.6/12.8.

This note diagnoses the bias, describes the physics added on `feature/r12b-polar-climate`
(engine 0.15.24), lists what was tried and rejected, and records what is still open.

## 1. Diagnosis

The `climate_preview` seed QA now prints, for each |latitude| band, the land share, the
Köppen E share, how much of that E carries an ice sheet, and the D share. At R12 head:

| Seed | E in 45–55° band (iced) | E in 55–65° band (iced) | Land poleward of 55° |
|---|---|---|---|
| terraforge | 35 % (32 %) | 68 % (63 %) | 26 % |
| kepler | 87 % (83 %) | 100 % (98 %) | 33 % |
| beta | 13 % (12 %) | 43 % (38 %) | 17 % |

The E excess is ice sheets reaching 45–55°: Laurentide-like sheets that never melted. A
diagnostic run with the ice sheets switched off showed:

- kepler: E 28 % (EF 8 %), D 15 %;
- terraforge: E 14 %, D 31 %.

kepler is also a special case: its land at 45–90° is a 1.2–1.4 km high plateau, and its
bare-ground summers there are only 0–6 °C.

The cause is in `climate/icesheet.rs` (engine 0.13.1). With ice-age cycles the search
starts from the glacial-maximum extent and keeps a sheet while its integrated surface mass
balance under *today's* climate is non-negative. Three things are missing:

1. **No interglacial test.** Hysteresis is real (Abe-Ouchi et al. 2013; Robinson, Calov &
   Ganopolski 2012). But the Laurentide and Fennoscandian sheets did not survive the early
   Holocene summer-insolation peak, while Greenland did (it also survived the Eemian, in
   reduced form). A sheet exists today only if it survived the warmest part of the
   present interglacial. The model only asked whether a sheet survives today.
2. **No elevation desertification.** Snowfall on the sheet was the bare-ground
   precipitation, even though the surface stands up to 2.8 km higher in air 18 K colder.
   Antarctic and Greenland accumulation scales with the Clausius–Clapeyron rate of the
   surface temperature, ≈ 5–7 % K⁻¹ (Frieler et al. 2015; Huybrechts 2002). Without this
   term, the interior of a large sheet over-accumulates several-fold and can feed any
   ablation margin.
3. **Albedo cooling independent of size.** Every ice cell felt the full ice-albedo summer
   cooling (≈ 10 K at 55° in June), even a single-cell cap. Air blowing onto a small cap
   keeps the temperature of the bare land upwind and adjusts only over a fetch of a few
   hundred kilometres (glacier-wind boundary layers: Oerlemans & Grisogono 2002). A large
   sheet makes its own cold air, which drains to every margin as katabatic flow (Parish &
   Bromwich 1987).

On Earth the harness also showed a bias that is not specific to ice sheets, in
three parts:
- The Norwegian Sea is −16.5 °C in January (observed 7 °C), with an SST anomaly of zero.
- ET covers 4.6 % of all land in the 60–70°N band. This is mostly a summer cold bias in
  Alaska, NE Siberia, NW Canada and Scandinavia (warmest month 5–9 °C against ≈ 13–16).
- Zonal-mean T is 1.5–2.5 K too cold at 50–80°N and too warm in the subtropics.

The overturning heat transport causes part of this:

4. **The overturning's warm limb stopped at 62°.** `ocean.rs` applied the upper-ocean
   overturning drift only between 15° and 62°. A halocline cap then zeroed every warm
   anomaly where the annual air temperature is below 4 °C. The Atlantic inflow never
   reached the Nordic Seas, and the cap locked the sea into a frozen state. (The cap
   checked the frozen sea's own temperature, not the temperature the inflow would set.)
5. **No net poleward ocean heat transport.** The SST anomalies are energy-neutral per
   latitude band by design: the EBM diffusion carries all the net transport. The real
   overturning carries ≈ 1 PW north at 25–40°N, about a fifth of the total
   (Trenberth & Caron 2001). A circumpolar channel shuts that transport off: the Drake
   Passage isolates Antarctica (Toggweiler & Bjornsson 2000). The EBM had one
   diffusivity for both hemispheres.

On C → B: R12's inversion proxy is `1.0·ΔSST_cold + 1.5·subsidence`. The subsidence term
alone reaches the cap threshold over the whole subtropical high, the western sides of the
oceans included. Stratocumulus decks and fog deserts, however, sit over cold upwelled water. The
lower-tropospheric stability that controls them is set mostly by the sea-surface
coldness, because the free troposphere above is nearly uniform (Klein & Hartmann 1993;
Wood & Bretherton 2006). Over warm water the boundary layer convects through the inversion.

## 2. What was implemented (engine 0.15.24)

All terms are computed from the simulated fields, so procedural worlds and the Earth harness
run the same code with no Earth-specific settings.

1. **Interglacial-optimum survival** (`icesheet.rs`). With ice-age cycles the glacial
   extent first retreats to the extent that survives a warmer optimum. The optimum is
   `+1.0 K × (0.5 + 1.5·|sin φ|)`: 1.8 K at 60° and 2 K at the poles, matching the Holocene
   thermal maximum of +1.6 ± 0.8 K in the western Arctic (Kaufman et al. 2004). Next,
   cells that gain mass as bare ground today are added. Finally the extent re-settles
   under today's climate without advancing: a sheet that melted in the optimum does not
   regrow within ≈ 10 kyr. Without ice-age cycles the old path is kept (grow from today's
   accumulation areas).
2. **Clausius–Clapeyron accumulation.** Snowfall on the sheet is scaled by
   `exp(−0.07 K⁻¹ · Γ · rise)`, so a 3 km dome receives ≈ 25 % of the bare-ground
   snowfall. The Earth harness keeps imported ice-surface topography (`rise` = 0), so this
   term acts on procedural worlds only.
3. **Sheet-size albedo share.** The albedo cooling is multiplied by
   `1 − exp(−R/400 km)`, where `R = H_max²/(2·h₀)` is the sheet's radius from its Nye
   profile. A 50 km cap feels < 10 % of the cooling; a 1000 km sheet feels > 90 %, at its
   margins too (katabatic outflow). The glacial-start test keeps the full share, because
   the glacial extent is a large-scale state. The present-day bare-ground test uses none.
4. **Overturning into polar-connected seas** (`ocean.rs`). Ocean cells poleward of 45°
   whose connected high-latitude ocean reaches 75° carry the overturning drift to 65–80°.
   This is the Atlantic inflow into the Nordic Seas (Hansen & Østerhus 2000). Basins that
   end at a coast, like the North Pacific behind the Bering Strait, keep the old turn-back
   near 60°. The halocline cap now uses `T_air + anomaly`: water warm enough to keep the
   sea open stays at the surface. The Arctic halocline forms only where the surface
   freshens and cools (Aagaard, Coachman & Carmack 1981).
5. **Overturning diffusivity** (`ebm.rs`). A hemisphere without a circumpolar channel gets
   15 % more extratropical diffusivity, from the Hadley edge to 60–80°, standing in for the
   overturning's net poleward heat transport. The same channel test (shared helper
   `ocean::overturning`) already switched the ocean overturning on and off.
6. **Fog-desert gate** (`moisture.rs`). The subsidence part of the inversion proxy is
   multiplied by `smoothstep(0, 2 K, ΔSST_cold)`. Marine-inversion deserts therefore form
   only on coasts with water colder than the zonal mean, i.e. upwelling eastern-boundary
   coasts.

## 3. Results

### Earth harness (Standard, `earth_climate --ignored`)

| Metric | R12 head (0.15.12) | R12b (0.15.24) | Observed |
|---|---|---|---|
| Zonal RMSE T all / land | 1.74 / 1.95 K | **1.66 / 1.67 K** | – |
| Zonal RMSE P all / land | 328 / 183 mm | 334 / 178 mm | – |
| Zonal T land 50–60 / 60–70°N | −1.6 / −9.4 °C | −0.3 / −7.0 °C | 0.3 / −7.2 |
| Global mean T | 14.8 °C | 15.1 °C | 14.2 |
| Köppen A/B/C/D/E | 18.3/31.6/8.3/23.6/18.1 | 18.4/31.1/8.8/**24.6**/17.0 | 19.0/30.2/13.4/24.6/12.8 |
| ET / EF | 7.2 / 11.0 | 6.5 / 10.5 | – |
| Greenland ice | 91 % | **75 %** | ≈ 80 % |
| Ice outside Antarctica and Greenland | 1.15 % of land | **0.23 %** | ≈ 0.3 % |
| Antarctica ice | 100 % | 100 % | 99.7 % |
| Norwegian Sea Jan / Jul T | −16.5 / 3.0 °C | −8.9 / 8.0 °C | 7 / 11 |
| Namib / Atacama coast P | 81 / 153 mm | 99 / 169 mm | ≈ 100 / 30 |
| Polar P ratio N / S | 0.52 / 0.54 | 0.51 / 0.53 | 1 |

The targets set for this round were E ≤ 15 % and C ≥ 11 %. **Neither is met on Earth**
(E 17.0 %, C 8.8 %). The remaining E is ET in 60–70°N: summers 5–9 °C too cold in
Alaska, NE Siberia, NW Canada and Scandinavia, next to marginal seas that freeze in
the model (North Sea and Baltic: March −9 °C against ≈ 0–6 °C). The remaining C deficit
has three parts: the dry subtropical east coasts (SE China, SE USA, E Australia: ≈ 400 mm
against 1000–1500 mm), W European winters ≈ 6 K too cold (January −5 °C against
1 °C), and Mediterranean winters 4 K too cold. All three predate R12. They need
(a) a seasonal mixed layer or (b) the zonally asymmetric subtropical highs proposed in
R12; see §5.

### Procedural seeds (Standard, `climate_preview` [qa], land %)

| Seed | A | B | C | D | E (EF) | polar land ice N/S |
|---|---|---|---|---|---|---|
| terraforge | 19.7 → 21.7 | 22.7 → 21.0 | 10.4 → 12.2 | 19.2 → 30.1 | 27.9 → 15.1 (23.1 → 7.4) | 98/78 → 56/21 |
| alpha | 17.7 → 20.0 | 20.4 → 17.9 | 14.2 → 16.8 | 36.1 → 41.3 | 11.6 → 4.0 (7.2 → 1.2) | 12/76 → 1/48 |
| kepler | 23.3 → 23.4 | 27.0 → 26.1 | 6.5 → 7.6 | 2.2 → 2.9 | 41.0 → 40.0 (39.0 → 35.0) | 100/100 → 94/98 |
| beta | 19.3 → 21.6 | 32.1 → 28.6 | 9.2 → 10.2 | 24.0 → 30.0 | 15.4 → 9.6 (11.0 → 5.1) | 62/89 → 7/68 |

"R12 head → R12b". The R12 base (master climate 0.13.1) had B 19.0 / 18.6 / 24.2 / 27.9.

Outcomes:
- B is now below R12 head on every seed, but still above the R12 base on terraforge,
  kepler and beta. The fog-desert gate removes only part of R12's BW gain; the rest comes
  from R12's eddy-mixing barrier, which this round does not touch.
- C rises on every seed and D recovers.
- kepler remains the exception, with D 2.9 % and E 40 %. Without any ice sheet its land
  poleward of 55° (33 % of all land, mean bedrock 1.2 km) already has warmest months of
  0–6 °C (E 28 %, ET 20 %). Once glaciated, its 3 km dome survives the optimum on its own
  height and albedo. I consider this physically justified, a northern Antarctica, but it
  is a judgement call.
- alpha has little polar land left in E (4 %). Its land at 75–90°N has ≈ 14 °C summers
  in the model, which is an EBM polar-summer issue outside this round.

## 4. Tried and rejected

- **A uniform midlatitude diffusivity boost in both hemispheres** (+15 % to +100 % at
  30–70°). It fixes NH summers but warms Antarctica 3–6 K. At +50 % the T RMSE rises to
  2.4 K and Greenland melts to 61 %. Restricting the boost to hemispheres with an
  overturning (item 5) keeps the NH gain without the Antarctic cost.
- **A deeper constant mixed layer poleward of 40°** (100–200 m instead of 40 m). Winters
  warm, but summers cool more, and ET rises (7.2 → 9.1–10.6 %).
- **A winter-only deep mixed layer** (heat capacity switched by season). It runs away to
  +17 K: without an entrainment flux tied to a subsurface reservoir, the switch rectifies
  energy. A proper fix needs an entrainment scheme with a tracked subsurface temperature.
- **A lower forest–snow threshold** (canopy from 2–10 °C warmest month instead of
  6–14 °C): E −0.3, no real gain. The cold bias is in summer, when no snow is lying.
- **A stricter fog-desert gate** (3.5 K): B −0.2 at most, and Namib/Atacama get wetter
  (122/198 mm).
- **Using the local distance to the margin, not the sheet size, for the albedo share.**
  Margins of large sheets then ablate as if they were bare land, and polar sheets
  collapse. Katabatic flow argues against this, so it was replaced by the sheet-size form.

## 5. Open items and next steps

1. **Seasonal mixed layer with entrainment** (Kraus–Turner type, or a two-layer slab with
   winter entrainment toward the annual-mean subsurface temperature). This keeps marginal
   seas (North Sea, Baltic, Bering, Okhotsk) from freezing and should fix the 60–70°N
   summer bias and the W European winter. It is the largest remaining lever for both
   E and C.
2. **Zonally asymmetric subtropical highs** (from R12): needed for C on the east coasts.
3. **Priestley–Taylor PET** for the B/C aridity split and for runoff. It was not needed
   for the Köppen split, which uses the Kottek precipitation thresholds rather than PET.
4. The global mean T is now 0.85 K warm (less ice and sea-ice albedo). A small retune of
   the OLR constant should follow once (1) lands.

## References

- Aagaard, K., Coachman, L. K. & Carmack, E. (1981). On the halocline of the Arctic Ocean.
  *Deep-Sea Res.* 28A:529–545.
- Abe-Ouchi, A. et al. (2013). Insolation-driven 100,000-year glacial cycles and hysteresis
  of ice-sheet volume. *Nature* 500:190–193. doi:10.1038/nature12374
- Frieler, K. et al. (2015). Consistent evidence of increasing Antarctic accumulation with
  warming. *Nature Clim. Change* 5:348–352. doi:10.1038/nclimate2574
- Hansen, B. & Østerhus, S. (2000). North Atlantic–Nordic Seas exchanges. *Prog. Oceanogr.*
  45:109–208.
- Huybrechts, P. (2002). Sea-level changes at the LGM from ice-dynamic reconstructions of
  the Greenland and Antarctic ice sheets during the glacial cycles. *Quat. Sci. Rev.*
  21:203–231.
- Kaufman, D. S. et al. (2004). Holocene thermal maximum in the western Arctic (0–180°W).
  *Quat. Sci. Rev.* 23:529–560.
- Klein, S. A. & Hartmann, D. L. (1993). The seasonal cycle of low stratiform clouds.
  *J. Climate* 6:1587–1606.
- Oerlemans, J. & Grisogono, B. (2002). Glacier winds and parameterisation of the related
  surface heat fluxes. *Tellus* 54A:440–452.
- Parish, T. R. & Bromwich, D. H. (1987). The surface windfield over the Antarctic ice
  sheets. *Nature* 328:51–54.
- Peel, M. C., Finlayson, B. L. & McMahon, T. A. (2007). Updated world map of the
  Köppen–Geiger climate classification. *HESS* 11:1633–1644.
- Robinson, A., Calov, R. & Ganopolski, A. (2012). Multistability and critical thresholds
  of the Greenland ice sheet. *Nature Clim. Change* 2:429–432.
- Toggweiler, J. R. & Bjornsson, H. (2000). Drake Passage and palaeoclimate. *J. Quat.
  Sci.* 15:319–328.
- Trenberth, K. E. & Caron, J. M. (2001). Estimates of meridional atmosphere and ocean
  heat transports. *J. Climate* 14:3433–3443.
- Wood, R. & Bretherton, C. S. (2006). On the relationship between stratiform low cloud
  cover and lower-tropospheric stability. *J. Climate* 19:6425–6432.
