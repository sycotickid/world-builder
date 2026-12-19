# Climate–tectonics coupling and climate bias fixes: research notes for Terracana

**Scope.**
- How tectonics and geography set long-term climate: the silicate-weathering thermostat, CO₂ outgassing against weathering, and snowball triggers.
- How mountains and continents shape rainfall: orographic precipitation at coarse resolution, rain shadows, monsoons, supercontinent climates, and ocean gateways.
- Concrete, literature-grounded fixes for the climate biases still listed in `docs/earth-validation.md`.

**What the sim does now** (SPEC §6.2 step 9, §6.6).
- **Carbon cycle** (`co2Evolution: tectonic`, optional): CO₂ rises with outgassing (ridge length and arc activity) and falls with silicate weathering (∝ exposed mountain area × warmth × runoff from a cheap annual climate).
- **Phase F climate**
  - A two-tile Budyko–Sellers energy balance model (EBM), with maritime advection, cold-air outbreaks and Bowen-ratio desert heating.
  - Circulation from the thermal Rossby number, with thermal highs and lows at 1.2 hPa/K and lows over warm SST anomalies.
  - Stommel gyres plus semi-Lagrangian ocean heat transport (OHT), including −3.5 K upwelling coasts.
  - Moisture advection with transient-eddy mixing. Precipitation comes from orographic lift, convergence, fronts, warm advection and convection, with a trade-inversion cap on background convection.
- **Earth scores** (0.13.1): zonal RMSE T 1.75 K and P 335 mm.
- **Remaining biases:**
  - India and the Amazon are too dry.
  - Subtropical east coasts get ≈ 400 mm against 1000–1500 mm.
  - The Namib and Atacama get 460–510 mm against 30–100 mm.
  - Midlatitude land is 1.8× too wet.
  - Western Europe in January is 6 K too cold, and the Norwegian Sea freezes.
  - Ice covers 1.3 % of land outside the two big sheets, against ≈ 0.3 %.

> **Verification note.** Every citation was checked for existence and bibliographic details by web search or fetch, and the key equations were read from the papers or reviews where noted. The session's web-search quota ran out near the end. A few classic numbers and sources I could not re-check are marked *(unverified)*. Treat them as leads, not facts.

---

## 1. Silicate-weathering thermostat

### 1.1 Concept

Walker, Hays & Kasting (1981), *JGR* 86:9776–9782, proposed the thermostat:
- Ca–Mg silicate weathering followed by carbonate burial is the long-term CO₂ sink.
- Its rate rises with temperature and runoff, so it feeds back negatively on CO₂ and stabilises climate against a brightening Sun and changing outgassing.

At steady state on > 1 Myr timescales, **weathering sink = volcanic and metamorphic outgassing**. The carbon reservoir of the ocean and atmosphere turns over in ~10⁵ yr, so on our 2 Myr step CO₂ is always effectively at that steady state.

### 1.2 GEOCARB-style kinetic formulation

[Berner & Kothavala (2001), GEOCARB III](https://doi.org/10.2475/ajs.301.2.182), *Am. J. Sci.* 301:182–204. Read from the paper's text.
- **Temperature/runoff feedback:** `f_B(T) = exp(ACT·(T − T₀)) · [1 + RUN·(T − T₀)]^0.65`, with:
  - `ACT = E/(R·T²)`;
  - standard **E = 15 kcal/mol ≈ 63 kJ/mol → ACT = 0.09 K⁻¹**, with sensitivity runs at 10 and 20 kcal/mol (≈ 42 and 84 kJ/mol);
  - **RUN = 0.045 K⁻¹** for cold (glaciated) periods and 0.025 K⁻¹ for warm periods.
- **Greenhouse response:** `ΔT = Γ·ln(RCO₂)`, with Γ = 4.0 K (cold periods) or 3.3 K (warm), i.e. ≈ 2.3–2.8 K per CO₂ doubling.
- **Solar response:** Ws = 7.4 K.
- **Other factors:**
  - f_R(t), uplift/relief, derived from Sr isotopes;
  - f_E(t), plants: 0.25 before the Devonian;
  - GEOG(t), paleogeography;
  - a CO₂ fertilisation exponent FERT = 0.4;
  - seafloor basalt weathering ∝ spreading.
- The paper notes that **the CO₂ result is much more sensitive to ACT than to RUN.**

Computed for this note: f_B = 0.54 at ΔT = −5 K, 1.27 at +2 K, 1.79 at +5 K and 3.13 at +10 K (cold-period values).

**Field activation energies.**
- [West, Galy & Bickle (2005)](https://sseh.uchicago.edu/doc/West_et_al_2005.pdf), *EPSL* 235:211–228: in the *kinetically limited* regime, weathering scales with runoff, with √(erosion rate), and with **E = 74 ± 29 kJ/mol**.
- Other catchment studies give ~59–63 kJ/mol (SiO₂ and Na fluxes; source seen only in a search snippet).
- Some planetary models use 38 kJ/mol.
- **Usable range: 40–75 kJ/mol, default 63.**

### 1.3 Supply against kinetic limits

- **Regimes.** At low erosion rates, weathering is **supply-limited**: fresh mineral supply is exhausted and the rate follows erosion, not climate. At high erosion it is **kinetically limited**, and climate (T, runoff) controls it.
  - [West 2012](https://doi.org/10.1130/G33041.1), *Geology* 40:811–814: the effective weathering-zone thickness varies little across orders of magnitude of denudation rate.
  - [West et al. 2005](https://sseh.uchicago.edu/doc/West_et_al_2005.pdf).
- **Hydrologic regulation.** [Maher & Chamberlain (2014)](https://doi.org/10.1126/science.1250770), *Science* 343:1502–1504; equations read from the paper.
  - Solute concentration `C = C_eq · (τ·Dw/q) / (1 + τ·Dw/q)`, with τ = e² and q the runoff (m/yr). The flux is W = C·q.
  - The Damköhler coefficient `Dw = L_f·R_n,max·f_w / C_eq` (m/yr) bundles flow-path length, maximum reaction rate and fresh-mineral supply.
  - **Active mountain belts: Dw > 0.03 m/yr. Cratons: much lower.** Dw spans about ×100 among modern rivers.
  - Weathering fluxes plateau once runoff exceeds ~τ·Dw. The climate feedback is therefore **strongest in rapidly eroding, high-relief terrain**, weak on low-relief cratons, and strongest overall when global topography is high (like today).
- **This note's evaluation** of the Maher & Chamberlain function (flux W in m·C_eq per yr):

  | Dw (m/yr) | q = 0.1 | q = 0.3 | q = 1 | q = 3 m/yr |
  |---|---|---|---|---|
  | 0.001 (craton) | 0.007 | 0.007 | 0.007 | 0.007 |
  | 0.003 | 0.018 | 0.021 | 0.022 | 0.022 |
  | 0.03 (orogen/craton divide) | 0.069 | 0.127 | 0.181 | 0.206 |
  | 0.3 (very active orogen) | 0.096 | 0.264 | 0.689 | 1.275 |

  Cratons barely respond to runoff. Orogens respond almost linearly. Uplift raises the sink about ×10–100 per unit area.

### 1.4 Outgassing and the snowball connection

- **Outgassing** is ridge production (∝ spreading rate × ridge length), plus arcs (∝ subduction flux, especially of carbonate-bearing sediment), plus plumes/LIPs, plus metamorphic decarbonation in collisional orogens. Modern subaerial plus submarine volcanic CO₂ is a few hundred Mt CO₂/yr *(order of magnitude; specific estimates unverified this session)*.
- **Continental break-up and runoff.** [Donnadieu et al. (2004)](https://doi.org/10.1038/nature02408), *Nature* 428:303–306: Rodinia's break-up raised continental runoff, and with the weathering of fresh break-up basalts (traps) this cut CO₂ by **≈ 1320 ppm** in their model, enough to trigger a snowball.
- **Snowball dynamics.** [Hoffman et al. (2017)](https://doi.org/10.1126/sciadv.1600983), *Sci. Adv.* 3:e1600983:
  - grounded ice at sea level at all latitudes in two Cryogenian glaciations, with globally synchronous onset and termination (Sturtian onset);
  - a frozen surface reverses the tropical Hadley circulation and makes an equatorial desert;
  - tropical ice sheets flow faster as CO₂ rises.
- **Mechanism, as standard EBM physics** (Budyko–Sellers ice-albedo instability).
  - Once the ice line passes roughly 25–30° latitude, the albedo feedback runs away.
  - Escape requires CO₂ to build up from continued outgassing while weathering is shut off under ice.
  - Low-latitude continents raise the planetary albedo (land is brighter than ocean) and put the weathering sink in the warm wet tropics, so CO₂ draws down hard. **Tropical supercontinent configurations are the classic trigger.**

---

## 2. Orographic precipitation at coarse resolution

### 2.1 Upper bound and basic scales

From [Roe (2005)](https://doi.org/10.1146/annurev.earth.33.092203.122541), *Annu. Rev. Earth Planet. Sci.* 33:645–671; read from the paper.

- **Upslope condensation upper bound:** `S = ρ₀ · q_sat,0 · (u·∇z_s) · exp(−z_s/H_m)`.
  - Moisture scale height **H_m ≈ 2–4 km**, depending on latitude and season.
  - For u = 10 m/s, slope 2/50, ρ₀ = 1.2 kg/m³ and q_sat = 8 g/kg, S ≈ **14 mm/h** at sea level.
  - The ratio of observed P to S is the *precipitation efficiency*.
- **Big ranges peak on the windward slope**, not the crest, because condensation decays as exp(−z/H_m).
  - Southern Alps: 2–3 m/yr on the western lowlands, **11–12 m/yr ≈ 20 km upwind of the divide**, and < 1 m/yr on the eastern plains.
  - Small hills peak at the crest.
  - Windward ridges get **≈ 2×** the precipitation of adjacent valleys (4 km MM5 climatology, Pacific Northwest).
- **Hydrometeor growth timescales** of **100–2000 s** are needed to match observations. Snow falls at ~1 m/s and rain at ~10 m/s, so hydrometeors drift 1.5–90 km downwind. That spill-over sets the lee-side precipitation.
- **Simple upslope models need downwind smoothing** to match observations and give any lee precipitation.

### 2.2 Smith & Barstad (2004) linear model

Smith & Barstad (2004), *J. Atmos. Sci.* 61:1377–1391. The transfer function below is confirmed by implementations (the [`orographic-precipitation` package](https://github.com/fastscape-lem/orographic-precipitation) and a QGIS plugin).

```
P̂(k,l) = C_w · iσ · ĥ(k,l) / [ (1 − i·m·H_w) · (1 + iσ·τ_c) · (1 + iσ·τ_f) ]
σ = U·k + V·l   (intrinsic frequency)
m = vertical wavenumber from the moist buoyancy frequency N_m:
    m = sqrt( (N_m² − σ²)/σ² · (k² + l²) )   (sign chosen for radiation/decay)
C_w = ρ_ref · Γ_m / γ   (uplift sensitivity)
H_w = water-vapour scale height (≈ 2.5 km; package example 5 km)
P = max(0, IFFT(P̂) + P_background)
```

- τ_c and τ_f are the conversion and fallout times. Values found: 1000 s in sensitivity examples; 100–300 s in a nonlinear-model comparison; > 600 s needed in the Pacific Northwest.
- The `(1 − i m H_w)` term makes airflow decay or tilt aloft.
- **The cloud delay is the main control on point amplitude.**

**At our resolutions.**
- With U ≈ 10 m/s and τ ≈ 1000 s, the downwind shift Uτ is ≈ 10 km. That is sub-grid at Standard (55 km) and matters only at detail scale (4 km–250 m).
- At 55 km the transferable physics is:
  - the **upslope moisture-flux forcing** with exp(−z/H_m) depletion;
  - **lee drying** (descent evaporates cloud);
  - **upstream column depletion** (air that rained out over one range is drier at the next).
- At Standard, slopes are under-resolved. A big range has its 4–5 km relief over ~100 km, about two cells. Use the **sub-grid relief** (std of detail heights per cell, or max-minus-mean) to build an effective slope.

### 2.3 Rain shadows in arid settings

[Houston & Hartley (2003)](https://doi.org/10.1002/joc.938), *Int. J. Climatol.* 23:1453–1464:
- Between 15 and 27°S the Andean west slope's precipitation is **summer convection from Amazonia spilling westward**.
- It **rises exponentially with elevation**: it comes from the east, not upslope from the Pacific.

---

## 3. Monsoons, mountains and continental configuration

- **Mountains insulate monsoons more than they heat them.**
  - [Boos & Kuang (2010)](https://doi.org/10.1038/nature08707), *Nature* 463:218–222: removing the Tibetan Plateau but keeping the Himalaya and the surrounding ranges leaves the South Asian monsoon largely intact.
  - The ranges strengthen it by **insulating warm, moist air over India from cold, dry extratropical air**.
  - The monsoon sits where the subcloud moist static energy peaks, which the barrier keeps high.
- **Tibet and East Asia.** [Molnar, Boos & Battisti (2010)](https://boos.berkeley.edu/pdf/MolnarEtAl2010.pdf), *Annu. Rev. Earth Planet. Sci.* 38:77–102:
  - the plateau matters mainly mechanically, by blocking;
  - the **East Asian "monsoon" shares little with other monsoons**; its dynamics are governed by Tibet sitting in the path of the **subtropical jet**.
- **Meiyu–Baiu.** Sampe & Xie (2010), *J. Climate* 23:113–134:
  - the westerly jet anchors the rainband by steering transient eddies and through warm advection, which gives adiabatic ascent;
  - moisture comes from **low-level southerlies between the Asian heat low and the Pacific subtropical high**.
- **Subtropical highs.**
  - Rodwell & Hoskins (2001), *J. Climate* 14:3192–3211: the summer anticyclones are partly a remote response to monsoon heating. The equatorward part is a Kelvin-wave response, and Rossby-wave descent to the west dries the deserts.
  - [Seager et al. (2003)](https://core.ac.uk/download/478145222.pdf), *J. Climate* 16:1948: **cool eastern-ocean SST** amplified by local air–sea interaction (low cloud, upwelling) strengthens the Southern Hemisphere anticyclones and pins them over the oceans.
- **SE USA.** [Li, Li & Kushnir (2012)](https://doi.org/10.1007/s00382-011-1214-y), *Clim. Dyn.*: a **southwestward** position of the North Atlantic Subtropical High's western ridge brings excessive summer rain to the SE USA through enhanced moisture transport. A northwestward ridge is dry.
- **Supercontinent megamonsoon.** Kutzbach & Gallimore (1989), *JGR* 94:3341–3357: an idealised Pangea in a GCM shows extreme continentality, strong summer and winter monsoons, and **year-round or seasonal aridity over most of the continent interior**.
- **Ocean gateways.** [Toggweiler & Bjornsson (2000)](https://doi.org/10.1002/1099-1417(200005)15:4%3C319::AID-JQS545%3E3.0.CO;2-C), *J. Quat. Sci.* 15:319–328: opening Drake Passage gives **≈ 3 °C cooling of the southern high latitudes and comparable northern warming** in an idealised coupled model. A circumpolar current shuts down southward heat transport across the channel latitudes.
- **Cretaceous hothouse target.** [O'Brien et al. (2017)](https://doi.org/10.1016/j.earscirev.2017.07.012), *Earth-Sci. Rev.* 172:224–247:
  - weak meridional SST gradients in the Valanginian–Aptian;
  - small gradients in the Cenomanian–Santonian;
  - strengthening to **≈ 19–21 °C (low minus high latitude SST)** by the mid-Campanian to Maastrichtian.
  - The modern open-ocean contrast is ≈ 28 °C (tropics) to −1.8 °C (polar), ≈ 30 °C.

---

## 4. Coastal fog deserts and the marine inversion

- **Stratocumulus inversion.** [Wood (2012)](https://doi.org/10.1175/MWR-D-11-00121.1), *Mon. Wea. Rev.* 140:2373–2423: the inversion over persistent stratocumulus regions jumps **10–20 K over a few metres**.
- **Low-cloud predictors.**
  - Low-cloud amount rises ≈ 6 % per K of lower-tropospheric stability, LTS = θ₇₀₀ − θ_sfc (Klein & Hartmann 1993, *J. Climate* 6:1587; slope as cited by later papers).
  - The **estimated inversion strength** of [Wood & Bretherton (2006)](https://www.aoml.noaa.gov/ftp/pub/phod/pub/sklee/articles/ccsm/wood_bretherton_2006_jcl.pdf), `EIS = LTS − Γ_m^850 · (z₇₀₀ − z_LCL)`, explains ~80 % of low-cloud variance in stratocumulus regions. Both are valid at seasonal timescales only.
- **Namib.** The cold Benguela upwelling plus large-scale subsidence make a shallow marine boundary layer under a strong, low inversion. Cloud base is ≤ 200 m a.s.l. in April–June, and the boundary layer thickens in spring and summer (recent ACP/EGUsphere studies). **Fog, not rain, is the moisture source.**
- **Atacama.** [Garreaud, Molina & Farias (2010)](https://ui.adsabs.harvard.edu/abs/2010E&PSL.292...39G), *EPSL* 292:39–50:
  - lowering the Andes did **not** make the Atacama wetter;
  - a **warmer SE Pacific** strongly raises coastal rain by **weakening subsidence and dry low-level advection**;
  - the hyperaridity is tied to cold SST, the Humboldt Current and the subsidence inversion.
- **Implication.** Coastal deserts are dry because the cold sea plus subsidence caps the moist layer at ~0.3–1 km. Onshore flow cannot lift moist air through the inversion. Upslope ascent of the dry free troposphere above it yields almost nothing, and the escarpment intercepts only fog.

---

## 5. Gaps in our sim

1. **Carbon cycle**
   - Weathering is ∝ mountain area × warmth × runoff, with no activation energy, no supply limit (Dw) and no lithology. Basalts, traps and fresh arcs weather faster.
   - Outgassing has no plume/LIP pulses and no collisional metamorphic term.
   - CO₂ is integrated in time even though the carbon reservoir equilibrates in ≪ 2 Myr.
   - There is no snowball state or escape.
2. **No inversion cap on onshore lift** over cold upwelling coasts. This is the Namib/Atacama bias: lift-driven rain uses the full column moisture whenever slopes face the wind.
3. **Orographic forcing uses resolved slopes.** Coarse cells under-resolve windward slopes and cannot place the windward peak.
4. **Subtropical highs are zonal belts plus continental thermal anomalies.** There are no east-ocean-pinned summer anticyclones driven by monsoon heating (Rodwell–Hoskins) or by cool eastern SST (Seager), so the western-flank southerlies are weak. This is the SE China/USA bias.
5. **No poleward-flow ascent (Sverdrup balance)** on those western flanks. The "warm advection" term is related but tied to the zonal temperature gradient.
6. **Barrier-blind transient-eddy mixing.** It can import dry extratropical air across the Himalaya (Boos & Kuang insulation is absent), which contributes to the India dry bias.
7. **Midlatitude over-wetting.** The fronts, warm-advection and eddy-flux terms may overlap. There is no inland moisture-depletion check.
8. **Winter thermal-high placement.** The thermal highs use symmetric continentality, so the Eurasian high reaches too far west. OHT is applied after the EBM has frozen the Norwegian Sea.
9. **Ice mass balance ignores sublimation** on dry, sunny, high plateaus, which gives spurious ice on the Altiplano and Tibet.

---

## 6. Candidate features

### C1. Steady-state carbon cycle with kinetic + supply-limited weathering

- **What it is.** Each history step, solve for the CO₂ at which the weathering sink equals outgassing. No time integration: carbon turnover ≪ Δt.
  - **Outgassing** `F_out = F₀ · [a_r·(ridge production / present) + a_a·(subduction flux) + a_p·(plume/LIP flux) + a_m·(collision length)]`.
  - **Weathering** `W(CO₂) = Σ_land A_i · q_i · Ceq_i(lith) · x_i/(1 + x_i) · exp(E/R·(1/T₀ − 1/T_i)) · f_plants`, with `x_i = τ·Dw_i/q_i` and τ = e².
    - `Dw_i` comes from the history erosion/uplift rate: Dw = 0.001 m/yr at zero erosion, rising to 0.3 m/yr at ≥ 1 mm/yr erosion (log-interpolated).
    - E = 63 kJ/mol (range 40–75).
    - `Ceq` ×2–5 for basalt and traps over granite *(lithology factor unverified; flagged)*.
    - Add a seafloor-weathering term ∝ ridge production (GEOCARB III).
  - **Temperature** `T_i(CO₂) = T_i,ref + Γ·ln(CO₂/CO₂,ref)`, with Γ = 3.3–4 K, from the existing cheap annual climate. Bisection on ln CO₂ over 20 iterations.
- **Scientific basis.** Walker et al. 1981; Berner & Kothavala 2001; West et al. 2005; West 2012; Maher & Chamberlain 2014; Donnadieu et al. 2004.
- **Improves.**
  - Realism: greenhouse and icehouse swings with the right causes, such as orogeny-driven cooling (Himalaya-like) and break-up runoff plus trap weathering.
  - Reliability: no CO₂ drift or runaway, because the steady state is bounded by the supply limit.
  - Consistency: CO₂ is tied to the plate state.
- **Modelling at our resolutions.** Draft history, per step, on ~40k cells × 20 bisection iterations.
- **Expected cost.** ≈ 1 M ops per step, about 1 ms. For 1500 steps, ≈ 1–2 s total. One f32 field (Dw).
- **Determinism.** Fixed-order sums in f64. libm `exp`/`log`. Fixed iteration count.
- **Validation metric.**
  - A modern-Earth-like configuration should give CO₂ 200–400 ppm.
  - A Cretaceous-like configuration (young ocean, high sea level, no big orogen) should give ~1000–2000 ppm (GEOCARB III's Mesozoic is higher than GEOCARB II's).
  - Orogeny onset should cool by ~2–5 K over 20–40 Myr.
- **Priority / effort: P1, M.**

### C2. Snowball state machine with cap-carbonate stratigraphy

- **What it is.** In the history's cheap climate, flag a snowball when the annual ice line passes about 30° latitude at the C1 steady-state CO₂. While frozen:
  - weathering is ≈ 0, so CO₂ accumulates at F_out·Δt;
  - surface processes are glacial (no carbonate growth);
  - after deglaciation, CO₂ is high and weathering is extreme, so a cap-carbonate unit is laid on shelves and a recent-uplift erosion pulse follows.
  - Trigger chances rise with tropical continents and fresh traps.
- **Scientific basis.** Hoffman et al. 2017; Donnadieu et al. 2004; Budyko–Sellers bistability (standard EBM).
- **Improves.** Realism: rare, emergent global glaciations recorded in the strata (a new landform and chronicle "backdrop" event).
- **Modelling at our resolutions.** Draft history. The cheap EBM already exists.
- **Expected cost.** Negligible beyond C1.
- **Determinism.** Pure state machine.
- **Validation metric.**
  - Frequency should be rare: 0–2 per Gyr for Earth-like settings, and only with ≥ 30 % of land in the tropics.
  - Durations of a few to tens of Myr *(Cryogenian durations unverified here)*.
- **Priority / effort: P3, M.**

### C3. Marine-inversion cap on onshore lift (fog deserts)

- **What it is.** On each cell's onshore flow, compute a boundary-layer inversion strength from:
  - the upwind SST anomaly (the existing Ekman upwelling coldness);
  - the large-scale subsidence (the existing divergence used for the trade-inversion cap);
  - an EIS-like proxy: `EIS* = a·(−ΔSST_upwind) + b·(divergence/3×10⁻⁶ s⁻¹) + c·(subtropical latitude weight)`.

  Map it to an inversion base `z_i = clamp(1500 − 150·EIS*, 300, 1500)` m.

  Where EIS* > ~4:
  1. Lift-driven condensation uses only the boundary-layer moisture, and only for terrain rising within z_i. The free troposphere above the inversion is given a low humidity (RH ≈ 20 %), so upslope ascent above z_i yields almost nothing.
  2. Convective and frontal background rain is cut by `exp(−EIS*/3)`.
  3. The residual condensation within z_i becomes a separate **fog-water field** (mm/yr equivalent). It does not enter P and feeds biomes (lomas, fog oases).

  Amazon-side moisture reaching the Andes from the east keeps its normal path, consistent with Houston & Hartley's exponential summer rain with elevation.
- **Scientific basis.** Wood 2012; Wood & Bretherton 2006; Klein & Hartmann 1993; Garreaud et al. 2010; Houston & Hartley 2003; Namib fog studies.
- **Improves.** Realism: fixes the Namib/Atacama (460–510 → target < 100 mm) and Baja/Western Sahara-type coasts. Adds fog-desert ecology.
- **Modelling at our resolutions.** Standard, Phase F moisture step. Climate tiles are ≈ 220 km, but the coastal cell matters most.
- **Expected cost.** One extra pass per monthly step, about 0.05 s per climate run.
- **Determinism.** Closed form.
- **Validation metric.** The Earth validation test:
  - Namib annual P < 100 mm (observed 30–100);
  - Atacama < 50 mm;
  - Peru coast < 50 mm;
  - no loss of India/Amazon rain (guard: apply only where SST anomaly < −1 K and divergence > 2 × 10⁻⁶ s⁻¹).
- **Priority / effort: P1, S–M.**

### C4. Sub-grid orographic forcing (upslope moisture flux with H_m depletion and lee drying)

- **What it is.** Replace the resolved-slope lift with:
  - `P_oro = ε · ρ · q_col · (u·∇z_eff)₊ · exp(−z/H_m)`, where `∇z_eff` blends the resolved slope with sub-grid relief σ_z/L_cell along the wind. The 4 km or Standard detail heights are aggregated per climate cell; Phase F already has them.
  - H_m = 2.5 km (cold) to 3.5 km (warm).
  - ε (efficiency) ≈ 0.3–0.5.
  - Moisture removed from the advected column, so ranges deplete downstream air.
  - Lee descent, `(u·∇z)₋`, evaporates a matching share.
  - At detail scale (4 km–250 m) run the full Smith & Barstad FFT transfer function per patch, with τ_c = τ_f = 1000 s and N_m = 0.005 s⁻¹ *(N_m typical value, unverified)*, rescaled so the patch total matches the coarse P (mass-consistent downscaling).
- **Scientific basis.** Roe 2005; Smith & Barstad 2004; implementations in fastscape-lem / QGIS.
- **Improves.**
  - Realism: windward-flank maxima ~20 km upwind of crests (Southern Alps style), sharp rain shadows, ridge/valley contrasts ≈ 2× at detail.
  - Consistency: stream-power erosion sees an orographic rainfall pattern.
- **Modelling at our resolutions.** Standard: the coarse rule. Detail: FFT per patch (256² or 512²).
- **Expected cost.** Standard ≈ 0.1 s. Detail ≈ 5–20 ms per 512² patch FFT.
- **Determinism.** Use a deterministic FFT (fixed radix order, f64). Avoid platform SIMD reduction differences.
- **Validation metric.**
  - Earth: windward/lee ratios of ≈ 3–10 across the Southern Alps, Cascades and Andes (~40°S).
  - Himalayan front band.
  - Land P RMSE should not degrade.
- **Priority / effort: P2, M** (detail FFT: P2, M).

### C5. East-ocean summer anticyclones and western-flank ascent (subtropical east coasts)

- **What it is.** Three additive circulation terms.
  1. **Cool-SST highs.** Make the existing SST-anomaly pressure term symmetric: +1.0–1.5 hPa per K of *cold* anomaly in summer, so upwelling basins build highs (Seager et al. 2003).
  2. **Monsoon-heating Gill kernel.** Convolve the summer continental heating anomaly with a fixed kernel. It raises surface pressure 20–60° of longitude to the east over the ocean (Kelvin-wave limb) and adds subsidence 20–40° to the west (Rossby limb, desert descent) (Rodwell & Hoskins 2001).
  3. **Sverdrup ascent on poleward flow.** From the linear vorticity balance `β·v = f·∂w/∂z`, low-level poleward flow v > 0 implies mid-level ascent `w ≈ β·v·H/f`.
     - At 30°N with v = 5 m/s and H = 3 km: β = 1.98 × 10⁻¹¹ m⁻¹ s⁻¹, f = 7.29 × 10⁻⁵ s⁻¹, so **w ≈ 4 mm/s**.
     - The saturated-column condensation upper bound is **≈ 3.6 mm/day**. With efficiency ~0.5 that is ≈ 150–250 mm per summer season *(this note's calculation)*.
     - Add it as a lift source where v·sign(lat) > 0 over warm, humid air, sharing the humid-column requirement with the existing lift terms.

  Optionally tie a Meiyu-type frontal band to the subtropical jet's position when it lies over the coast in early summer, with the storm-track factor applied on the jet's warm flank (Sampe & Xie 2010).
- **Scientific basis.** Rodwell & Hoskins 2001; Seager et al. 2003; Sampe & Xie 2010; Molnar et al. 2010; Li et al. 2012. The Sverdrup balance is textbook dynamics.
- **Improves.** Realism: SE China, SE USA, E Australia and S Brazil (target 1000–1500 mm, from ≈ 400). Drier summer west coasts and Mediterranean summers (Rossby descent).
- **Modelling at our resolutions.** Standard climate grid (≈ 220 km tiles). The kernel is a fixed-radius sum.
- **Expected cost.** Kernel at ~2000 tiles × ~400 neighbours × 12 months, ≈ 10 M ops, ≪ 0.1 s.
- **Determinism.** Fixed neighbour order.
- **Validation metric.**
  - Regional cycles in `earth_climate.rs`: SE China JJA P ≈ 600–800 mm and annual ≈ 1300–1600 mm; SE USA annual ≈ 1200–1400 mm.
  - The North Pacific and North Atlantic highs should centre east of 160°W and 40°W in July.
  - Sahara P must not rise.
- **Priority / effort: P1, M.**

### C6. Topographic insulation of eddy mixing (monsoon barrier effect)

- **What it is.** Scale the transient-eddy moisture and heat mixing between two cells by `exp(−Δz_barrier / 1.5 km)`, where Δz_barrier is the maximum terrain height along the segment above the lower cell. The mixing coefficient is currently 4 + 14 × storm-track factor × 10⁶ m²/s.

  High ranges then stop cold, dry extratropical air from diluting monsoon air. Pair it with a subcloud moist-static-energy diagnostic: the monsoon rain should peak near the MSE maximum.
- **Scientific basis.** Boos & Kuang 2010; Molnar et al. 2010.
- **Improves.** Realism: India (≈ 630 → toward 1100 mm), a sharper Himalayan rain front, and drier Tibet and Central Asia. In procedural worlds, mountain belts shape monsoons emergently.
- **Modelling at our resolutions.** Standard climate grid. Barrier heights are precomputed once per climate run.
- **Expected cost.** Precompute ~2000 × 6 edges per tile, negligible.
- **Determinism.** Static weights.
- **Validation metric.**
  - India annual ≥ 900 mm, monsoon onset unchanged (±0.6 month).
  - Tibet annual 200–500 mm.
- **Priority / effort: P1, S.**

### C7. Continentality-aware winter highs and OHT before freezing

- **What it is.**
  1. Scale the winter thermal high by **upwind fetch over land** along the steering wind, not by symmetric distance from the sea. Cold air masses build downstream, so the Eurasian high sits over Siberia and Mongolia, not Europe.
  2. In OHT-carrying basins, apply the ocean heat-flux convergence before the sea-ice test in each monthly step, and cap sea-ice growth where the OHT flux exceeds the surface heat loss.
- **Scientific basis.** Physical reasoning plus the current diagnostics in `earth-validation.md`. The classic attribution of mild W European winters to atmospheric stationary waves and westerly advection (Seager et al. 2002, *QJRMS*) is *unverified in this session*.
- **Improves.** Realism: W Europe January (−5 → toward +1 °C), an open Norwegian Sea (−16 → > 2 °C), and Scandinavian ice and biome realism. In procedural worlds, west-coast maritime climates.
- **Modelling at our resolutions.** Standard climate grid.
- **Expected cost.** One upwind trace per tile per month, already done for maritime advection, so reuse it.
- **Determinism.** Unchanged.
- **Validation metric.**
  - W Europe Jan T within 2 K of +1 °C.
  - Norwegian Sea Jan SST > 2 °C.
  - Siberian Jan T unchanged (±2 K).
- **Priority / effort: P2, S–M.**

### C8. Sublimation in the ice mass balance on dry, high plateaus

- **What it is.** Add sublimation ablation `S_ub = k · (1 − RH) · insolation · f(wind)`. Calibrate k to ≈ 0.3–1 m w.e./yr on high, dry, sunny surfaces *(magnitude unverified)*.
  - Require an accumulation zone of at least a few cells with net positive balance after sublimation.
  - Optionally raise the equilibrium-line altitude in arid regions in proportion to aridity.
- **Scientific basis.** Glaciological standard (dry Andean glaciers lose mass mainly by sublimation) *(no source verified this session)*.
- **Improves.** Realism: removes spurious Altiplano and Tibet ice. Ice outside the big sheets falls from 1.3 % toward ≈ 0.3 % of land.
- **Modelling at our resolutions.** Standard; ice-sheet module.
- **Expected cost.** Negligible.
- **Determinism.** Closed form.
- **Validation metric.**
  - Ice outside Antarctica and Greenland < 0.5 % of land.
  - Greenland toward ≈ 80 %.
  - Tibet ice-free except high ranges.
- **Priority / effort: P2, S.**

### C9. Moisture-budget audit for midlatitude over-wetting

- **What it is.** A diagnostic test before any retuning:
  - decompose midlatitude land P by source term (front, warm advection, orographic, convective);
  - check P − E against observed runoff (≈ 30–40 % of P at 40–50°N; *rough, unverified*);
  - check the inland decay of P from the windward coast.

  Then remove the overlap. The front and warm-advection terms both encode slantwise ascent, so cap their sum with a single ascent budget. Reduce eddy mixing over continents if the eddy flux is the source.
- **Scientific basis.** Internal consistency. Roe 2005 notes that climatological storminess and precipitation are poorly simulated even in GCMs.
- **Improves.** Reliability and realism: midlatitude land toward 1.0× (from 1.8×).
- **Modelling at our resolutions.** Test only, then parameters.
- **Expected cost.** Test-time.
- **Determinism.** N/A.
- **Validation metric.** Zonal land P RMSE at 40–50°N < 150 mm; land P RMSE < 180 mm.
- **Priority / effort: P1, S.**

### C10. Paleoclimate validation suite

- **What it is.** Idealised test configurations with expected outcomes:
  1. **Pangea megacontinent** (one landmass across the equator): interior aridity over most of the continent, strong summer/winter monsoon reversals and extreme continentality (Kutzbach & Gallimore 1989).
  2. **Cretaceous hothouse** (CO₂ ≈ 1000–1500 ppm, no ice, high sea level from the sea-level research note's F1): low-to-high latitude SST gradient ≈ 15–21 °C (O'Brien et al. 2017) and no permanent polar ice.
  3. **Drake open vs closed** (one channel toggled): ≈ 3 °C southern high-latitude cooling when open (Toggweiler & Bjornsson 2000).
  4. **Tropical supercontinent at low CO₂**: snowball susceptibility for C2 (Donnadieu et al. 2004; Hoffman et al. 2017).
- **Scientific basis.** As cited.
- **Improves.** Reliability: guards against regressions in configuration sensitivity, which is the thing procedural worlds exercise most.
- **Modelling at our resolutions.** Standard climate on synthetic topography; seconds per case.
- **Expected cost.** Test-time, ≈ 4 × 4 s.
- **Determinism.** N/A.
- **Validation metric.** As listed per case.
- **Priority / effort: P2, M.**

---

## 7. Mapping to the known biases (`docs/earth-validation.md`)

| Bias | Literature-grounded fix | Features |
|---|---|---|
| Namib/Atacama 460–510 vs 30–100 mm | Inversion caps onshore lift over cold, subsiding coasts; fog instead of rain; Andean rain comes from the east | C3 (+C4) |
| SE China / SE USA / E Australia ≈ 400 vs 1000–1500 mm | East-ocean-pinned summer highs (cool SST, monsoon Kelvin limb); Sverdrup ascent on poleward flow; jet-anchored Meiyu band | C5 |
| India too dry (≈ 630 vs 1124 mm) | Topographic insulation of eddy mixing; monsoon at the subcloud-MSE maximum | C6 (+C5 Rossby descent keeps deserts dry) |
| Amazon too dry (≈ 1270 vs 2300 mm) | Partly organised convection and recycling. An exponential precipitation–column-humidity relation would concentrate rain in moist convergence zones *(Bretherton et al. 2004, unverified this session)* | Follow-up to C9 |
| Midlatitude land 1.8× too wet | Single slantwise-ascent budget; check inland decay | C9 |
| W Europe Jan 6 K too cold; Norwegian Sea frozen | Fetch-based thermal highs; OHT before ice | C7 |
| Ice outside the big sheets 1.3 % of land | Sublimation on dry high plateaus; minimum accumulation area | C8 |
| Bistable procedural polar ice (alpha N 46 → 12 %) | Not fixable by physics alone. Report the ice-sheet margin sensitivity, and consider hysteresis from the history's glacial state (start ice from the previous era) | C2 shares the hysteresis logic |

---

## 8. References (verified existence; DOIs as found or as given by bibliographic records)

- Berner, R. A. & Kothavala, Z. (2001). GEOCARB III: A revised model of atmospheric CO₂ over Phanerozoic time. *Am. J. Sci.* 301:182–204. [doi:10.2475/ajs.301.2.182](https://doi.org/10.2475/ajs.301.2.182)
- Boos, W. R. & Kuang, Z. (2010). Dominant control of the South Asian monsoon by orographic insulation versus plateau heating. *Nature* 463:218–222. [doi:10.1038/nature08707](https://doi.org/10.1038/nature08707)
- Donnadieu, Y., Goddéris, Y., Ramstein, G., Nédélec, A. & Meert, J. (2004). A 'snowball Earth' climate triggered by continental break-up through changes in runoff. *Nature* 428:303–306. [doi:10.1038/nature02408](https://doi.org/10.1038/nature02408)
- Garreaud, R. D., Molina, A. & Farias, M. (2010). Andean uplift, ocean cooling and Atacama hyperaridity: A climate modeling perspective. *EPSL* 292:39–50. ([ADS](https://ui.adsabs.harvard.edu/abs/2010E&PSL.292...39G); DOI as commonly cited, not re-checked)
- Hoffman, P. F. et al. (2017). Snowball Earth climate dynamics and Cryogenian geology-geobiology. *Sci. Adv.* 3:e1600983. [doi:10.1126/sciadv.1600983](https://doi.org/10.1126/sciadv.1600983)
- Houston, J. & Hartley, A. J. (2003). The central Andean west-slope rainshadow and its potential contribution to the origin of hyper-aridity in the Atacama Desert. *Int. J. Climatol.* 23:1453–1464. [doi:10.1002/joc.938](https://doi.org/10.1002/joc.938)
- Klein, S. A. & Hartmann, D. L. (1993). The seasonal cycle of low stratiform clouds. *J. Climate* 6:1587–1606.
- Kutzbach, J. E. & Gallimore, R. G. (1989). Pangaean climates: Megamonsoons of the megacontinent. *JGR* 94(D3):3341–3357.
- Li, L., Li, W. & Kushnir, Y. (2012). Variation of the North Atlantic subtropical high western ridge and its implication to Southeastern US summer precipitation. *Clim. Dyn.* [doi:10.1007/s00382-011-1214-y](https://doi.org/10.1007/s00382-011-1214-y)
- Maher, K. & Chamberlain, C. P. (2014). Hydrologic regulation of chemical weathering and the geologic carbon cycle. *Science* 343:1502–1504. [doi:10.1126/science.1250770](https://doi.org/10.1126/science.1250770)
- Molnar, P., Boos, W. R. & Battisti, D. S. (2010). Orographic controls on climate and paleoclimate of Asia: Thermal and mechanical roles for the Tibetan Plateau. *Annu. Rev. Earth Planet. Sci.* 38:77–102. [PDF](https://boos.berkeley.edu/pdf/MolnarEtAl2010.pdf)
- O'Brien, C. L. et al. (2017). Cretaceous sea-surface temperature evolution: Constraints from TEX86 and planktonic foraminiferal oxygen isotopes. *Earth-Sci. Rev.* 172:224–247. [doi:10.1016/j.earscirev.2017.07.012](https://doi.org/10.1016/j.earscirev.2017.07.012)
- Rodwell, M. J. & Hoskins, B. J. (2001). Subtropical anticyclones and summer monsoons. *J. Climate* 14:3192–3211.
- Roe, G. H. (2005). Orographic precipitation. *Annu. Rev. Earth Planet. Sci.* 33:645–671. [doi:10.1146/annurev.earth.33.092203.122541](https://doi.org/10.1146/annurev.earth.33.092203.122541)
- Sampe, T. & Xie, S.-P. (2010). Large-scale dynamics of the Meiyu-Baiu rainband: Environmental forcing by the westerly jet. *J. Climate* 23:113–134.
- Seager, R., Murtugudde, R., Naik, N., Clement, A., Gordon, N. & Miller, J. (2003). Air–sea interaction and the seasonal cycle of the subtropical anticyclones. *J. Climate* 16:1948–1966. [PDF](https://core.ac.uk/download/478145222.pdf)
- Smith, R. B. & Barstad, I. (2004). A linear theory of orographic precipitation. *J. Atmos. Sci.* 61:1377–1391.
- Toggweiler, J. R. & Bjornsson, H. (2000). Drake Passage and palaeoclimate. *J. Quat. Sci.* 15:319–328.
- Walker, J. C. G., Hays, P. B. & Kasting, J. F. (1981). A negative feedback mechanism for the long-term stabilization of Earth's surface temperature. *JGR* 86(C10):9776–9782. ([PDF](https://sseh.uchicago.edu/doc/Walker_et_al-1981-Journal_of_Geophysical_Research-_Solid_Earth_(1978-2012).pdf))
- West, A. J., Galy, A. & Bickle, M. (2005). Tectonic and climatic controls on silicate weathering. *EPSL* 235:211–228. [PDF](https://sseh.uchicago.edu/doc/West_et_al_2005.pdf)
- West, A. J. (2012). Thickness of the chemical weathering zone and implications for erosional and climatic drivers of weathering and for carbon-cycle feedbacks. *Geology* 40:811–814. [doi:10.1130/G33041.1](https://doi.org/10.1130/G33041.1)
- Wood, R. (2012). Stratocumulus clouds. *Mon. Wea. Rev.* 140:2373–2423. [doi:10.1175/MWR-D-11-00121.1](https://doi.org/10.1175/MWR-D-11-00121.1)
- Wood, R. & Bretherton, C. S. (2006). On the relationship between stratiform low cloud cover and lower-tropospheric stability. *J. Climate* 19:6425–6432. [PDF](https://www.aoml.noaa.gov/ftp/pub/phod/pub/sklee/articles/ccsm/wood_bretherton_2006_jcl.pdf)
