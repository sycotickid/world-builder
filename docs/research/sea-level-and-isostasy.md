# Sea level, isostasy and flexure: research notes for Terracana

Scope: how the solid Earth sets the height of continents and the depth of ocean basins
(isostasy, flexure, thermal subsidence, dynamic topography), and how sea level changes over
time (long-term eustasy from ocean-basin volume, glacio-eustasy and glacial isostatic
adjustment, freeboard).

**What the sim does now** (SPEC §6.2 step 8, §6.4, §6.8):
- Continental elevation comes from Airy isostasy of crust thickness.
- Ocean depth follows Parsons & Sclater, `d ≈ 2600 + 345√t` m, flattening for old crust.
- Foreland moats use a crude flexure: 25 % of a smoothed regional load deficit
  (`FLEX = 0.25`). Volcanic piles use their own flexural support (85 % of the pile smoothed
  over a few hundred km).
- Dynamic topography since R9 (engine 0.16.25): about 20 drifting swells up to 1 km and sags to −0.9 km, with
  zero global mean and filtered by the lithosphere, hotspot swells up to 1.5 km, plus thermal blanketing up
  to 450 m. §5 describes the state before.
- Passive margins thin toward shelves.
- **Sea level is solved for the user's target ocean fraction.** A ±80 m "water-volume
  anomaly" relaxes back to that target over 60 Myr (`EUSTASY_M`, `solve_sea_level` in
  `tectonics/surface.rs`).
- Phase F again binary-searches sea level for `oceanFraction`.
- The recent epoch applies −120 m glacial lowstands uniformly.

So sea level is currently a **target, not an outcome**. The main proposal below is to make it
an outcome of water volume plus ocean-basin shape, mostly the age distribution of the ocean
floor.

> Verification note: every citation below was checked for existence and bibliographic details
> (title, authors, venue, DOI) by web search or fetch. Some numerical coefficients come from
> secondary sources and are flagged where I could not read the primary text. The research
> session hit its web-search quota near the end, so a few classic numbers are marked
> *(unverified)*.

---

## 1. Isostasy

### 1.1 Airy vs Pratt

**Airy** (constant density, variable thickness). Crust of density ρc floats in mantle ρm.
Topography h above sea level, measured against a reference column of crust thickness H₀ and
elevation 0, is balanced by a root r:

- On land: `r = h·ρc/(ρm − ρc)`. With ρc = 2.8 and ρm = 3.3 g/cm³, r ≈ 5.6·h, so a 5 km
  plateau needs a ≈ 28 km root (≈ 63 km crust over a 35 km reference).
- Under water (depth d, water ρw = 1.03) there is an antiroot: `r' = d·(ρc − ρw)/(ρm − ρc)`.
- Elevation from thickness H: `h = (H − H₀)·(ρm − ρc)/ρm` above the reference elevation.
  With 2.8/3.3, `dh/dH ≈ 0.15`, so each extra km of crust adds ≈ 150 m (≈ 0.18 with
  ρc = 2.7). This sensitivity is why freeboard is so sensitive to crust thickness, and why
  "spaghetti" thin crust floods.

**Pratt** (constant compensation depth, variable density). This is the physically right
model for **thermal** topography: ridges, swells, cratonic keels, thermal blanketing. There
the column's density changes with temperature, `Δρ = −ρm·α·ΔT`, with
α ≈ 3.1 × 10⁻⁵ K⁻¹ (GDH1 value, below).

**Realistic densities.**

| Material | Density (g/cm³) |
|---|---|
| Upper crust | 2.65–2.75 |
| Bulk continental crust | 2.75–2.85 |
| Oceanic crust | ≈ 2.9 |
| Upper mantle at the surface | ≈ 3.3 |
| Sea water | 1.03 |

- Depleted cratonic mantle (harzburgite keel) is ~1 % less dense than fertile mantle at the
  same temperature. This compositional buoyancy roughly offsets the keel's cold (thermal)
  excess density, the "isopycnic" idea that makes cratons stable. That fact is general
  textbook knowledge and was not separately verified here.
- **Sim implication.** Our continents use Airy with a single density. Cratonic lithosphere
  is neutrally buoyant, not extra-high-standing: cratons sit at ~300–500 m, not on swells.

### 1.2 Limits of pure isostasy

[Molnar, England & Jones (2015)](https://doi.org/10.1002/2014JB011724), *JGR Solid Earth*
120:1932–1957, argue that most high terrain is isostatically compensated (crust thickness
and/or mantle-lithosphere density). They find little evidence that convective tractions
support more than ~100 m of high terrain in southern Africa, the Colorado Plateau, eastern
Asia or Anatolia.

That is a warning against our large dynamic-topography amplitudes over continents (§3).

---

## 2. Flexure (regional isostasy)

### 2.1 Equations (thin elastic plate; Turcotte & Schubert *Geodynamics*, standard)

**Flexural rigidity:**
```
D = E·Te³ / (12·(1 − ν²))      E ≈ 70–100 GPa, ν ≈ 0.25
```
- Te = 10 km → D ≈ 6.7 × 10²¹ N·m.
- Te = 30 km → D ≈ 1.8 × 10²³ N·m.
- Te = 80 km → D ≈ 3.4 × 10²⁴ N·m.

**Plate equation** for a load q(x), with infill density ρi (water, sediment or air):
```
D·∇⁴w + (ρm − ρi)·g·w = q
```

**Flexural parameter:** `α = [4D / ((ρm − ρi)·g)]^(1/4)`.
- Water infill (Δρ = 2.27): α ≈ 41 km at Te = 10 km, ≈ 94 km at Te = 30 km.
- Sediment infill (Δρ ≈ 0.9): ≈ 25 % larger.

**Line load V₀ on a broken plate** (trench, foreland edge):
`w = w₀·e^(−x/α)·cos(x/α)`.
- The flexural bulge sits at x_b = π·α (broken plate) or (3π/4)·α (continuous plate).
- The bulge height is ≈ 4–7 % of the maximum deflection w₀.

**Point load** (seamount): the moat radius is ≈ 2–3·α. For Hawaii, Te ≈ 25–30 km gives a
≈ 250 km moat and an ≈ 500 km arch.

**Spectral (fast) form** on a grid: `ŵ(k) = q̂(k) / ((ρm − ρi)·g + D·k⁴)`.
- Wavelengths λ ≫ 2π·α are fully compensated (Airy).
- Wavelengths λ ≪ 2π·α are uncompensated (supported by the plate).
- The transition (50 % compensation) is at `λ½ ≈ 2π·α·(1)^(1/4)` ≈ 250 km at Te = 10 km
  and ≈ 600 km at Te = 30 km.
- **Implication for the 110 km Draft mesh:** flexure is resolved for Te ≳ 10 km.

### 2.2 Elastic thickness distributions

**Oceanic lithosphere.** Te increases with plate age at the time of loading, tracking the
depth of an isotherm in a plate-cooling model.
- Watts (1978) related Te to the ≈ 450 °C isotherm (as summarised by
  [Bry & White 2007](https://topex.ucsd.edu/pub/class/geodynamics/HW7_papers/C_Bry_et_al_2007.pdf)).
- Other compilations put it between 300 and 600 °C
  ([Oxford flexure group](https://www.earth.ox.ac.uk/research-groups/marine-geology-and-geophysics/lithospheric-flexure/);
  [Burov & Diament 1995](https://doi.org/10.1029/94JB02770): ~600 °C).
- For a half-space cooling model, z_T = 2·erfc⁻¹(1 − T/Tm)·√(κt). With Tm = 1350 °C,
  T = 450 °C and κ = 1 × 10⁻⁶ m²/s, erfc⁻¹(0.667) ≈ 0.31, so
  **Te ≈ 0.62·√(κt) ≈ 3.5·√(t/Myr) km**. That gives ≈ 2.7√t to 4√t km depending on the
  isotherm, Te ≈ 25–35 km at 80 Myr, saturating near 40–50 km.
- Watts, Zhong & Hunter (2013), *Annu. Rev. Earth Planet. Sci.* 41:443, summarise that Te
  increases with plate age and **decreases with load age** (viscoelastic relaxation).
- Craig & Copley (2014) note that trench-outer-rise Te correlates poorly with plate age
  (yielding/bending).

**Continental lithosphere.**
- Te ≈ 20–30 km in thermally young regions, 40–50 km in older ones, and **> 100 km in
  cratons** (summary in the
  [Wikipedia Te review](https://en.wikipedia.org/wiki/Effective_elastic_thickness_of_the_lithosphere),
  citing [Burov & Diament 1995](https://doi.org/10.1029/94JB02770) and Tesauro et al. 2012).
- Burov & Diament (1995): continental Te bears little relation to a single isotherm.
  - It depends on crust–mantle **decoupling**: a weak lower crust in thick, warm crust cuts
    Te to ≈ the crustal thickness or less.
  - It also depends on plate **curvature**: big loads make the plate yield and lower Te.
  - Practical rule: thick hot orogenic crust gives low Te (Tibet ≈ 10–20 km); old cold
    shields give high Te (60–100+ km).

### 2.3 Sim relevance

- `FLEX = 0.25` of a smoothed deficit is not a plate solution: it has no age or Te
  dependence, no forebulge and no wavelength selection.
- A per-cell Te field (oceanic `Te = 3.5√age`, capped at 45 km; continental 15–100 km by
  "cratonness" and inverse crust temperature) plus a spectral or iterative plate solve gives
  physically placed:
  - foreland basins (width ≈ π·α ≈ 150–400 km);
  - forebulges (+50–200 m, which may expose arches between basins);
  - outer rises at trenches (+200–500 m);
  - flexural moats around volcanic islands.

---

## 3. Ocean-floor thermal subsidence

**Half-space cooling** (Turcotte & Oxburgh 1967; Davis & Lister 1974):
`d(t) = d_r + 2·ρm·α·(Tm − T₀)/(ρm − ρw)·√(κt/π)`, empirically ≈ d_r + 350·√t m (t in Myr).

**Parsons & Sclater (1977)**
([doi:10.1029/JB082i005p00803](https://doi.org/10.1029/JB082i005p00803), *JGR* 82:803):
- Young floor: `d = 2500 + 350·√t` m for t ≲ 70 Myr.
- Old floor: `d = 6400 − 3200·exp(−t/62.8)` m, approaching ≈ 6.4 km.
- Heat flow: `q = 11.3/√t` µcal cm⁻² s⁻¹ (0–120 Myr).
- Plate thickness ≈ 125 km, base temperature 1350 °C, α = 3.2 × 10⁻⁵ K⁻¹
  ([abstract via ADS](https://ui.adsabs.harvard.edu/abs/1977JGR....82..803P/abstract);
  [summary](https://en.wikipedia.org/wiki/Seafloor_depth_versus_age)).

**Stein & Stein (1992), GDH1** (*Nature* 359:123–129,
[doi:10.1038/359123a0](https://doi.org/10.1038/359123a0)):
- A joint fit to heat flow and depth gives a hotter, thinner plate: **95 km, 1450 °C,
  α = 3.1 × 10⁻⁵ K⁻¹**. These parameters were confirmed by a citing study found in search.
- The commonly reproduced depth–age form is `d = 2600 + 365·√t` for t < 20 Myr and
  `d = 5651 − 2473·exp(−0.0278·t)` for t ≥ 20 Myr *(coefficients unverified against the
  primary text; a published MATLAB implementation uses the same 0.0278 Myr⁻¹ and 20 Myr
  break)*.
- GDH1 overpredicts heat flow near the ridges and does not capture the extra shallowing of
  some old floor (a later critique).
- Depth anomalies against GDH1: most > +500 m anomalies sit on hotspot or volcanic regions,
  and most < −1000 m sit near continental margins (sediment load and transition)
  ([Stein & Stein accepted MS](https://www.mantleplumes.org/DLABook/Stein_Accepted.pdf)).

**Sim relevance.**
- Our `2600 + 345√t` is close to GDH1 young floor (+20 m per √Myr).
- The old-floor behaviour matters for eustasy: GDH1 old floor flattens at ≈ 5.65 km;
  half-space keeps deepening.
- Recommended: use GDH1 exactly (two branches), with a sediment-load correction
  `Δd = −s·(ρm − ρs)/(ρm − ρw)` (≈ −0.6–0.7·s for ρs ≈ 1.9–2.2).

---

## 4. Passive-margin thermal subsidence (McKenzie 1978)

McKenzie (1978), *EPSL* 40:25–32,
[doi:10.1016/0012-821X(78)90071-7](https://doi.org/10.1016/0012-821X(78)90071-7).
Instantaneous uniform stretching by a factor β thins the crust and lithosphere and raises
hot asthenosphere.

1. **Initial (syn-rift) subsidence** S_i depends on crust thickness tc, lithosphere
   thickness a, densities and β:
   `S_i = a·[(ρm − ρc)·(tc/a)·(1 − α·Tm·tc/(2a)) − α·Tm·ρm/2]·(1 − 1/β) / (ρm·(1 − α·Tm) − ρw)`.
   - For tc = 35 km, a = 125 km and β = 2: ≈ 2 km water-loaded.
   - Uplift instead if tc/a is small.
2. **Thermal (post-rift) subsidence** decays with time constant
   `τ = a²/(π²κ) ≈ 50–60 Myr` (a = 125 km, κ = 0.8–1 × 10⁻⁶):
   `S(t) ≈ E₀·(β/π)·sin(π/β)·(1 − e^(−t/τ))`, with E₀ ≈ 3.2 km water-loaded.
   - β = 2 adds ≈ 2 km more over ~100 Myr.
   - Sediment loading amplifies the total ×2–3.

**Sim relevance.** "Passive-margin thinning" exists but has no β-dependent, exponentially
decaying thermal subsidence. A rifted margin should:
- carry its stretch factor β (from rift thinning: β = H₀/H);
- subside with τ ≈ 60 Myr. This builds deep sediment wedges and keeps old margins
  low-lying, which helps coastal plains and shelves form naturally.

---

## 5. Dynamic topography

- **Observations** ([Hoggard, White & Al-Attar 2016](https://doi.org/10.1038/ngeo2709),
  *Nat. Geosci.* 9:456): 2,120 oceanic spot measurements of residual depth show peak
  amplitudes of **±1 km** at wavelengths **~10³ km**. Convection models predict ±2 km
  dominated by **~10⁴ km**. The shorter wavelength points to a shallow asthenospheric
  channel source.
- **Continents:** [Molnar et al. 2015](https://doi.org/10.1002/2014JB011724) argue for
  ≲ 100 m of convectively supported continental topography. Southern Africa's elevation is
  better explained isostatically.
- **Global sea-level effect.** Dynamic topography changes basin volume by < 100 m of sea
  level, and regional effects can be larger
  ([Flament et al. 2013 review](https://www.earthbyte.org/Resources/Pdf/Flament_etal_2013_ObservationsAndModelsOfDynTopo.pdf),
  citing Conrad & Husson 2009: ~90 ± 20 m offset, up to ~1 m/Myr of present rise).

**Sim relevance (before R9).**
- ~20 swells up to 1.6 km is at the high end of model predictions and above the observed
  ±1 km.
- Continental swells up to 1.6 km plus 800 m blanketing could produce ~2.4 km of
  non-isostatic continental relief. That is well above what Molnar et al. allow and is a
  plausible source of unrealistic interior highs.
- Suggested:
  - oceanic swells ≤ ±1 km at λ ≈ 1000–2000 km;
  - continental expression scaled by ≈ 0.3–0.5 (thick lithosphere filters short
    wavelengths);
  - blanketing ≤ 500 m;
  - the **net** basin-volume effect of the swell field fed into eustasy (§7).

---

## 6. Hypsometry and freeboard

**Earth's hypsometry**, computed in this repo from the ETOPO1 ice-surface 0.5° fixture
(`crates/worldcore/tests/fixtures/earth_etopo1_0p5deg.i16`, cos-latitude weighted; the
script is a 15-line node program):

| Quantity | Value |
|---|---|
| Land fraction | 29.0 % |
| Mean land elevation (ice surface, includes Antarctica/Greenland ice) | **+798 m** (the textbook "≈ 840 m" uses bedrock/other DEMs) |
| Mean ocean depth | **−3686 m** (cf. Charette & Smith 2010, *Oceanography* 23(2), [doi:10.5670/oceanog.2010.51](https://doi.org/10.5670/oceanog.2010.51): 3682 m, 1.332 × 10⁹ km³) |
| Ocean area 0 to −200 m (shelf) | 6.6 % of ocean |
| Ocean area −3000 to −6000 m (abyssal) | **75 %** of ocean |
| Modal bins (500 m, % of globe) | 0–500 m: 16.0 %; −500–0: 6.5 %; −4500 to −5000: 11.6 %; −5000 to −5500: 11.3 % |
| Land above 2 km | ≈ 3.1 % of globe (≈ 11 % of land, inflated by the ice sheets) |

**Bimodality.** Earth's hypsometry has two modes: continental (≈ 0–500 m) and abyssal
(≈ −4 to −5.5 km).
- The cause is two crust types: ~35–40 km continental crust at 2.8 g/cm³ against ~7 km
  oceanic crust at 2.9 g/cm³ over aged mantle.
- The continental mode sits **right at sea level** because erosion acts much more
  efficiently subaerially than below sea level. This caps mean continental elevation at a
  few hundred metres above sea level (Whitehead & Clift; e.g.
  [Whitehead 2009, JGR](https://www2.whoi.edu/staff/jwhitehead/wp-content/uploads/sites/123/2017/11/2009_Whitehead_ContinentElevation_JGR.pdf)).

**Freeboard.** Continental freeboard (mean continental elevation relative to sea level) has
stayed roughly constant since the Archean, within a few hundred metres (Wise 1974).
[Schubert & Reymer (1985), Nature 316:336](https://www.nature.com/articles/316336a0.pdf)
use it to constrain continental growth:
- +200 m of freeboard change since the Archean needs only ~10 % crustal growth;
- −200 m needs ~40 %.

**Sim relevance.**
- Our sea level is set by a target ocean fraction, so freeboard is not an emergent check.
- With a physical eustasy (§7), freeboard should come out at ~+200–800 m mean land
  elevation and ~25–35 % land, given ~40 % continental crust area. That becomes a
  **validation metric**, not an input.

---

## 7. Long-term eustasy

### 7.1 Magnitudes and drivers

- **Haq, Hardenbol & Vail (1987)**, *Science* 235:1156–1167
  ([PDF](https://mantleplumes.awh.durham.ac.uk/WebDocuments/Haq1987.pdf)): the classic
  sequence-stratigraphic curve. Mesozoic periods were reappraised by Haq 2014 (Cretaceous),
  2017 and 2018. Long-term Cretaceous highstand ~100–250 m. The absolute amplitudes are
  debated.
- **Müller et al. (2008)**, *Science* 319:1357–1362
  ([doi:10.1126/science.1151540](https://doi.org/10.1126/science.1151540)):
  - Ocean-basin volume from age grids gives a **Late Cretaceous sea level ≈ 170 m above
    present (range 85–270 m)**.
  - It also predicts ~120 m of further fall over the next 80 Myr as the oceans age.
  - Mechanism: young, fast-spread Pacific and Tethyan floor, plus subduction of young
    crust, plus Pangea break-up creating new shallow Atlantic floor.
- **Wright et al. (2020)**, *Earth-Sci. Rev.* 208:103293
  ([doi:10.1016/j.earscirev.2020.103293](https://doi.org/10.1016/j.earscirev.2020.103293)):
  basin-volume sea level changed ~200 m since the Jurassic. The less-constrained terms are
  large:

  | Term | Sea-level effect (m) |
  |---|---|
  | Back-arc basins | up to 120 |
  | Spreading asymmetry | up to 150 |
  | Sediment | 75–165 |
  | Large igneous provinces | 45 |
- **Hays & Pitman (1973)**, *Nature* 246:18–22
  ([doi:10.1038/246018a0](https://doi.org/10.1038/246018a0)): the original link between
  ridge volume (spreading rate) and Cretaceous transgression.
- **Supercontinent cycle.**
  - Assembly ages the ocean floor (old floor in one superocean), so sea level is low:
    Pangea, Permo-Triassic lowstand.
  - Break-up adds young, shallow floor and long ridges, so sea level is high: Cretaceous
    epeiric seas (Western Interior Seaway, trans-Saharan seaway).
  - Thermal blanketing of the supercontinent also raises it and lowers relative sea level
    there.
- **Rates:** long-term eustasy runs ~1–10 m/Myr; Conrad & Husson's dynamic-topography term
  ~1 m/Myr.

### 7.2 Ridge-age → sea-level sensitivity (computed for this note)

The age–area distribution of today's ocean floor is close to triangular (area decreasing
linearly to zero at the oldest age t_m; mean age = t_m/3 ≈ 60 Myr). Mean water-loaded floor
depth for such distributions, computed in this repo with both age–depth laws:

| t_m (Myr) | Mean age | Mean depth, GDH1 | Mean depth, Parsons–Sclater |
|---|---|---|---|
| 90 | 30 | 4371 m | 4265 m |
| 120 | 40 | 4576 m | 4515 m |
| 150 | 50 | 4728 m | 4717 m |
| 180 (≈ today) | 60 | 4844 m | 4884 m |
| 240 | 80 | 5010 m | 5141 m |

- Halving the mean age (60 → 30 Myr, i.e. doubling the spreading rate) shallows the abyssal
  floor by ~470 m (GDH1).
- After hydro-isostatic correction (×(ρm − ρw)/ρm ≈ 0.69) and with ~75 % of the ocean
  being age-controlled abyssal floor, the rise is ≈ **240 m**.
- Mean age 60 → 40 Myr gives ≈ 140 m.
- These match the Müller et al. (2008) Cretaceous range, which confirms that **ridge-age
  driven eustasy alone gives Earth-like ±100–250 m swings**. That is 2–3× more than our
  ±80 m anomaly cap allows.

### 7.3 Epeiric seas and continental flooding

- With mean land at a few hundred metres and a very flat 0–500 m mode (16 % of the globe),
  +100 m of sea level floods ≈ 4–6 % of the globe, ~15–20 % of the continents.
- Cretaceous flooding of continents is usually quoted at ~20–30 % (not verified here).
- This hypsometric amplification is why epeiric seas, carbonate platforms and evaporite
  basins appear and vanish with eustasy. It matters for our stratigraphy (carbonate on
  "warm shallow continental seas").

---

## 8. Glacio-eustasy and glacial isostatic adjustment (GIA)

- **LGM global mean sea level.**
  [Lambeck et al. 2014](https://doi.org/10.1073/pnas.1411762111), *PNAS* 111:15296,
  inverting ~1000 far-field observations:
  - a slow fall to **−134 m** at 29–21 ka;
  - a rapid fall of ~40 m in < 2 kyr at ~30 ka;
  - after ~6.7 ka, no global oscillations > 15–20 cm on > 200 yr scales.
  - A commentary gives −134 to −140 m. The literature range is −105 to −163 m, many
    estimates ~−120 to −130 m.
- **ICE-6G_C (VM5a):**
  [Peltier, Argus & Drummond 2015](https://doi.org/10.1002/2014JB011176), *JGR Solid Earth*
  120:450–487. A global ice-history + viscosity model refined with GPS uplift.
- **Present GIA rates** (summary via
  [Wikipedia: post-glacial rebound](https://en.wikipedia.org/wiki/Post-glacial_rebound),
  citing BIFROST/Johansson 2002, Sella 2007):
  - ≈ 11 mm/yr peak uplift in the northern Gulf of Bothnia;
  - generally ≲ 1 cm/yr;
  - peripheral bulges (e.g. US mid-Atlantic coast) **subsiding**, ~1–2 mm/yr (magnitude
    not verified);
  - several hundred metres of total rebound near ice centres.
- **Far field.** Equatorial ocean siphoning (~0.5 mm/yr fall at low-latitude islands
  during the late Holocene) and continental levering cause the mid-Holocene highstands
  (~1–3 m) on tropical coasts
  (Mitrovica & Milne 2002, *QSR* 21:2179–2190; DOI not verified).
- **Relative sea level** = eustatic − local land motion (GIA + tectonics + sediment
  compaction + dynamic topography). Near former ice sheets, RSL *fell* through the
  Holocene (raised beaches), while peripheral bulge areas saw RSL rise faster than eustatic.

**Sim relevance.**
- The recent epoch uses a uniform −120 m. A cheap "GIA-lite" gives realistic glacial-coast
  geography:
  - local depression under ice ≈ 0.27–0.3 × ice thickness (ρi/ρm, minus flexural
    smoothing);
  - a forebulge at ≈ 150–250 km outside the margin (+20–60 m);
  - rebound with τ ≈ 3–5 kyr *(standard Fennoscandian relaxation time; unverified here)*.

  It would create raised marine terraces, drowned forebulge coasts, isostatic lakes at the
  ice margin (Agassiz) and land bridges that open later than eustasy alone suggests.

---

## 9. Gaps in our sim

1. **Sea level is an input (target ocean fraction) with a ±80 m tolerance.**
   - Earth-like ridge-age eustasy needs ±150–250 m.
   - Supercontinent cycles cannot express transgression and regression honestly.
   - Freeboard cannot be validated.
   - The ±80 m cap may also hide a basin-volume imbalance: spaghettification could be
     worsened when area-targeted sea level floods thin crust.
2. **No real flexure.** `FLEX = 0.25` has no Te, no forebulge, no age dependence and no
   wavelength selection. Volcanic flexure is a fixed 85 % smoothing.
3. **Ocean depth law is half-space-like** (`2600 + 345√t`, ad hoc flattening) instead of
   GDH1 with a sediment-load correction. Old-floor depth controls eustasy.
4. **No McKenzie-style post-rift thermal subsidence** keyed to stretching β.
5. **Dynamic topography amplitudes are high** (1.6 km swells + 800 m blanketing on
   continents) against ±1 km observed in oceans and ≲ 100 m argued for continents.
6. **Single Airy density;** no cratonic isopycnic keel. Cratons do not flex stiffly (no Te).
7. **Recent epoch: uniform −120 m,** no GIA. LGM best estimate is −130 ± 10 m (Lambeck).
8. **Phase F re-solves sea level for `oceanFraction`** rather than inheriting the history's
   water volume, so the finished map can disagree with the history's final coastline.

---

## 10. Candidate features

### F1. Physically driven eustasy (water-volume conservation)

- **What it is.** Replace "sea level for target ocean fraction" with "sea level that holds
  a fixed ocean water volume V_w" in the history loop and Phase F.
  1. V_w is calibrated **once at t = 0** so that the initial ocean fraction matches the
     user's `oceanFraction`. The UI meaning is preserved: "initial / mean ocean fraction".
  2. Air-loaded basement elevation per cell:
     `e_a = −d_w(age, sediment)·(ρm − ρw)/ρm` on oceanic crust (GDH1 + sediment), and
     Airy elevation on continental crust (+ swells, flexure).
  3. Solve S such that `Σ_i A_i·max(0, S − e_a,i)·ρm/(ρm − ρw) = V_w`. This is local
     hydro-isostasy, exact for Airy. Use the existing `Hyps` bracketed binary search;
     monotone, O(n log n) or O(n) with a histogram.
  4. Optional slow V_w drift: ice volume (glacio-eustasy, recent epoch only) and mantle
     regassing (≤ 0.1 m/Myr; ignore by default).
  5. Remove the `EUSTASY_M` clamp. Keep a soft safety clamp of ±400 m.
- **Scientific basis.** Müller et al. 2008; Wright et al. 2020; Hays & Pitman 1973; GDH1
  (Stein & Stein 1992); Parsons & Sclater 1977. §7.2 shows ridge-age alone gives the right
  ±100–250 m amplitude.
- **Improves.**
  - **Realism:** Cretaceous-style epeiric seas after break-up; Pangea lowstands.
  - **Consistency:** history and Phase F coastlines agree; freeboard emerges.
  - **Reliability:** the hidden flooding of thin crust becomes diagnosable.
- **Modelling at our resolutions.** Draft history every step. Phase F uses the history's
  V_w, mapped to the Standard mesh by area-weighted resampling and re-solved once.
- **Expected cost.** One extra pass per step (~40k cells): ≪ 1 ms. A 1500-step history adds
  < 1 s worst case. Negligible memory.
- **Determinism.** Pure function of state. Use the fixed-order sum (already in `Hyps`);
  avoid f32 accumulation (use f64 as now).
- **Validation metrics.**
  - Run a 1000+ Myr world and record S(t): peak-to-trough 150–300 m, with the high after
    supercontinent break-up.
  - Mean land elevation +300–850 m (Earth ice-surface 798 m).
  - Land fraction 25–35 % for Earth-like crust area.
  - Present abyssal mean depth ≈ 3.7–4.9 km.
- **Priority / effort:** **P1, M.**

### F2. Age-dependent ocean depth (GDH1) with sediment and LIP corrections

- **What it is.** Replace `2600 + 345√t` + ad hoc flattening with the two-branch GDH1:
  - `d = 2600 + 365√t` (t < 20 Myr);
  - `d = 5651 − 2473·e^(−0.0278t)` (t ≥ 20 Myr).
  - Subtract the sediment load (`0.65·s`).
  - Add oceanic-plateau thickening via Airy (already present for plume heads).
- **Scientific basis.** Stein & Stein 1992; Parsons & Sclater 1977; Stein & Stein accepted
  MS (depth-anomaly statistics).
- **Improves.** Realism of abyssal depth and old-ocean flattening; feeds F1.
- **Modelling at our resolutions.** Draft and Standard, per cell, closed form.
- **Expected cost.** Trivial.
- **Determinism.** Uses `math::sqrt` and `math::exp` (libm).
- **Validation metrics.**
  - Mean depth of 80–120 Myr floor ≈ 5.5–5.6 km.
  - Ridge crest ≈ 2.6 km.
  - Earth hypsometric abyssal mode at −4.5 to −5.5 km (≈ 23 % of globe).
- **Priority / effort:** **P1, S.**

### F3. Thin-plate flexure with a variable Te field

- **What it is.** Solve `D∇⁴w + Δρ·g·w = q` for all loads: orogens, sediment wedges,
  volcanic piles, ice sheets, water.
  - Te per cell:
    - oceanic: `Te = clamp(3.5·√age_at_loading, 3, 45)` km;
    - continental: `Te = 15 + 85·cratonness`, reduced to ≤ 20 km where the crust is
      > 50 km thick (decoupled, hot orogen).
  - Solver: Jacobi or multigrid relaxation of the biharmonic on the Voronoi mesh, or a
    spherical-harmonic solve with an effective uniform Te plus a local correction. Warm
    start from the previous step's w, so 5–20 sweeps per step suffice.
- **Scientific basis.** Turcotte & Schubert (standard plate theory); Watts 1978/2001;
  Burov & Diament 1995; Watts, Zhong & Hunter 2013.
- **Improves.**
  - **Realism:** foreland-basin widths and forebulges; outer rises at trenches; moats and
    arches around islands; stiff cratons that resist sagging.
  - **Consistency:** a single mechanism replaces `FLEX` and the 85 % volcanic smoothing.
- **Modelling at our resolutions.** Draft (110 km) resolves α ≥ 40 km (Te ≥ 10 km). On
  weaker plates use Airy (local). Standard: same solve once in Phase F. Detail: not needed.
- **Expected cost.** ~40k cells × 12 neighbours² × 10 sweeps ≈ 50 M flops per step, about
  10–30 ms. Over 1500 steps that is 15–45 s, **too expensive at every step**, so solve
  every 5th step (2–9 s) or only when loads change by > 5 %. Memory: 2 f32 fields.
- **Determinism.** Fixed sweep order, Jacobi (not Gauss–Seidel with parallel races), f64
  accumulation.
- **Validation metrics.**
  - Foreland basin width / α against Te: Himalaya Te ≈ 40–70 km for India gives a
    Ganges-basin width of ≈ 250–450 km.
  - Hawaiian moat ≈ 250 km, arch ≈ 500 km at Te ≈ 25–30 km.
  - Outer-rise height +200–500 m.
- **Priority / effort:** **P2, L.**

### F4. McKenzie post-rift subsidence on stretched margins

- **What it is.** Store the stretch factor β (= initial / thinned crust thickness) when rift
  thinning acts. Afterwards:
  - add thermal subsidence `S(t) = E₀·(β/π)·sin(π/β)·(1 − e^(−t/τ))` with E₀ ≈ 3.2 km
    (water-loaded) and τ ≈ 60 Myr;
  - add the initial Airy (crustal) subsidence from thinning, already implied by Airy;
  - let the sediment loading response (Airy or flexural) amplify it.
- **Scientific basis.** McKenzie 1978.
- **Improves.** Realism of passive margins:
  - deep sediment prisms (10+ km);
  - slowly subsiding coastal plains;
  - long-lived shelves;
  - a physically placed ocean–continent transition.
- **Modelling at our resolutions.** Draft per parcel (β and rift age are advected scalars).
- **Expected cost.** 2 f32 per parcel; trivial CPU.
- **Determinism.** Closed form.
- **Validation metrics.**
  - Margin basement depth after 100 Myr at β = 2–4: 4–7 km (sediment-loaded);
    water-loaded thermal subsidence ≈ 2–3 km.
  - Atlantic margin sediment thickness 8–15 km.
- **Priority / effort:** **P2, S–M.**

### F5. Re-scaled dynamic topography and net basin-volume coupling

- **What it is.**
  - Cap oceanic swells at ±1 km, λ ≈ 1–2 × 10³ km.
  - Scale continental expression by 0.3–0.5 (thick lithosphere filters).
  - Cap thermal blanketing at ~500 m.
  - Feed the area integral of oceanic dynamic topography into F1 automatically (the volume
    solve does it for free).
- **Scientific basis.** Hoggard et al. 2016; Molnar et al. 2015; Flament et al. 2013;
  Conrad & Husson 2009 (via Flament).
- **Improves.** Realism: prevents ~2 km non-isostatic continental interiors and restores a
  near-sea-level continental mode. Consistency: dynamic topography moves sea level by
  < 100 m, as on Earth.
- **Modelling at our resolutions.** Draft; parameters only.
- **Expected cost.** None.
- **Determinism.** Unchanged.
- **Validation metrics.**
  - Residual-topography spectrum: rms ≈ 300–500 m in oceans, peak ±1 km.
  - Continental share above 1 km ≈ 25–35 % of land (Earth ice-surface: ~25 % of land above
    1 km from the table above, inflated by ice).
- **Priority / effort:** **P1, S.**

### F6. Freeboard / hypsometry validation harness

- **What it is.** A test that reports for every seed and age:
  - mean land elevation;
  - land fraction;
  - shelf area fraction (0 to −200 m);
  - abyssal mode depth;
  - hypsometric bimodality: the trough between modes at −1 to −3 km should hold < 2 % of
    the globe per 500 m bin, against Earth's 1.4–1.7 %.

  Compare against the ETOPO numbers in §6 (computed from our fixture).
- **Scientific basis.** ETOPO-derived hypsometry; freeboard constancy (Wise 1974; Schubert
  & Reymer 1985).
- **Improves.** Reliability: catches spaghettification (thin crust lowers the continental
  mode and raises the trough bins) and sea-level drift.
- **Modelling at our resolutions.** Draft history snapshots; Standard final.
- **Expected cost.** Test-time only.
- **Determinism.** N/A.
- **Validation metrics.** As listed. Earth: 29 % land, +798 m land mean, −3686 m ocean
  mean, 6.6 % of ocean as shelf.
- **Priority / effort:** **P1, S.**

### F7. GIA-lite for the recent epoch

- **What it is.**
  - LGM lowstand of −130 m (not −120).
  - Local isostatic depression under ice ≈ 0.3·H (flexurally smoothed, α ≈ 100 km).
  - Forebulge +20–60 m at 150–250 km outside the margin.
  - Exponential rebound after deglaciation (τ ≈ 4 kyr) with a residual depression today of
    ≈ 5–10 % in still-rebounding areas.
  - Optional far-field 1–3 m mid-Holocene highstand on tropical coasts.
- **Scientific basis.** Lambeck et al. 2014; Peltier et al. 2015 (ICE-6G_C); Mitrovica &
  Milne 2002; BIFROST rates (≈ 11 mm/yr peak).
- **Improves.** Realism of glaciated-coast geography (raised beaches, proglacial lakes,
  drowned bulge coasts) and land-bridge timing.
- **Modelling at our resolutions.** Standard, recent epoch only. Reuse the F3 solver, or
  a simple Gaussian smoothing as the flexure proxy.
- **Expected cost.** < 0.2 s.
- **Determinism.** Closed form or smoothing.
- **Validation metrics.**
  - Hudson Bay / Gulf of Bothnia style present uplift ≈ 10 mm/yr at sheet centres.
  - Earth LGM −134 m (Lambeck).
- **Priority / effort:** **P3, M.**

### F8. Cratonic isopycnic keel (density-compensated thick lithosphere)

- **What it is.** Track a lithosphere-thickness / depletion scalar per continental parcel.
  - Its thermal and compositional density terms cancel, so cratons do not stand
    anomalously high or low.
  - Use it for high Te (F3) and for resistance to rift thinning and erosion. This also
    helps anti-spaghettification (rifts avoid cratons).
- **Scientific basis.** Burov & Diament 1995 (craton Te > 100 km); the isopycnic concept is
  textbook, not verified here.
- **Improves.** Consistency and reliability: stable cratonic cores over Gyr.
- **Modelling at our resolutions.** Draft per parcel.
- **Expected cost.** 1 f32 per parcel.
- **Determinism.** Advected scalar.
- **Validation metrics.**
  - Craton mean elevation 300–600 m.
  - Cratons survive ≥ 2 Gyr with < 20 % area loss.
- **Priority / effort:** **P2, S** (shared with the anti-spaghetti work).

---

## 11. References (verified existence; DOIs as found)

- Bry, M. & White, N. (2007). Reappraising elastic thickness variation at oceanic trenches.
  *JGR* 112. [PDF](https://topex.ucsd.edu/pub/class/geodynamics/HW7_papers/C_Bry_et_al_2007.pdf)
- Burov, E. B. & Diament, M. (1995). The effective elastic thickness (Te) of continental
  lithosphere: What does it really mean? *JGR* 100:3905–3927.
  [doi:10.1029/94JB02770](https://doi.org/10.1029/94JB02770)
- Charette, M. A. & Smith, W. H. F. (2010). The volume of Earth's ocean. *Oceanography*
  23(2):112–114. [doi:10.5670/oceanog.2010.51](https://doi.org/10.5670/oceanog.2010.51)
- Flament, N., Gurnis, M. & Müller, R. D. (2013). A review of observations and models of
  dynamic topography. *Lithosphere* 5:189–210.
  [PDF](https://www.earthbyte.org/Resources/Pdf/Flament_etal_2013_ObservationsAndModelsOfDynTopo.pdf)
- Haq, B. U., Hardenbol, J. & Vail, P. R. (1987). Chronology of fluctuating sea levels since
  the Triassic. *Science* 235:1156–1167.
  [PDF](https://mantleplumes.awh.durham.ac.uk/WebDocuments/Haq1987.pdf)
- Hays, J. D. & Pitman, W. C. (1973). Lithospheric plate motion, sea level changes and
  climatic and ecological consequences. *Nature* 246:18–22.
  [doi:10.1038/246018a0](https://doi.org/10.1038/246018a0)
- Hoggard, M. J., White, N. & Al-Attar, D. (2016). Global dynamic topography observations
  reveal limited influence of large-scale mantle flow. *Nat. Geosci.* 9:456–463.
  [doi:10.1038/ngeo2709](https://doi.org/10.1038/ngeo2709)
- Lambeck, K., Rouby, H., Purcell, A., Sun, Y. & Sambridge, M. (2014). Sea level and global
  ice volumes from the Last Glacial Maximum to the Holocene. *PNAS* 111:15296–15303.
  [doi:10.1073/pnas.1411762111](https://doi.org/10.1073/pnas.1411762111)
- McKenzie, D. (1978). Some remarks on the development of sedimentary basins. *EPSL*
  40:25–32. [doi:10.1016/0012-821X(78)90071-7](https://doi.org/10.1016/0012-821X(78)90071-7)
- Mitrovica, J. X. & Milne, G. A. (2002). On the origin of late Holocene sea-level
  highstands within equatorial ocean basins. *QSR* 21:2179–2190.
- Molnar, P., England, P. C. & Jones, C. H. (2015). Mantle dynamics, isostasy, and the
  support of high terrain. *JGR Solid Earth* 120:1932–1957.
  [doi:10.1002/2014JB011724](https://doi.org/10.1002/2014JB011724)
- Müller, R. D., Sdrolias, M., Gaina, C., Steinberger, B. & Heine, C. (2008). Long-term
  sea-level fluctuations driven by ocean basin dynamics. *Science* 319:1357–1362.
  [doi:10.1126/science.1151540](https://doi.org/10.1126/science.1151540)
- Parsons, B. & Sclater, J. G. (1977). An analysis of the variation of ocean floor
  bathymetry and heat flow with age. *JGR* 82:803–827.
  [doi:10.1029/JB082i005p00803](https://doi.org/10.1029/JB082i005p00803)
- Peltier, W. R., Argus, D. F. & Drummond, R. (2015). Space geodesy constrains ice age
  terminal deglaciation: The global ICE-6G_C (VM5a) model. *JGR Solid Earth* 120:450–487.
  [doi:10.1002/2014JB011176](https://doi.org/10.1002/2014JB011176)
- Schubert, G. & Reymer, A. P. S. (1985). Continental volume and freeboard through
  geological time. *Nature* 316:336–339.
  [PDF](https://www.nature.com/articles/316336a0.pdf)
- Stein, C. A. & Stein, S. (1992). A model for the global variation in oceanic depth and
  heat flow with lithospheric age. *Nature* 359:123–129.
  [doi:10.1038/359123a0](https://doi.org/10.1038/359123a0)
- Watts, A. B., Zhong, S. J. & Hunter, J. (2013). The behavior of the lithosphere on seismic
  to geologic timescales. *Annu. Rev. Earth Planet. Sci.* 41:443–468.
- Whitehead, J. A. (2009). Continent elevation (freeboard) and erosion. *JGR*.
  [PDF](https://www2.whoi.edu/staff/jwhitehead/wp-content/uploads/sites/123/2017/11/2009_Whitehead_ContinentElevation_JGR.pdf)
- Wright, N. M., Seton, M., Williams, S. E., Whittaker, J. M. & Müller, R. D. (2020).
  Sea-level fluctuations driven by changes in global ocean basin volume following
  supercontinent break-up. *Earth-Sci. Rev.* 208:103293.
  [doi:10.1016/j.earscirev.2020.103293](https://doi.org/10.1016/j.earscirev.2020.103293)
- Turcotte, D. L. & Schubert, G. *Geodynamics* (Cambridge Univ. Press). Standard source for
  flexure, half-space cooling and the McKenzie model equations (textbook; not fetched).
