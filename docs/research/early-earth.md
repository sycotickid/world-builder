# Planet formation and early Earth: initial conditions and secular evolution for long runs

Research notes for initial conditions and multi-Gyr runs (SPEC §6.2, `config.rs`
`TectonicsConfig` / `TimelineConfig`). Research only, no code changes. Items marked
*(unverified)* come from memory or a secondary source and should be checked before being used as
hard constants.

## 1. Scope, and what the sim does today

This note covers what a sim that starts "N Gyr after formation" and runs 0.4–3+ Gyr should vary
over time. Topics: crust differentiation, continental growth curves, freeboard and emergence of
continents, ocean volume, the faint young Sun, Archean tectonic regimes, mantle temperature and
heat-flow decline, plate speeds, and the supercontinent cycle.

**What the sim holds constant today.** These quantities do not change with time:

- `mantle_heat` (1.0). It scales plate speeds, rift probabilities and arc and plume output.
- `continental_crust_fraction` (0.35). It becomes `cont_target` in `regularize`.
- `ocean_fraction` (0.71). Sea level is solved for it, with a ±80 m anomaly.
- `solar_constant` (1361 W m⁻²).
- `duration_myr` (400 by default; runs of up to 3000+ Myr are possible).

There is no planet age and no secular cooling. A 3 Gyr run therefore has the same tectonic
intensity, the same continental area and the same Sun all the way through.

## 2. Findings

### 2.1 Present-day reference values

| Quantity | Value | Source |
|---|---|---|
| Surface heat flow | **47 ± 2 TW** (older estimates 44.2 ± 1 TW, Pollack 1993; 46 ± 3 TW, Jaupart 2007) | [Davies & Davies 2010](https://doi.org/10.5194/se-1-5-2010) |
| Continental crust radiogenic heat | ≈ 8 TW, so convective (mantle) heat flux Q(0) ≈ **36 TW** | [Korenaga 2006](https://doi.org/10.1029/164GM03) |
| Bulk-silicate-Earth heat production | ≈ 20 TW (≈ 12 TW left in the mantle); Urey ratio **≈ 0.15–0.3** | Korenaga 2006 |
| Mantle potential temperature | ≈ **1350 °C** (1300–1350) | Korenaga 2006; [Herzberg, Condie & Korenaga 2010](https://doi.org/10.1016/j.epsl.2010.01.022) |
| Typical plate speed (scaling reference) | ≈ 4 cm/yr | Korenaga 2006 |
| Continental crust | 41 % of surface (210·10⁶ km², 14 continents); mean thickness 36–41 km | [Cogley 1984](https://doi.org/10.1029/RG022i002p00101); [Christensen & Mooney 1995](https://pubs.usgs.gov/publication/70210156) |
| Land | ≈ 28–29 % of surface | Flament et al. (EGU 2014 abstract) |
| Archean crust preserved today | ≈ 8 % of continental crust | [Korenaga 2021](https://doi.org/10.3390/life11111142) |
| Continental and oceanic lithosphere | ≈ 200 km and ≈ 70 km; seafloor depth 2.5 km at ridges, 5–6 km after ~100 Myr | Korenaga 2021 |

### 2.2 Crust differentiation and continental growth curves

Published growth curves disagree strongly. They are best treated as **user-selectable presets**
rather than one "truth".

| Model | Fraction of present continental mass vs time | Notes |
|---|---|---|
| **Armstrong (1981)** | ≈ 100 % already in the Hadean (no net growth since; steady state of growth and recycling) | As summarised by Korenaga 2021 |
| **Rosas & Korenaga (2018)** | Starts ≈ 4.5 Ga, **present level by ≈ 4.2 Ga** | Korenaga 2021 (Fig. 3); fast early growth, then balanced recycling |
| **Guo & Korenaga (2020)** | Starts ≈ 4.3 Ga, **present level by ≈ 4.0 Ga** | Korenaga 2021 |
| **Belousova et al. (2010)** | **≥ 60 %** formed before 2.5 Ga (≥ 70 % after bias correction) | From a Belousova et al. abstract (Goldschmidt 2012); the Lithos 2010 text was not checked |
| **Dhuime et al. (2012)** | ≈ 25 % by 4.0 Ga, **≈ 65 % by 3.0 Ga**, ≈ 75 % by 2.5 Ga. Growth ≈ **3 km³/yr for the first 1.5 Gyr**, then ≈ **0.8 km³/yr** | [Dhuime et al. 2012, Science](https://pubmed.ncbi.nlm.nih.gov/22422979/); [Bristol summary](https://www.bristol.ac.uk/news/2012/8344.html). Korenaga 2021 gives the ¼ and ¾ points and calls the method flawed |

- **Context.** Dhuime et al. (2012) put the slowdown at ≈ 3 Ga, which they link to the onset of
  subduction-driven plate tectonics. Destruction rates also rose sharply then
  ([Dhuime et al. 2018](https://ui.adsabs.harvard.edu/abs/2018RSPTA.37670403D)).
- **Steady state since.** Arc addition ≈ 2.7 AU and recycling ≈ 3.2 AU
  ([Scholl & von Huene 2009](https://doi.org/10.1144/SP318.4)). Growth and destruction are
  roughly equal, so net growth since the Archean is about zero
  ([Cawood et al. 2009](https://doi.org/10.1144/SP318.1)).
- **For the sim.** Any start after ≈ 2.5 Ga should have **≥ 60–100 % of the target continental
  area** at t₀, depending on the preset. After that, area should stay near constant. That fits
  the volume-conserving design in `crust-and-cratons.md`.

### 2.3 Freeboard and emergence of continents

- [Flament, Coltice & Rey 2008](https://ro.uow.edu.au/smhpapers/4538) (EPSL 275, 326–336)
  modelled emerged area against mantle temperature, continental area and hypsometry. Results:
  - **Continents were mostly flooded until the end of the Archean.**
  - Only **2–3 % of Earth's surface was emerged continental crust at ≈ 2.5 Ga**.
  - A later EGU 2014 abstract by the same authors gives Archean sea level **500–2000 m higher**
    and **< 12 % land**, against ≈ 28 % today.
  - [Rey & Coltice 2008](https://www.earthbyte.org/Resources/Pdf/ReyColtice-Geology08.pdf):
    hotter, weaker Archean lithosphere could not sustain topography above ~2500 m until the
    Neoarchean.
- [Korenaga 2021](https://doi.org/10.3390/life11111142) adds:
  - No regionally expansive exposed land (> 30,000 km²) is known before **≈ 3.0 Ga**; the oldest
    is the ≈ 2.9 Ga Mozaan Group.
  - **Global emergence was probably ≈ 2.5 Ga.** Late Hadean and early Archean land was probably
    limited to ocean islands.
  - Constant freeboard is justified back to only ≈ 2.5 Ga.
- **Mechanism, for modelling.** A hotter mantle gives weaker crust, which supports lower relief.
  Ocean volume may also have been larger (§2.4). Both raise sea level relative to continents.
- **For the sim.** Before ≈ 2.5 Ga, the target land fraction should be far below the
  continental-crust fraction. A rough ramp: land ≈ 5–10 % at 3 Ga, rising to ≈ 25–29 % after
  ≈ 2 Ga *(interpolation between the cited points)*.

### 2.4 Ocean formation and ocean volume

From Korenaga 2021:

- The early Hadean ocean was likely shallow (≈ 1 km) because most water stayed in the
  solidifying magma ocean. The magma ocean lasted only a few tens of thousands of years.
- By ≈ 4 Ga the ocean was deep (≈ 6 km).
- Mean ocean depth then fell by about 1 km per Gyr in the early Archean as water moved into the
  mantle (net regassing).
- The freeboard argument implies a net flux of 3–4.5·10¹⁴ g/yr into the mantle. That makes the
  early Archean ocean up to **≈ 2×** its present volume. The **conservative estimate is ≈ 1.5×
  present at 2.5 Ga**.
- Depths above ~10 km are unrealistic. Mantle water today is probably ≈ 1 ocean mass.
- The history of ocean volume is probably **non-monotonic**.
- The surface stayed above 200 °C for roughly the first 100 Myr. CO₂ was drawn down within about
  100 Myr.
- Hadean seafloor survived < 10 Myr before recycling; Archean seafloor survived > 300 Myr.

### 2.5 Early atmosphere and the faint young Sun

- Standard solar models put the Sun's luminosity at **≈ 70 % of present** about 4.6 Gyr ago,
  rising steadily ([Gough 1981, Solar Phys. 74](https://doi.org/10.1007/BF00151270)). A common
  analytic fit is accurate except for the first ≈ 0.2 Gyr
  ([Feulner 2012 review](https://arxiv.org/abs/1204.4449)):
  `L(τ) = L₀ / (1 + 0.4·τ/4.57 Gyr)`, where τ = time before present.
  - Values: 0.92 L₀ at 1 Ga, 0.85 at 2 Ga, 0.79 at 3 Ga, 0.74 at 4 Ga, 0.71 at 4.57 Ga.
- Keeping early Earth unfrozen needed stronger greenhouse forcing: CO₂ and/or CH₄ in the Archean
  (the "faint young Sun problem", Feulner 2012). The sim's optional carbon cycle (outgassing vs
  weathering) is the right hook. A higher early outgassing rate together with little emerged land
  to weather (§2.3) gives high CO₂ naturally.

### 2.6 Mantle temperature, heat flow and Archean tectonic regimes

- **Mantle potential temperature** peaked at **≈ 1500–1600 °C around 2.5–3.0 Ga**. Today it is
  ≈ 1350 °C (Herzberg et al. 2010, from primary magmas of non-arc basalts). The peak may be up
  to ~250 °C above today; the exact values are disputed (Aulbach & Arndt 2019).
- **Thermal catastrophe and the scaling choice** (Korenaga 2006):
  - Conventional parameterised convection makes heat flux rise with mantle temperature through
    the viscosity, with activation energy E ≈ 300 kJ/mol. Integrated backward from 1350 °C with a
    Urey ratio of 0.15–0.3, mantle temperature runs away to infinity before 2 Ga. That is the
    thermal catastrophe paradox.
  - Korenaga's fix: hotter mantle gives more melting at ridges, hence a **thicker, stronger,
    dehydrated (depleted) lithosphere**, hence *less* heat flux.
  - Result: **plate tectonics was "sluggish" when the mantle was hotter.** Plates moved about
    **2× slower** at the Archean–Proterozoic boundary and have sped up toward today.
  - He argues that "many small plates" in the Archean is physically implausible. He also argues
    that **plumes were weaker** in the Archean, and that a **different convection mode** may have
    applied in the early Archean, where internal heating dominated.
- **The conventional alternative** is also widely used: higher heat flow means faster plates.
  With half-space cooling, heat flux scales roughly as `Q ∝ ΔT·√U`, so `U ∝ (Q/ΔT)²` *(standard
  boundary-layer scaling; Korenaga 2006 uses this relation)*. The literature has not settled
  which history is right, so it should be a user choice.
- **Radiogenic heat production** was higher in the past. These values are illustrative, computed
  by me from standard half-lives (²³⁸U 4.47 Gyr, ²³⁵U 0.704 Gyr, ²³²Th 14.0 Gyr, ⁴⁰K 1.25 Gyr)
  and assumed present heat shares (²³⁸U 38 %, ²³⁵U 2 %, Th 40 %, K 20 %): H/H₀ ≈ **1.26 at 1 Ga,
  1.7 at 2 Ga, 2.4 at 3 Ga, ≈ 5 at 4.5 Ga** *(my computation; check against a geochemistry
  reference)*.
- **Onset of plate tectonics.**
  - Dhuime et al. 2012 link the ≈ 3 Ga growth-rate drop to the start of subduction-driven
    tectonics.
  - Korenaga (2018, 2021) favours an early start (Hadean) with gradual mantle hydration.
  - Accretionary orogens go back to ≥ 3.2 Ga (Cawood et al. 2009).
  - A pre-3 Ga stagnant-lid or "squishy-lid" regime is a common alternative hypothesis. I did not
    verify a specific source here.

### 2.7 The supercontinent cycle

- A supercontinent cycle is **often considered to last 400–800 Myr**. Three cycles are
  identified over ~2 Gyr: **Columbia/Nuna, Rodinia, Pangaea**
  ([Mitchell et al. 2021, Nat. Rev. Earth Environ. 2, 358–374](https://doi.org/10.1038/s43017-021-00160-0)).
- Approximate tenures: Nuna ≈ 1.6–1.4 Ga, Rodinia ≈ 0.95–0.8 Ga, Pangaea ≈ 325–200 Ma (from a
  secondary source; *verify*). Pannotia (Ediacaran) is disputed and often discounted.
- An earlier supercontinent or supercraton phase (Kenorland/Superia, ≈ 2.7–2.5 Ga) is also
  discussed *(unverified here)*.
- Korenaga 2006 argues that the supercontinent record back to ≈ 2.7 Ga fits *accelerating* plate
  motion. The intervals between supercontinents get shorter toward the present.
- [Santosh, Nance & Murphy 2014 (Gondwana Res. 25, 4–29)](https://doi.org/10.1016/j.gr.2012.07.001)
  review the history of the idea *(DOI from memory; verify)*.
- **For the sim.** At Earth-like `mantle_heat`, emergent assembly and break-up should give one
  supercontinent every 400–800 Myr. Over a 3 Gyr run that means 3–6 assemblies; that makes a
  good emergent validation metric.

## 3. Gaps in our sim

| # | Science | Sim today |
|---|---|---|
| E1 | Heat flow and mantle temperature decline over Gyr; radiogenic heat ≈ 2.4× at 3 Ga | `mantle_heat` constant through the run |
| E2 | Plate speed history is model-dependent: sluggish in the past (Korenaga) or faster (conventional) | No time dependence; no choice |
| E3 | Continental growth: most crust exists by 2.5–4.0 Ga; near steady state after | `cont_target` fixed at t₀. Default fraction 0.35, while Earth's continental crust is 0.41 (land 0.29) |
| E4 | Freeboard: continents largely flooded before ~2.5 Ga; ocean up to 1.5–2× present volume | `ocean_fraction` 0.71 fixed for all times |
| E5 | Faint young Sun: 0.71–0.92 L₀ over the last 4.57 Gyr | `solar_constant` fixed at 1361 |
| E6 | Supercontinent cycle 400–800 Myr, possibly shortening toward the present | Not measured; rifting probability is not tied to assembly state |
| E7 | Weaker plumes in the Archean (Korenaga 2006) or stronger (conventional view) | Plume arrival and strength independent of epoch |
| E8 | Cratons form in stages (> 2.5 Ga, 2.5–1.8 Ga, < 1.8 Ga, Artemieva & Mooney 2001) | Cratons are only placed at init |

## 4. Candidate features

---

**S1. Planet age and secular cooling driver (`planetAgeGyr`, `secularMode`)**

- **What.** Add `TectonicsConfig.planet_age_gyr` (age at history start; Earth-like default
  4.5 − duration) and `secular_mode ∈ {off, sluggish (Korenaga), conventional}`. Each step,
  derive from the absolute age:
  - **Mantle temperature curve** `Tp(age)`: 1350 °C at 4.5 Gyr; ≈ 1550 °C at 1.5–2.0 Gyr (the
    peak, 2.5–3.0 Ga); held at ≈ 1550–1600 °C earlier. Piecewise linear, from Herzberg et al.
    2010.
  - **Radiogenic factor** `H(age)` from the four decay terms (§2.6).
  - **Plate-speed factor** `fU`:
    - conventional: `fU = (Q/Q₀)²·(ΔT₀/ΔT)²`, with `Q ∝ Tp`-driven scaling;
    - sluggish: `fU` from 0.5 at age ≤ 2.0 Gyr, ramping to 1 at 4.5 Gyr (Korenaga 2006);
    - off: `fU = 1`.
  - `mantle_heat_eff(t) = mantle_heat × fU(t)`, which feeds the existing uses (plate speeds,
    rifting probability, arc output).
  - A separate plume factor: sluggish gives weaker plumes in the past; conventional gives
    stronger.
- **Basis.** Korenaga 2006; Herzberg et al. 2010; Davies & Davies 2010.
- **Improves.** Realism (3 Gyr runs show tectonic tempo changing) and consistency (one physical
  driver instead of a constant knob).
- **Resolution.** Draft history only (scalar per step).
- **Cost.** Negligible.
- **Determinism.** Pure function of the age. Use libm `exp`.
- **Validation.**
  - Supercontinent recurrence 400–800 Myr at present-day settings; intervals longer early on in
    sluggish mode.
  - Mean plate speed near 4 cm/yr at age 4.5 Gyr.
- **Priority / effort.** **P1 / S**

---

**S2. Continental growth presets (time-varying `cont_target` / volume target)**

- **What.** `growth_curve ∈ {steady (Armstrong / Korenaga), early-fast (Rosas–Korenaga), Dhuime
  2012, Belousova}` gives `f_cont(age)`. The volume target, and the area target if it is kept,
  becomes `f_cont(age) × continental_crust_fraction`.
  - Growth is applied only through physical sources: arcs, plateau accretion and the
    volume-budget sources of `crust-and-cratons.md` F7. No random notch filling.
  - At planet ages over 2.5 Gyr all presets except Dhuime are ≈ flat, so the main effect is on
    runs that start early.
  - Also, change the default `continental_crust_fraction` from 0.35 to **0.41** for Earth-like
    worlds. It is crust area including shelves (Cogley 1984), not land.
- **Basis.** Dhuime et al. 2012; Korenaga 2021 (Rosas & Korenaga 2018; Guo & Korenaga 2020;
  Armstrong 1981); Belousova et al.; Scholl & von Huene 2009.
- **Improves.** Realism (long early runs grow their continents) and consistency (the target is a
  documented curve).
- **Resolution.** Draft.
- **Cost.** Negligible.
- **Determinism.** Fine.
- **Validation.** For the Dhuime preset, continental volume at age 1.5 Gyr (3 Ga) ≈ 65 % of its
  final value, ±5 %.
- **Priority / effort.** **P2 / S**

---

**S3. Freeboard: age-dependent ocean volume instead of a fixed ocean fraction**

- **What.** Solve sea level for a **water volume** `V_w(age)` (1.0× present after age 2 Gyr,
  rising to 1.5× at age 2.0 Gyr, i.e. 2.5 Ga; optionally up to 2× earlier; Korenaga 2021),
  instead of a fixed ocean fraction.
  - Optionally reduce the relief continents can support at high `Tp` (Rey & Coltice 2008: ≤ 2.5 km
    before the Neoarchean) by scaling the orogen thickening cap with `Tp`.
  - Keep `ocean_fraction` as a user override for "present-day" worlds.
  - The present solver already has a bounded volume anomaly; this generalises it.
- **Basis.** Flament et al. 2008 (2–3 % land at 2.5 Ga); Flament EGU 2014 (sea level
  +500–2000 m, < 12 % land); Korenaga 2021 (ocean volume history; emergence ≈ 2.5 Ga).
- **Improves.** Realism (Archean waterworlds with island arcs; continents emerge over time) and
  consistency (land follows hypsometry instead of a fixed fraction). It also removes the
  fixed-ocean-fraction artefact where only linear orogens stay emergent (see
  `crust-and-cratons.md` §2.9 item 6).
- **Resolution.**
  - Draft: per-step bisection on sea level, which already exists.
  - Standard: Phase F uses the final `V_w`.
- **Cost.** About the same as now: bisection over cell elevations, O(n log) per step.
- **Determinism.** Bisection with a fixed iteration count; sums in a fixed order.
- **Validation.**
  - Land fraction ≤ 12 % before 2.5 Ga in an Earth-history run.
  - 26–30 % land at present.
  - Land/continental-crust area ≈ 0.7 at present.
- **Priority / effort.** **P2 / M**

---

**S4. Faint young Sun in Phase F climate**

- **What.** Phase F's effective solar constant is
  `S = solar_constant × 1/(1 + 0.4·(4.57 − age)/4.57)`. Apply it only when the user opts into
  "planet age affects the Sun"; default off, so present-day presets are unchanged. Pair it with
  the carbon cycle: start CO₂ high when the planet is young.
- **Basis.** Gough 1981; Feulner 2012.
- **Improves.** Realism and consistency of young-planet worlds.
- **Resolution.** Phase F EBM (Standard). Scalar.
- **Cost.** None.
- **Determinism.** Fine.
- **Validation.** L/L₀ = 0.79 at age 1.57 Gyr (3 Ga before a 4.57 Gyr present).
- **Priority / effort.** **P3 / S**

---

**S5. Supercontinent-cycle metric and test**

- **What.**
  - Record supercontinent episodes: time spans where the largest continental component holds
    ≥ 70 % of continental area.
  - Report recurrence intervals and tenure in history metrics.
  - Add a 3 Gyr seeded regression test that expects 3–6 assemblies with a recurrence of
    400–800 Myr at `mantle_heat = 1`, `secular_mode = off`.
- **Basis.** Mitchell et al. 2021; Korenaga 2006.
- **Improves.** Reliability (an emergent check of the whole plate-dynamics stack) and realism.
- **Resolution.** Draft frames (every 5 Myr).
- **Cost.** Component labelling per frame, O(n). Negligible.
- **Determinism.** Fine.
- **Validation.** As stated.
- **Priority / effort.** **P2 / S**

---

**S6. Epoch-dependent initial state ("start at age X")**

- **What.** Initialise according to `planet_age_gyr`.
  - Young (< 1.5 Gyr): many small continental nuclei (proto-cratons) with thinner, hotter
    lithosphere. Craton seeds have keel tags but cover less area (S2). Ocean volume follows S3.
  - Middle (1.5–2.5 Gyr): supercraton-type clusters.
  - Mature (> 2.5 Gyr): today's init (large blobs with craton cores).
  - Craton ages (`craton_age_myr`) are drawn consistently with the stages of Artemieva & Mooney
    2001: > 2.5 Ga, 2.5–1.8 Ga, < 1.8 Ga.
- **Basis.** Artemieva & Mooney 2001; Korenaga 2006 (argues against many small *plates*; small
  *continents* in large plates are still consistent); Korenaga 2021.
- **Improves.** Realism of the initial conditions, and variety.
- **Resolution.** Draft init.
- **Cost.** Negligible.
- **Determinism.** Seeded as today.
- **Validation.** Craton-age histograms match the requested epoch.
- **Priority / effort.** **P3 / M**

## 5. How a starting-age parameter should drive tectonic intensity (summary)

```
age_abs(t) = planet_age_gyr + t_myr/1000
Tp(age)    = piecewise-linear: 1600 °C (≤1.5 Gyr) → 1550 (2.0) → 1350 (4.5)        [Herzberg 2010]
H(age)/H0  = Σ_i f_i · exp(λ_i · (4.5 − age))                                       [half-lives]
fU(age)    = sluggish:     lerp(0.5, 1.0, smoothstep(2.0, 4.5, age))                [Korenaga 2006]
             conventional: clamp((Q(age)/Q0)^2 · (ΔT0/ΔT(age))^2, 0.5, 3)
             off:          1
mantle_heat_eff = mantle_heat · fU(age)           → plate speeds, rift prob., arc flux
plume_factor    = sluggish ? (Q/Q0) : (H/H0)^0.5                                     (heuristic)
cont_target     = continental_crust_fraction · f_growth(age)                         [growth preset]
V_ocean         = V0 · w(age)  (1.0 for age ≥ 2.5 Gyr; up to 1.5 at age 2.0)          [Korenaga 2021]
S_sun           = S0 / (1 + 0.4·(4.57 − age)/4.57)                                   [Gough 1981]
```

`plume_factor` and the clamp bounds are engineering heuristics, not published values. Expose the
whole thing as an "Epoch" preset in the UI: Hadean / Archean / Proterozoic / Phanerozoic-like.

## 6. References

- Cawood, P.A. et al. (2009). Accretionary orogens through Earth history. *GSL Spec. Publ.* 318, 1–36. https://doi.org/10.1144/SP318.1
- Christensen, N.I. & Mooney, W.D. (1995). Seismic velocity structure and composition of the continental crust: a global view. *JGR* 100. https://pubs.usgs.gov/publication/70210156
- Cogley, J.G. (1984). Continental margins and the extent and number of the continents. *Rev. Geophys.* 22(2), 101–122. https://doi.org/10.1029/RG022i002p00101
- Davies, J.H. & Davies, D.R. (2010). Earth's surface heat flux. *Solid Earth* 1, 5–24. https://doi.org/10.5194/se-1-5-2010
- Dhuime, B., Hawkesworth, C.J., Cawood, P.A. & Storey, C.D. (2012). A change in the geodynamics of continental growth 3 billion years ago. *Science* 335, 1334–1336. https://pubmed.ncbi.nlm.nih.gov/22422979/ ; summary https://www.bristol.ac.uk/news/2012/8344.html
- Dhuime, B., Hawkesworth, C.J., Delavault, H. & Cawood, P.A. (2018). Rates of generation and destruction of the continental crust: implications for continental growth. *Phil. Trans. R. Soc. A* 376. https://ui.adsabs.harvard.edu/abs/2018RSPTA.37670403D
- Feulner, G. (2012). The faint young Sun problem. *Rev. Geophys.* 50. https://arxiv.org/abs/1204.4449
- Flament, N., Coltice, N. & Rey, P.F. (2008). A case for late-Archaean continental emergence from thermal evolution models and hypsometry. *EPSL* 275, 326–336. https://ro.uow.edu.au/smhpapers/4538
- Gough, D.O. (1981). Solar interior structure and luminosity variations. *Solar Phys.* 74, 21–34. https://doi.org/10.1007/BF00151270
- Herzberg, C., Condie, K. & Korenaga, J. (2010). Thermal history of the Earth and its petrological expression. *EPSL* 292, 79–88. https://doi.org/10.1016/j.epsl.2010.01.022
- Korenaga, J. (2006). Archean geodynamics and the thermal evolution of Earth. In *Archean Geodynamics and Environments*, AGU Geophys. Monogr. 164, 7–32. https://doi.org/10.1029/164GM03 (full text checked)
- Korenaga, J. (2018). Crustal evolution and mantle dynamics through Earth history. *Phil. Trans. R. Soc. A* 376, 20170408. https://people.earth.yale.edu/sites/default/files/korenaga18b.pdf (abstract-level)
- Korenaga, J. (2021). Was there land on the early Earth? *Life* 11(11), 1142. https://doi.org/10.3390/life11111142 (full text checked)
- Mitchell, R.N. et al. (2021). The supercontinent cycle. *Nat. Rev. Earth Environ.* 2, 358–374. https://doi.org/10.1038/s43017-021-00160-0 (abstract-level)
- Rey, P.F. & Coltice, N. (2008). Neoarchean lithospheric strengthening and the coupling of Earth's geochemical reservoirs. *Geology* 36. https://www.earthbyte.org/Resources/Pdf/ReyColtice-Geology08.pdf
- Santosh, M., Nance, R.D. & Murphy, J.B. (2014). The supercontinent cycle: a retrospective essay. *Gondwana Res.* 25, 4–29 (DOI from memory; verify).
- Scholl, D.W. & von Huene, R. (2009). *GSL Spec. Publ.* 318. https://doi.org/10.1144/SP318.4
- Artemieva, I.M. & Mooney, W.D. (2001). *JGR* 106(B8), 16387–16414. https://doi.org/10.1029/2000JB900439
