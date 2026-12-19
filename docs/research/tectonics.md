# Research: plate tectonics and mantle convection for a force-driven plate model

*Research note for Terracana World Builder (SPEC §6.2). Science only, no code changes. Every
number below is followed by its source; where a figure could not be checked against a
primary source this is stated. "Derived" marks arithmetic of ours on cited inputs.*

## 1. Scope and what the sim does today

This note covers plate driving forces, plate speeds and sizes, plate reorganisations,
subduction initiation and trench motion, ridges and triple junctions, the supercontinent
(Wilson) cycle, true polar wander, plume sources, the age structure of the ocean floor, and
how to validate a plate model. The sim (`crates/worldcore/src/tectonics/sim.rs`, SPEC §6.2)
advects rigid plates on the 110 km Draft mesh in 2 Myr steps. `update_kinematics` sets each
plate's target rotation from a sum of boundary torques: slab pull (subduction cells weighted
by `0.5 + 0.5·min(age,120)/120`), ridge push, continental-collision resistance and trench
suction, with gains of 4.5, 1.5, 20 and 1 cm/yr. It divides that by a basal drag
`area + 1.5·continental area`, so keels drag about 2.5× more. It adds an Ornstein–Uhlenbeck
"mantle drive" (τ = 70 Myr, σ ≈ 2.8 cm/yr) and decaying post-rift boosts. The rotation relaxes
toward the target with an e-folding time of 8 Myr and is clamped to 0.3–11 cm/yr (× `mantleHeat`).
Global reorganisations, which redraw every plate's drive, occur on average every ~110 Myr. Each
plate also redraws its own drive every ~300 Myr. Continental plates rift after a random
incubation of 20–140 Myr, at a rate of `dt/220 × min(contArea/3 %, 4)`. Plumes are fixed in
the mantle frame: 8 by default, about half present from the start and the rest arriving
30–370 Myr in. There is no true polar wander, no explicit trench rollback or back-arc
spreading, no ridge jumps, and no seafloor age-area diagnostic.

## 2. Findings

### 2.1 Plate driving forces: magnitudes

| Force | Magnitude (per metre of boundary) | Source |
|---|---|---|
| Ridge push | 2–3 × 10¹² N/m | Parsons & Richter (1980), as quoted by [Schellart 2004](https://doi.org/10.1029/2004GL019528) |
| Total slab negative buoyancy F_B | ≈ Δρ·g·h·L = 80 kg m⁻³ × 9.8 × 100 km × 650 km ≈ **5 × 10¹³ N/m** (derived from Schellart's parameters) | [Schellart 2004](https://doi.org/10.1029/2004GL019528) |
| Net slab pull transmitted to the surface plate | 8–12 % of F_B ≈ **4–6 × 10¹² N/m** (≈ 2× ridge push) | [Schellart 2004](https://doi.org/10.1029/2004GL019528) (lab experiments) |
| Where the rest of F_B goes | ≈ 70 % drives rollback-induced mantle flow, 15–30 % bends the plate at the trench, 0–8 % is slab–mantle shear | [Schellart 2004](https://doi.org/10.1029/2004GL019528) |
| Total slab pull vs ridge push | "an order of magnitude larger" | [Forsyth & Uyeda 1975](https://doi.org/10.1111/j.1365-246X.1975.tb00631.x), via Schellart 2004 |

- **Forsyth & Uyeda (1975)** inverted present plate velocities for torque balances on each
  plate and ranked slab pull as the dominant driver, with ridge push secondary and drag
  resisting ([GJRAS 43:163–200](https://doi.org/10.1111/j.1365-246X.1975.tb00631.x)).
- **Conrad & Lithgow-Bertelloni (2002)** found the best fit to observed plate motions when
  upper-mantle slabs are *attached* to plates (direct slab pull ≈ half the total driving force)
  and lower-mantle slabs, detached and viscously supported, drive plates indirectly through
  mantle flow ("slab suction") ([Science 298:207](https://doi.org/10.1126/science.1074161)).
  Schellart notes that their implied net-pull efficiency (70–100 % of F_B for upper-mantle slabs)
  is far higher than his 8–12 %. The *partition* between direct pull and suction is still debated.
- **Subducting vs overriding plates:** subducting plates move 3–4× faster than overriding plates
  today ([van Summeren, Conrad & Lithgow-Bertelloni 2012, G³](https://kgblab.epss.ucla.edu/publication/van-ggg-13-q-0-ak-03-2012)).
- **Slab pull scales with slab age.** The negative buoyancy per unit trench length scales with
  lithosphere thickness, which grows as √age for half-space cooling. Parsons & Sclater found depth
  following √t to about 60–80 Myr and flattening after that
  ([Parsons & Sclater 1977, JGR 82:803](https://doi.org/10.1029/JB082i005p00803)). So slab pull per
  metre should grow roughly as √age and saturate around 80–100 Myr. It is not linear in age.

**Implication for us.** The force set is the right one, but the ratios matter. Net transmitted
slab pull : ridge push should be about 2:1 (Schellart) to 10:1 (total, Forsyth & Uyeda). Our
gain ratio is 3:1, which sits inside that range. Collision resistance has no clean literature
magnitude because it is a constraint, not a force. Our gain of 20 cm/yr is a stiff penalty,
which is reasonable.

### 2.2 Plate speeds and what controls them

Source: [Zahirovic, Müller, Seton & Flament 2015, "Tectonic speed limits from plate kinematic
reconstructions", EPSL 418:40–52](https://doi.org/10.1016/j.epsl.2015.02.037). This uses RMS
velocities over the last 200 Myr.

- Median RMS plate speed: **4 cm/yr**. Global RMS fluctuated between **5 and 10 cm/yr**.
  Continental RMS is typically **≈ 3 cm/yr**, with 10–20 Myr excursions.
- Fastest plates: **≈ 8.5 cm/yr RMS**, with little continent and bounded by subduction zones.
  Slowest: **2.6–2.8 cm/yr**, with large continental fractions and little or no subducting perimeter.
- Plates with **> 25 % cratonic area** have a median of **2.8 cm/yr**. Plates with any craton
  have a median of 5.8 cm/yr.
- Oceanic plates move **2–3× faster** than continental plates.
- **Speed limits:** plates with < 50 % continental area can reach **≈ 20 cm/yr** RMS (India
  reached 15–19 cm/yr in pulses at 132–124, 87–83 and 68–52 Ma). Plates with > 50 % continent
  **do not exceed ≈ 10 cm/yr**. A continental or cratonic plate above 15 cm/yr for more than
  10 Myr "should be considered as potential artefacts".
- Plates with a large subducting share of their perimeter are more than twice as fast as plates
  bounded only by ridges and transforms. This is the modern form of the Forsyth & Uyeda
  speed–trench-fraction correlation.
- Present examples (RMS): Africa 1–3 cm/yr since 50 Ma; North and South America ≈ 2 cm/yr;
  Eurasia ≈ 1.7 cm/yr; India–Eurasia convergence 5 cm/yr now, up to 19 cm/yr at 55 Ma.

**Mismatch.** We clamp every plate to ≤ 11 cm/yr regardless of continental fraction. That
forbids India-like oceanic sprints (15–20 cm/yr), yet still lets a mostly-continental plate run
at 11 cm/yr indefinitely. The literature limit depends on continental fraction.

### 2.3 Plate number and size distribution

- **Bird (2003), PB2002:** 52 plates. The cumulative number–area distribution follows a power law
  for areas **0.002–1 sr**. There are 13 "orogens" where a rigid-plate description fails
  ([G³ 4(3), 1027](https://doi.org/10.1029/2001GC000252)). Bird considered the catalogue
  incomplete for very small plates.
- **Sornette & Pisarenko (2003)** re-analysed PB2002. A single power law N(>A) ∝ A^−μ with
  **μ = 0.25 ± 0.05** is the most parsimonious fit, truncated at large areas by the finite
  sphere ([GRL 30(3):1105](https://doi.org/10.1029/2002GL015043); [arXiv](https://arxiv.org/abs/cond-mat/0202320)).
  Later work (Harrison 2016, cited in [GSA Today](https://www.geosociety.org/gsatoday/science/G358A/article.htm))
  proposed 107 further sub-plates and several size populations, so the exact form is still debated.
- **Practical reading:** a handful of large plates of about 1 sr or more (the Pacific,
  ≈ 1.0 × 10⁸ km², is ≈ 2.5 sr, derived), a middle tier of 0.05–0.5 sr, and a long tail of
  microplates. The large plates sit above the power-law range. *(The tier sizes are our reading,
  not numbers quoted from the paper.)*

**At our resolution** a Draft cell is about 9.5 × 10³ km² ≈ 2.3 × 10⁻⁴ sr. Bird's lower power-law
bound of 0.002 sr is therefore about 9 cells. Plates smaller than about 10 Draft cells cannot be
represented meaningfully, so the model should aim for roughly 15–40 plates with a μ ≈ 0.25 tail
down to ~10 cells. Our cap `alive_count ≥ 40` and the `target_plates` logic sit in that range.

### 2.4 Euler-pole changes and plate reorganisations

- **Global events:** a global-scale reorganisation at **≈ 105–100 Ma** affected all major plates
  and is recorded in fracture-zone bends
  ([Matthews, Seton & Müller 2012, EPSL](https://www.earthbyte.org/Resources/Pdf/Matthews_105-100Ma_event_EPSL2012.pdf)).
  An event at **≈ 50 Ma** dropped global mean plate speed from ≈ 6 to 4–5 cm/yr. It is linked to
  India–Eurasia collision and to subduction of the Izanagi–Pacific ridge
  ([Müller et al. 2016, Annu. Rev. Earth Planet. Sci.](https://doi.org/10.1146/annurev-earth-060115-012211)).
  The Hawaiian–Emperor bend is dated ≈ 47 Ma (Sharp & Clague 2006, as cited by
  [O'Connor et al. 2013](https://epic.awi.de/35519/1/OConnor-2013-g3-HawaiiSmtAges.pdf)).
- **Triggers** in this literature: continental collision (resistance appears suddenly), ridge
  subduction (slab pull vanishes along the ridge segment), and slab detachment. These are
  *boundary-driven*, not random.
- **Rate:** two global events in about the last 105 Myr suggests one every ~50 Myr. Smaller
  per-plate pole changes (fracture-zone bends) are more frequent. *(The frequency is derived from
  the two cited events and is a rough estimate.)*

**Mismatch.** Our reorganisations are a Poisson process (mean ~110 Myr) that redraws a random
drive, with no causal trigger. On Earth the big events follow from collisions and ridge
subduction, which our sim already detects (`Collision`, `Suture` events, `Boundary::Subduction`).

### 2.5 Subduction initiation, rollback, back-arc basins, trench migration

- **Initiation modes:** *induced* nucleation, from continued convergence after a subduction zone
  jams with buoyant crust (polarity flip or trench jump outboard), and *spontaneous* nucleation,
  from gravitational instability of old, dense oceanic lithosphere at passive margins or
  transforms ([Stern 2004, EPSL 226:275–292](https://doi.org/10.1016/j.epsl.2004.08.007)).
- **Trench migration:** Schellart, Stegman & Freeman compiled trench velocities for every
  subduction zone in 8 reference frames. Frame differences reach up to 4 cm/yr. **Fast trench
  retreat happens only within ~1500 km of a lateral slab edge. Far from edges (> 2000 km) retreat
  is always slow.** Migration is driven mainly by the slab's own negative buoyancy. Upper-mantle
  toroidal flux is about 450–570 km³/yr
  ([Earth-Sci. Rev. 88:118–144, 2008](https://doi.org/10.1016/j.earscirev.2008.01.005)).
  Consistent with this, Schellart (2004) finds about 70 % of slab buoyancy goes into
  rollback-induced flow.
- **Back-arc basins** open where the trench rolls back faster than the overriding plate follows:
  narrow slabs and slab edges, for example the Scotia, Tyrrhenian and Mariana arcs. They are
  sites of ridge jumps driven by magmatic heating
  ([Mittelstaedt, Ito & Behn 2008, EPSL](https://www.soest.hawaii.edu/GG/FACULTY/ITO/Reprints/Mittelstaedt_etal_EPLS08.pdf)).

**Mismatch.** Our trench is fixed to the plate boundary. There is no rollback, so no back-arc
extension, no arc migration and no marginal seas (Japan Sea, Philippine Sea). Subduction
initiation exists only "at old passive margins", which is the spontaneous mode. The induced mode
(jam → polarity flip or outboard jump) is the natural follow-up to our collision handling.

### 2.6 Ridges, ridge jumps, transforms, fracture zones, triple junctions

- **Half-spreading rate** has stayed at about **25.9 ± 3.3 mm/yr** for at least 150 Myr
  ([Cogné & Humler 2004, EPSL](https://doi.org/10.1016/j.epsl.2004.09.002)).
- **Ridge jumps toward hotspots:** spreading asymmetry is "frequently related to asthenospheric
  flow from mantle plumes to spreading ridges, resulting in ridge jumps towards hotspots"
  ([Müller et al. 2008, G³ 9:Q04006](https://doi.org/10.1029/2007GC001743)). About 21 hotspots
  currently interact with ridges along 15–20 % of the ridge network. Ridge jumps are most likely on
  young lithosphere and slow ridges
  ([Mittelstaedt 2008 thesis](https://www.soest.hawaii.edu/earthsciences/academics/theses/Mittelstaedt_dissertation_2008.pdf);
  [Mittelstaedt, Ito & van Hunen 2011](https://dro.dur.ac.uk/8075)). Galápagos example: repeated
  southward jumps kept the plume–ridge distance at 145–215 km since ~5 Ma.
- **Triple junctions:** of the ten geometric combinations, seven types exist today. FFF and RRF
  are always unstable and decay quickly
  ([OpenLearn, Open University](https://www.open.edu/openlearn/science-maths-technology/geology/plate-tectonics/content-section-3.9),
  after McKenzie & Morgan 1969). Four or more plates almost never meet at a point.
- **Transforms and fracture zones** follow small circles about the relative Euler pole. Their bends
  record reorganisations (Matthews et al. 2012).

**Mismatch.** Our ridges sit wherever a gap opens, so ridge orthogonality and transform offsets
emerge only at mesh scale. Fracture zones are not recorded at all, though they are cheap (see §4).
We have no ridge–plume capture.

### 2.7 Supercontinent cycle and Wilson cycle

- **Cycle concept and history:** [Nance, Murphy & Santosh 2014, Gondwana Res. 25:4–29](https://doi.org/10.1016/j.gr.2012.12.026).
- **Period:** estimates disagree. Press summaries of Mitchell et al. (2012) quote 300–500 Myr, and
  Evans et al. (2016, Geol. Soc. Spec. Publ.) give "500–700 Myr". The brief's 400–600 Myr sits
  between them and is a reasonable target. *(No single verified source for 400–600.)*
- **Introversion vs extroversion:** a supercontinent forms either by closing the *interior* oceans
  that opened at the previous breakup (introversion: Pangea, interior oceans such as Iapetus and
  the Rheic closing) or by closing the *exterior* ocean (extroversion: Pannotia). The two can be
  told apart by Sm–Nd ages of accreted ophiolites. Top-down geodynamic models predict
  extroversion, which is the "Pangea conundrum"
  ([Murphy & Nance, "Contrasting modes of supercontinent formation and the conundrum of Pangea"](https://research-portal.st-andrews.ac.uk/en/publications/contrasting-modes-of-supercontinent-formation-and-the-conundrum-o/)).
- **Orthoversion:** successive supercontinent centres (Nuna → Rodinia → Pangea) lie about 88°
  and 87° apart. The successor forms in the subduction girdle orthogonal to its predecessor's
  centroid ([Mitchell, Kilian & Evans 2012, Nature 482:208](https://doi.org/10.1038/nature10800)).
- **Mantle mode switching:** without a supercontinent, 3-D spherical convection tends to
  **degree-1**: one upwelling and one downwelling hemisphere, which gathers continents. Once a
  supercontinent exists, return flow under it gives **degree-2**: two antipodal upwellings, which
  breaks it up. Today's African and Pacific LLSVPs are read as a degree-2 legacy of Pangea
  ([Zhong, Zhang, Li & Roberts 2007, EPSL 261:551](https://doi.org/10.1016/j.epsl.2007.07.049)).
- **Tenure:** Pangea stayed assembled for roughly 100–150 Myr (late Palaeozoic assembly, Jurassic
  breakup). Breakup used old sutures (Wilson-cycle reactivation), not cratons. *(These are textbook
  dates, not taken from a paper we read here.)*

**Mismatch, relevant to the "spaghetti" problem.** Our rifting hazard is per continental plate,
starting 20–140 Myr after the plate forms, at a rate of up to `dt/220 × 4`, which is roughly one
rift per 55 Myr for a big plate. That is several times faster than a 400–600 Myr cycle with
100–150 Myr supercontinent tenure. Over 3 Gyr a continent is cut 20–50 times, and each rift
thins crust by 1.5 km/Myr along a noise-perturbed great circle. On Earth, breakup (a) happens
mainly at supercontinent stage, (b) follows old sutures and mobile belts, and (c) goes *around*
cratons, which are thick, cold and strong. Repeated rifting along new paths through interiors
is a likely contributor to shredded, stringy continents. There is also no large-scale force that
gathers continents back together (degree-1 downwelling), so fragments drift apart and keep
being cut.

### 2.8 True polar wander (TPW)

- Phanerozoic TPW rates are about **0.45–0.8°/Myr**. Cumulative TPW since the Late Carboniferous
  is nearly zero (oscillatory about an axis through the LLSVPs)
  ([Torsvik et al. 2012, Earth-Sci. Rev. 114:325–368](https://doi.org/10.1016/j.earscirev.2012.06.007)).
  Palaeozoic TPW is < 1°/Myr ([Torsvik et al. 2014, PNAS](https://www.mn.uio.no/ceed/om/aktuelt/i-media/2014/pnas-2014-torsvik-1318135111.pdf)).
  A candidate Jurassic event at about 2°/Myr ran from 160 to 145 Ma.
- TPW rates were larger in the Neoproterozoic and smaller in the Phanerozoic
  ([Fu et al. 2022, Sci. Adv.](https://www.ncbi.nlm.nih.gov/pmc/articles/PMC9565807/)).
- Zhong et al. (2007) link large TPW to supercontinent and degree-2 states.

**Relevance.** TPW rotates the *whole* solid Earth relative to the spin axis. For us it shifts
every continent's latitude together by up to tens of degrees over 100 Myr, which matters for the
deep-time climate, carbonate and evaporite latitude belts (§6.2 step 8) and for glaciations.
The sim currently has no TPW.

### 2.9 Mantle plumes, LLSVPs and plume generation zones

- **PGZ concept:** plumes rise from the edges of the two LLSVPs (African and Pacific), taken as the
  1 % slow shear-velocity contour at the core–mantle boundary
  ([Burke, Steinberger, Torsvik & Smethurst 2008, EPSL 265:49](https://doi.org/10.1016/j.epsl.2007.09.042)).
  Reconstructed LIPs and kimberlites erupted mostly above PGZs
  ([Torsvik, Burke, Steinberger, Webb & Ashwal 2010, Nature 466:352](https://doi.org/10.1038/nature09216)).
  **Caveat:** [Austermann et al. 2014 (GJI)](https://phuybers.sites.fas.harvard.edu/Doc/Austermann_GJI2014.pdf)
  argue that it is premature to treat LLSVP margins as uniquely preferred.
- **Hotspot counts:** 49 catalogued hotspots, of which only **7 "primary"** pass the criteria for a
  deep, core–mantle-boundary origin: 3 Pacific and 4 Indo-Atlantic
  ([Courtillot, Davaille, Besse & Stock 2003, EPSL 205:295](https://doi.org/10.1016/S0012-821X(02)01048-8)).
  Sleep (1990) estimated buoyancy fluxes for **37** hotspots. They range over a factor of 20:
  Hawaii is largest at 8.7 Mg/s, Iceland 1.4 Mg/s, and the global total is ≈ 50 Mg/s
  ([JGR 95:6715](https://doi.org/10.1029/JB095iB05p06715)).
- **Plumes are not fixed:** the Hawaiian plume moved south at about **40–50 km/Myr** while the
  Emperor chain formed, until ≈ 47 Ma ([O'Connor et al. 2013](https://epic.awi.de/35519/1/OConnor-2013-g3-HawaiiSmtAges.pdf)).

**Mismatch.** Our 8 plumes sit at arbitrary positions, never die, and all arrive within the first
370 Myr. On Earth, deep plumes are geographically clustered on two antipodal zones that are
themselves a legacy of supercontinent history (§2.7). Their strength varies about 20× (ours
0.5–1.5, i.e. 3×), and they drift by up to centimetres per year. (Plume statistics for
volcanism are in [volcanism.md](volcanism.md).)

### 2.10 Ocean-floor age structure and production rate

- **Parsons (1982):** the area of ocean floor per unit age is approximately
  **dA/dt = C₀ (1 − t/t_m)**, a triangular age-area distribution. Here C₀ is the production rate
  and t_m the maximum age. It is explained by consumption *uniformly distributed with age*
  ([JGR 87(B1):289–302](https://doi.org/10.1029/JB087iB01p00289)).
- **Parameters:** C₀ ≈ **3 km²/yr** and t_m ≈ **180 Myr** fit the present distribution, following the
  Müller et al. (2008) age grid
  ([Becker et al. preprint](https://www-udc.ig.utexas.edu/external/becker/preprints/bcbm08.pdf)).
  Gridded ages have errors mostly < 1 Myr ([Müller et al. 2008](https://doi.org/10.1029/2007GC001743)).
- **Mean age:** **64.2 Myr** ([Seton et al. 2020, G³, "A global data set of present-day oceanic
  crustal age and seafloor spreading parameters"](https://ui.adsabs.harvard.edu/abs/2020GGG....2109214S)).
  A perfect triangle has mean t_m/3 = 60 Myr (derived), so Earth is close to triangular, with a
  slight excess of old floor.
- **Consistency check (derived):** total ocean-crust area A = C₀ t_m / 2. With C₀ = 3 km²/yr and
  t_m = 180 Myr, A ≈ 2.7 × 10⁸ km², about 53 % of the sphere, which is close to the area of true
  oceanic crust.
- **Variability:** in mantle convection models with plates and continents, the distribution swings
  between triangular and rectangular as boundaries form and die, and production peaks at twice
  the present value ([Coltice, Rolf, Tackley & Labrosse 2012, Science 336:335](https://doi.org/10.1126/science.1219120)).
  Changes in ridge length matter at least as much as changes in spreading rate
  ([Coltice et al. 2013, EPSL](https://earthbyte.org/Newsletter/Issue2/Coltice_etal_2013_Covergence.pdf)).
  Cogné & Humler (2004) give a ridge magmatic flux of 18.1 ± 3.4 km³/yr for 0–80 Ma floor,
  possibly 15–30 % higher in the Mesozoic.

**Relevance.** This is the single best *emergent* validation number for a plate model: if
production, spreading and subduction are balanced, the age histogram should come out near
triangular with a mean of 55–70 Myr and a maximum of 180–200 Myr. Our rule "oceanic crust
older than 180 Myr is preferentially subducted" *forces* the maximum age. The mean and shape are
not checked.

### 2.11 Validating a plate model (GPlates-style kinematic checks)

These are the checks the reconstruction community applies (Zahirovic et al. 2015; Müller et al.
2008/2016; Matthews et al. 2012). Each can be computed from our `history` frames:

1. **RMS plate speed** by plate and globally: median ≈ 4 cm/yr, global 5–10 cm/yr, continental
   ≈ 3 cm/yr. No continent-dominated plate above 10 cm/yr, and no plate above 15 cm/yr for
   more than 10 Myr unless it is oceanic and slab-bounded.
2. **Speed vs subducting perimeter fraction:** a positive correlation, with slab-bounded plates
   more than 2× faster.
3. **Speed vs continental or cratonic fraction:** a negative correlation. Plates with > 25 % craton
   should have a median of about 2.8 cm/yr.
4. **Seafloor age histogram:** near-triangular, mean 55–70 Myr, maximum 180–200 Myr.
5. **Seafloor production** ≈ 3 km²/yr, with excursions up to about 2× (Coltice 2012).
6. **Plate size distribution:** N(>A) ∝ A^−0.25 over 0.002–1 sr, with about 15–50 plates.
7. **Reorganisation cadence:** 1 per ~50–100 Myr, each tied to a collision or ridge subduction.
8. **Supercontinent cadence:** an assembled-fraction time series (largest continent / total
   continental area) peaking every ~400–600 Myr.
9. **Boundary closure:** plate polygons tile the sphere with no gaps, and triple junctions are not
   FFF and do not persist as RRF.

## 3. Gaps in our sim (summary)

1. **Rifting cadence and paths:** continental plates rift every ~50–100 Myr along new great-circle
   paths through their interiors. Earth rifts mainly at supercontinent stage, along old sutures,
   and around cratons. This is likely a large contributor to the >1 Gyr "spaghetti" problem.
2. **No continent-gathering mantle mode:** nothing pulls dispersed continents back together
   (degree-1), so there is no supercontinent cycle beyond what the random drive does by chance.
3. **Speed clamp:** 11 cm/yr for all plates. It should be about 20 cm/yr for oceanic,
   slab-bounded plates and about 10 cm/yr for plates with > 50 % continent.
4. **Slab pull vs age:** linear to 120 Myr. It should grow roughly as √age, saturating near
   80–100 Myr.
5. **Reorganisations:** random Poisson. On Earth they are triggered by collisions and ridge
   subduction.
6. **No trench rollback or back-arc basins.** No induced subduction initiation (polarity flip after
   a jam).
7. **Plumes:** randomly placed, immortal, all arriving early, fixed. Earth's deep plumes come from two
   antipodal PGZ rings, vary about 20× in flux and drift.
8. **No true polar wander.**
9. **No seafloor age-area diagnostic or production-rate check.** The 180 Myr rule forces t_m.
10. **No ridge–plume capture or ridge jumps.** Fracture zones are not recorded.

## 4. Candidate features

### T1. Craton-aware, suture-following, cycle-gated rifting
- **What:** (a) carry a per-parcel `craton` strength, high in old, thick, never-rifted cores, and
  a `suture_age` from collisions. (b) Route rift paths by least cost through weak zones: sutures,
  orogens, old rifts, thin crust. Make crossing cratonic cells very costly, so rifts wrap around
  cratons. (c) Gate the continental rifting hazard on *assembly*: rate ∝ how large the plate's
  continent is relative to total continental area, and how long it has been assembled. A small
  continent should rarely rift again. (d) Make rift thinning of cratons negligible.
- **Basis:** Wilson-cycle reactivation and supercontinent breakup (Nance et al. 2014; Murphy &
  Nance). Cratonic keels limit plate speed (Zahirovic et al. 2015), which is evidence of their
  mechanical strength.
- **Improves:** realism and reliability. It directly attacks continental shredding over more than
  1 Gyr. Continents keep compact cores while margins accrete and break.
- **Resolution:** Draft history mesh. Rift path search is already a noise-weighted great circle,
  so this replaces the weight field with a cost field. Shortest path (Dijkstra on about 40 k
  cells) only at rift events.
- **Cost:** one extra f32 or u8 per parcel, advected. Dijkstra about 1 ms per rift event, at a
  few hundred events per history. Negligible.
- **Determinism:** Dijkstra with deterministic tie-break (cell index). The hazard uses existing
  counter-hash keys.
- **Validation:** number of continental rifts per Gyr (target about 2–4 supercontinent breakups,
  each with a handful of arms). Fraction of cratonic area surviving 3 Gyr (> 80 %). The
  compactness metric (area / perimeter²) of continents at 1, 2 and 3 Gyr should not trend down.
- **Priority / effort:** **P1 / M**

### T2. Degree-1/degree-2 mantle convection mode (supercontinent cycle driver)
- **What:** replace the plate-independent OU "mantle drive" with a slowly evolving low-degree
  mantle flow field (spherical harmonics ℓ = 1–2). While continents are dispersed, a degree-1
  downwelling pole attracts continents. When the largest continent exceeds about 60–70 % of
  continental area and has been assembled for about 100–150 Myr, switch to degree-2, with an
  upwelling under the supercontinent and the downwelling ring around it. The successor
  assembles about 90° away (orthoversion). Each plate's drive = the basal traction of this field,
  integrated over the plate.
- **Basis:** Zhong et al. 2007 (EPSL); Mitchell et al. 2012 (Nature); Murphy & Nance
  (introversion/extroversion); Torsvik et al. 2010 / Burke et al. 2008 (LLSVP as degree-2 legacy).
- **Improves:** realism and consistency. It gives an emergent supercontinent cycle every
  ~400–600 Myr instead of random dispersal. Continents re-gather, which counters drift-and-shred.
  It also supplies plume generation zones (T6) and thermal blanketing in one consistent field.
- **Resolution:** Draft history. Evaluating an ℓ ≤ 2 field is 9 coefficients per cell.
- **Cost:** about 40 k × 9 multiply-adds per step, under 0.1 ms. Negligible.
- **Determinism:** coefficients evolve by a deterministic ODE with hash-noise. Mode switches use
  thresholds on integrated areas (fixed-order sums).
- **Validation:** time series of the largest-continent fraction. Peaks (≥ 0.75) should recur every
  400–600 Myr in 3 Gyr runs. The angle between successive supercontinent centroids should be about
  90° ± 20°.
- **Priority / effort:** **P1 / M**

### T3. Continental-fraction speed limits and √age slab pull
- **What:** replace the uniform `vmax = 11 cm/yr` with `vmax = 20 − 10·smoothstep(0.25, 0.5, cf)`
  cm/yr (× mantleHeat). Change the slab weight to `sqrt(min(age, 90)/90)`. Optionally weight slab
  pull by subducting *perimeter fraction* to reproduce the Forsyth–Uyeda correlation.
- **Basis:** Zahirovic et al. 2015 (speed limits, cratonic fraction); Parsons & Sclater 1977
  (√t thickening, flattening at 60–80 Myr); Forsyth & Uyeda 1975.
- **Improves:** realism. India-like sprints become possible, and continental plates no longer
  race at the cap.
- **Resolution:** Draft history (kinematics only).
- **Cost:** negligible.
- **Determinism:** pure arithmetic. Note that `sqrt` is already libm-safe.
- **Validation:** RMS speeds (§2.11 items 1–3). Median about 4 cm/yr, continental about 3 cm/yr,
  no cf > 0.5 plate above 10 cm/yr.
- **Priority / effort:** **P1 / S**

### T4. Seafloor age-area and production diagnostics (and remove the 180 Myr crutch)
- **What:** each history frame, compute the ocean-floor age histogram, its mean and maximum, and
  production (new ocean area per Myr). Report them in a dev-only "plate model health" panel and
  in regression tests. Then try letting slab pull and subduction initiation at old margins
  produce t_m ≈ 180–200 Myr *emergently*, keeping the 180 Myr rule only as a fallback.
- **Basis:** Parsons 1982; Seton et al. 2020 (mean 64.2 Myr); Becker et al. / Müller et al. 2008
  (C₀ ≈ 3 km²/yr, t_m ≈ 180 Myr); Coltice et al. 2012 (variability up to 2×).
- **Improves:** reliability and consistency. It gives an objective, Earth-calibrated health metric
  for any kinematics change, including the spaghetti fixes.
- **Resolution:** Draft history.
- **Cost:** a histogram over about 40 k cells per step, about 0.05 ms.
- **Determinism:** integer bins, fixed-order sums.
- **Validation:** mean age 55–70 Myr; maximum 180–200 Myr; production 2–6 km²/yr (Earth-scaled
  by radius² for other planet sizes); triangle fit R² > 0.8.
- **Priority / effort:** **P1 / S**

### T5. Triggered reorganisations
- **What:** fire a plate reorganisation when (a) a continental collision sutures, removing the
  slab, (b) a ridge reaches a trench (ridge subduction: mark the boundary, kill slab pull along it,
  and open a slab window), or (c) a slab detaches after collision. Only the plates within a
  neighbourhood re-equilibrate their poles. Keep a much rarer random global event.
- **Basis:** Matthews et al. 2012 (105–100 Ma event); Müller et al. 2016 (50 Ma: India collision,
  Izanagi ridge subduction); fracture-zone bends.
- **Improves:** realism and consistency. Pole changes have causes the user can read in the
  chronicle ("the Izanagi ridge was consumed; plates swung").
- **Resolution:** Draft history. Detection uses existing boundary classes.
- **Cost:** negligible.
- **Determinism:** event detection from state. Ordering by plate index.
- **Validation:** reorganisation count 1 per 50–100 Myr; more than 70 % of them within 10 Myr of a
  collision or ridge-subduction event.
- **Priority / effort:** **P2 / S**

### T6. Plume generation zones, plume lifecycles and drifting plumes
- **What:** draw plume sites near the edges of two antipodal LLSVP "piles", derived from T2's
  degree-2 field (or fixed at seed time if T2 is not done). Draw buoyancy flux from a broad
  distribution spanning about 20× (log-uniform 0.3–6 relative units). Give plumes finite lives
  (100–300 Myr) and keep births occurring throughout the run, not only in the first 370 Myr. Add
  slow plume drift (≤ 1–5 cm/yr in the mantle frame).
- **Basis:** Burke et al. 2008; Torsvik et al. 2010 (LIPs and kimberlites above PGZs; contested by
  Austermann et al. 2014); Courtillot et al. 2003 (7 primary of 49); Sleep 1990 (20× flux range,
  37 hotspots); O'Connor et al. 2013 (Hawaiian plume drift 40–50 km/Myr).
- **Improves:** realism. Clustered LIPs and hotspot tracks, bent chains (Hawaii–Emperor), LIPs
  spread through long histories. Pairs with volcanism feature V1.
- **Resolution:** Draft history. Plume positions are Vec3s, so nothing per cell is added.
- **Cost:** negligible.
- **Determinism:** schedule is a pure function of `dyn_seed` (as now).
- **Validation:** active deep plumes about 7–15 at any time (scaled by `mantleHeat`); more than
  60 % of plume heads within about 20° of a PGZ ring; track bends exist.
- **Priority / effort:** **P2 / S–M**

### T7. Trench rollback and back-arc basins
- **What:** give each subduction segment a trench-normal retreat velocity that depends on slab age
  (older floor retreats faster) and on distance to the nearest slab edge: fast within about
  1500 km of an edge, slow beyond 2000 km. When retreat exceeds the overriding plate's motion,
  open a back-arc rift behind the arc. This is a continental rift on continental crust, or new
  oceanic crust when sustained. The arc migrates with the trench. A sliver can detach as a
  microplate, as with Japan.
- **Basis:** Schellart, Stegman & Freeman 2008 (trench migration; slab-edge control); Schellart
  2004 (about 70 % of slab buoyancy drives rollback flow); Mittelstaedt et al. 2008 (back-arc
  ridge jumps).
- **Improves:** realism. Marginal seas, island-arc festoons and arc migration are signature Earth
  features that are currently missing.
- **Resolution:** Draft history. Rollback of 1–5 cm/yr is 1–2 Draft cells per 10 Myr, which is
  resolvable as a boundary that shifts over time.
- **Cost:** low. It reuses the rift machinery.
- **Determinism:** state-driven. Segment ordering by cell index.
- **Validation:** fraction of subduction length with active back-arc extension, roughly 10–30 %
  (Earth estimate is ours, not from a source); back-arc basins concentrate near slab edges.
- **Priority / effort:** **P2 / M–L**

### T8. True polar wander
- **What:** each step, rotate the whole lithosphere-plus-mantle frame (plates *and* plumes and the
  mantle field) about an equatorial axis. Drive it from the moment of inertia of the mass anomalies
  (supercontinent swell plus subducted slab belts, or simply T2's degree-2 field). Rate 0.45–0.8°/Myr,
  with rare episodes near 2°/Myr. Equivalently, track a "spin pole" vector that wanders, and convert
  latitudes for climate and strata.
- **Basis:** Torsvik et al. 2012 (rates; near-zero net TPW since the Carboniferous; oscillation
  axis through the LLSVPs); Fu et al. 2022; Zhong et al. 2007.
- **Improves:** realism. Continents sweep latitude together, which shifts carbonate, evaporite
  and glaciation belts in deep time (strata, carbon cycle) and adds variety.
- **Resolution:** Draft history. A single rotation per step.
- **Cost:** negligible, but every latitude-dependent rule must read "palaeolatitude" from the
  rotated pole.
- **Determinism:** pure.
- **Validation:** cumulative TPW over 300 Myr of tens of degrees, oscillatory; RMS rate
  0.4–0.9°/Myr.
- **Priority / effort:** **P3 / S**

### T9. Fracture zones, ridge segmentation and plume–ridge capture
- **What:** (a) record `fz` (fracture zone) marks on new oceanic crust where transform offsets
  exist, and bake them into Phase F bathymetry as linear scarps along flow lines. They record
  reorganisations as bends. (b) Ridge jumps: when a plume lies within about 200–300 km of a ridge
  on young, slow-spreading crust, jump the ridge toward the plume, reassigning a strip of crust.
- **Basis:** Müller et al. 2008 (asymmetry and ridge jumps toward hotspots); Mittelstaedt et al.
  2008, 2011 (about 21 hotspots on 15–20 % of ridges; Galápagos 145–215 km); Matthews et al. 2012
  (fracture-zone bends).
- **Improves:** realism of ocean floors (Standard and detail bathymetry). Iceland-style ridge-centred
  hotspots emerge.
- **Resolution:** the ridge-jump logic belongs in Draft history. Fracture-zone scarps are a Phase F
  terrain effect at the 55 km and detail scales.
- **Cost:** low.
- **Determinism:** state-driven.
- **Validation:** share of hotspots within 500 km of a ridge, about 20–40 % (Earth about 21 of ~49);
  fracture-zone spacing 50–500 km (typical observed range; no source verified here).
- **Priority / effort:** **P3 / M**

### T10. Induced subduction initiation (polarity flip / outboard jump after a jam)
- **What:** when a buoyant block (continent, plateau or arc) jams a trench and convergence continues,
  start a new subduction zone either on the far side of the block (polarity flip) or outboard
  (trench jump), instead of letting collision stall indefinitely.
- **Basis:** Stern 2004 (induced vs spontaneous nucleation).
- **Improves:** realism and consistency. It keeps plate speeds and slab pull alive after
  collisions, and lets accreted terranes grow continents outward, which keeps them compact.
- **Resolution:** Draft history.
- **Cost:** negligible.
- **Determinism:** state-driven.
- **Validation:** after a collision, convergence on the plate recovers within about 10–30 Myr;
  global trench length stays roughly stable (Earth active subduction length is several × 10⁴ km).
- **Priority / effort:** **P2 / S–M**

## 5. References (verified in this session)

- Austermann J. et al. (2014) Quantifying the forcing of near-surface processes by the deep mantle… *GJI*. [PDF](https://phuybers.sites.fas.harvard.edu/Doc/Austermann_GJI2014.pdf)
- Bird P. (2003) An updated digital model of plate boundaries. *G³* 4(3), 1027. [doi:10.1029/2001GC000252](https://doi.org/10.1029/2001GC000252)
- Burke K., Steinberger B., Torsvik T.H., Smethurst M.A. (2008) Plume generation zones at the margins of large low shear velocity provinces on the core–mantle boundary. *EPSL* 265:49–60. [doi:10.1016/j.epsl.2007.09.042](https://doi.org/10.1016/j.epsl.2007.09.042)
- Cogné J.-P., Humler E. (2004) Temporal variation of oceanic spreading and crustal production rates during the last 180 My. *EPSL*. [doi:10.1016/j.epsl.2004.09.002](https://doi.org/10.1016/j.epsl.2004.09.002)
- Coltice N., Rolf T., Tackley P.J., Labrosse S. (2012) Dynamic causes of the relation between area and age of the ocean floor. *Science* 336:335–338. [doi:10.1126/science.1219120](https://doi.org/10.1126/science.1219120)
- Coltice N. et al. (2013) Convergence of tectonic reconstructions and mantle convection models for significant fluctuations in seafloor spreading. *EPSL*. [PDF](https://earthbyte.org/Newsletter/Issue2/Coltice_etal_2013_Covergence.pdf)
- Conrad C.P., Lithgow-Bertelloni C. (2002) How mantle slabs drive plate tectonics. *Science* 298:207–209. [doi:10.1126/science.1074161](https://doi.org/10.1126/science.1074161)
- Courtillot V., Davaille A., Besse J., Stock J. (2003) Three distinct types of hotspots in the Earth's mantle. *EPSL* 205:295–308. [doi:10.1016/S0012-821X(02)01048-8](https://doi.org/10.1016/S0012-821X(02)01048-8)
- Forsyth D., Uyeda S. (1975) On the relative importance of the driving forces of plate motion. *Geophys. J. R. Astron. Soc.* 43:163–200. [doi:10.1111/j.1365-246X.1975.tb00631.x](https://doi.org/10.1111/j.1365-246X.1975.tb00631.x)
- Fu H. et al. (2022) Secular change of true polar wander over the past billion years. *Science Advances*. [PMC9565807](https://www.ncbi.nlm.nih.gov/pmc/articles/PMC9565807/)
- Matthews K.J., Seton M., Müller R.D. (2012) A global-scale plate reorganization event at 105–100 Ma. *EPSL*. [PDF](https://www.earthbyte.org/Resources/Pdf/Matthews_105-100Ma_event_EPSL2012.pdf)
- Mitchell R.N., Kilian T.M., Evans D.A.D. (2012) Supercontinent cycles and the calculation of absolute palaeolongitude in deep time. *Nature* 482:208–211. [doi:10.1038/nature10800](https://doi.org/10.1038/nature10800)
- Mittelstaedt E., Ito G., Behn M. (2008) Mid-ocean ridge jumps associated with hotspot magmatism. *EPSL*. [PDF](https://www.soest.hawaii.edu/GG/FACULTY/ITO/Reprints/Mittelstaedt_etal_EPLS08.pdf); Mittelstaedt, Ito, van Hunen (2011) [record](https://dro.dur.ac.uk/8075)
- Müller R.D., Sdrolias M., Gaina C., Roest W.R. (2008) Age, spreading rates, and spreading asymmetry of the world's ocean crust. *G³* 9:Q04006. [doi:10.1029/2007GC001743](https://doi.org/10.1029/2007GC001743)
- Müller R.D. et al. (2016) Ocean basin evolution and global-scale plate reorganization events since Pangea breakup. *Annu. Rev. Earth Planet. Sci.* [doi:10.1146/annurev-earth-060115-012211](https://doi.org/10.1146/annurev-earth-060115-012211)
- Murphy J.B., Nance R.D. Contrasting modes of supercontinent formation and the conundrum of Pangea. [St Andrews record](https://research-portal.st-andrews.ac.uk/en/publications/contrasting-modes-of-supercontinent-formation-and-the-conundrum-o/)
- Nance R.D., Murphy J.B., Santosh M. (2014) The supercontinent cycle: a retrospective essay. *Gondwana Research* 25:4–29. [doi:10.1016/j.gr.2012.12.026](https://doi.org/10.1016/j.gr.2012.12.026)
- O'Connor J.M. et al. (2013) Constraints on past plate and mantle motion from new ages for the Hawaiian-Emperor Seamount Chain. *G³*. [PDF](https://epic.awi.de/35519/1/OConnor-2013-g3-HawaiiSmtAges.pdf)
- Parsons B. (1982) Causes and consequences of the relation between area and age of the ocean floor. *JGR* 87(B1):289–302. [doi:10.1029/JB087iB01p00289](https://doi.org/10.1029/JB087iB01p00289)
- Parsons B., Sclater J.G. (1977) An analysis of the variation of ocean floor bathymetry and heat flow with age. *JGR* 82:803–827. [doi:10.1029/JB082i005p00803](https://doi.org/10.1029/JB082i005p00803)
- Schellart W.P. (2004) Quantifying the net slab pull force as a driving mechanism for plate tectonics. *GRL* 31:L07611. [doi:10.1029/2004GL019528](https://doi.org/10.1029/2004GL019528)
- Schellart W.P., Stegman D.R., Freeman J. (2008) Global trench migration velocities and slab migration induced upper mantle volume fluxes. *Earth-Sci. Rev.* 88:118–144. [doi:10.1016/j.earscirev.2008.01.005](https://doi.org/10.1016/j.earscirev.2008.01.005)
- Seton M. et al. (2020) A global data set of present-day oceanic crustal age and seafloor spreading parameters. *G³*. [ADS](https://ui.adsabs.harvard.edu/abs/2020GGG....2109214S)
- Sleep N.H. (1990) Hotspots and mantle plumes: some phenomenology. *JGR* 95:6715–6736. [doi:10.1029/JB095iB05p06715](https://doi.org/10.1029/JB095iB05p06715)
- Sornette D., Pisarenko V. (2003) Fractal plate tectonics. *GRL* 30(3):1105. [doi:10.1029/2002GL015043](https://doi.org/10.1029/2002GL015043)
- Stern R.J. (2004) Subduction initiation: spontaneous and induced. *EPSL* 226:275–292. [doi:10.1016/j.epsl.2004.08.007](https://doi.org/10.1016/j.epsl.2004.08.007)
- Torsvik T.H. et al. (2010) Diamonds sampled by plumes from the core–mantle boundary. *Nature* 466:352–355. [doi:10.1038/nature09216](https://doi.org/10.1038/nature09216)
- Torsvik T.H. et al. (2012) Phanerozoic polar wander, palaeogeography and dynamics. *Earth-Sci. Rev.* 114:325–368. [doi:10.1016/j.earscirev.2012.06.007](https://doi.org/10.1016/j.earscirev.2012.06.007)
- van Summeren J., Conrad C.P., Lithgow-Bertelloni C. (2012) The importance of slab pull and a global asthenosphere to plate motions. *G³* 13:Q0AK03. [record](https://kgblab.epss.ucla.edu/publication/van-ggg-13-q-0-ak-03-2012)
- Zahirovic S., Müller R.D., Seton M., Flament N. (2015) Tectonic speed limits from plate kinematic reconstructions. *EPSL* 418:40–52. [doi:10.1016/j.epsl.2015.02.037](https://doi.org/10.1016/j.epsl.2015.02.037)
- Zhong S., Zhang N., Li Z.-X., Roberts J.H. (2007) Supercontinent cycles, true polar wander, and very long-wavelength mantle convection. *EPSL* 261:551–564. [doi:10.1016/j.epsl.2007.07.049](https://doi.org/10.1016/j.epsl.2007.07.049)

*Caveats on DOIs.* DOIs for Forsyth & Uyeda, Conrad & Lithgow-Bertelloni, Bird, Sornette &
Pisarenko (confirmed via zendy record 10.1029/2002gl015043), Stern, Parsons, Coltice, Cogné &
Humler, Müller 2008, Schellart 2004, Zahirovic, Mitchell, Zhong and Torsvik 2010 were seen in
search results or PDFs. The DOIs for Nance 2014, Müller 2016, Schellart 2008, Burke 2008,
Courtillot 2003, Sleep 1990, Torsvik 2012 and Parsons & Sclater 1977 come from standard
bibliographic knowledge and should be spot-checked before they are quoted elsewhere. The papers
themselves were confirmed.
