# Research: volcanism statistics for the plate history

*Research note for Terracana World Builder (SPEC §6.2 step 6, `tectonics::volcanism`,
`landforms::magma`). Science only, no code changes. "Derived" marks arithmetic of ours on
cited inputs or on constants read from the code. Unverified figures are flagged.*

## 1. Scope and what the sim does today

This note covers global magma budgets by setting, arc geometry and spacing, plume tails and
heads, large igneous provinces (LIPs), oceanic plateaus, caldera and supereruption statistics,
hotspot track rates, seamounts and guyots, and volcanic CO₂.

The sim (`crates/worldcore/src/tectonics/volcanism.rs`, `sim.rs` ≈ l. 670–686,
`landforms/magma.rs`) works as follows:
- **Arcs:** erupt `ARC_RATE = 14 m/Myr` (cell mean at 5 cm/yr convergence), scaled by
  `min(rate/5, 2)` and switched off below about 1–4 cm/yr. The front sits at fixed hop distances
  behind the trench. On continental crust the weights are 0, 0, 1.0, 0.6, 0.1 for hops 0–4, and
  zero under a flat slab. On oceanic crust they are 0, 0.3, 0.7, 0.2, 0.
- **Plume tails:** 8 default plumes, fixed in the mantle frame. The tail erupts
  `800 m/Myr × strength (0.5–1.5)` at the axis with a `(1 − r²/R²)²` bell, R = 160 km. Through
  continental lithosphere only 12–25 % erupts, and that share is silicic. Oceanic lithosphere is
  also underplated by 1 km/Myr up to 10 km.
- **Plume heads:** about 55 % of plumes predate the run. The rest arrive at 30–370 Myr. On
  arrival a head erupts `520 m/Myr` for 4 Myr with bell radius 1000 km, and thickens oceanic
  crust by 2.5 km/Myr (cap 32 km).
- **Rifts:** 8 m/Myr.
- **Piles:** capped at 7 km, flexurally supported, subside with the sea floor (guyots), and
  mature into crust on continents.
- **Calderas:** detected in Phase F where the silicic supply per ~1 Myr cycle within a 40 km
  catchment exceeds 100 km³, or a basaltic shield's exceeds 400 km³. Radius is
  `9 km × (V/100 km³)^(1/3)`, 2–40 km. Calderas of a system stand **≥ 350 km apart**.
- **Mid-ocean ridges:** make all oceanic crust and are not tracked as piles.
- **Carbon cycle (optional):** outgassing ∝ ridge length and arc activity.

## 2. Findings

### 2.1 Global magma budgets

- **Crisp (1984)** compiled about 100 long-term rates. Averaged over the last 180 Myr, Earth's
  total magma emplacement plus eruption is **≈ 26–34 km³/yr**, and **ocean ridges supply ≈ 75 %**.
  Intracontinental magmatism is **< 5 %**, and more than 95 % of that is flood and plains basalts.
  Peak output in the most active regions is **≈ 0.1 km³/yr**. Oceanic settings outpace
  continental ones ([JVGR 20:177–211](https://doi.org/10.1016/0377-0273(84)90039-8)).
  *The often-quoted per-setting split (ridges ~21, arcs ~2.5–8, intraplate ~2 km³/yr) is commonly
  attributed to Crisp 1984, but I could not see the paper's table to verify it. Treat it as
  unverified.*
- **Ridges:** magmatic flux at young (0–80 Ma) ridges is **18.1 ± 3.4 km³/yr**, possibly 15–30 %
  higher in the Mesozoic ([Cogné & Humler 2004, EPSL](https://doi.org/10.1016/j.epsl.2004.09.002)).
  This agrees with 75 % of Crisp's total.
- **Arcs:** Scholl & von Huene (2009) estimate modern arc magmatic addition at intra-oceanic arcs
  and continental margins at **≈ 1.5 AU** (1 AU = 1 km³/yr of solid rock), and the long-term
  average at **≈ 2.7 AU**. Recycling at the trench is about 60 km³/Myr per km of margin
  ([USGS record](https://pubs.usgs.gov/publication/70036630)). An earlier abstract by the same
  authors argued for at least about 5 AU, ≈ 125 km³/Myr per km of arc
  ([GSA 2006](https://gsa.confex.com/gsa/2006AM/webprogram/Paper110054.html)). A recent
  gravity-based study gives arc crustal growth of **28–60 km³/km/Myr** for Western Pacific arcs and
  **12–25 km³/km/Myr** for other oceanic arcs
  ([Frontiers in Earth Science 2023](https://www.frontiersin.org/journals/earth-science/articles/10.3389/feart.2023.1107833/pdf)).
- **Intrusive : extrusive (I:E):** **median ≈ 5:1**, with 2–3:1 the most common value. Ridges are
  at least 5:1, and ratios above 10:1 are uncommon
  ([White, Crisp & Spera 2006, G³ 7:Q03010](https://doi.org/10.1029/2005GC001002)).
- **Per-volcano eruption rates (Qe), White et al. 2006 (170 systems):**
  - Oceanic settings (arcs, hotspots, ridges) average **2.8 × 10⁻² km³/yr**. Continental settings
    average **4.4 × 10⁻³ km³/yr**.
  - Flood basalts average **0.9 ± 0.2 km³/yr**, about two orders of magnitude above everything else.
  - By composition: basalt 2.6 × 10⁻², andesite 2.3 × 10⁻³, rhyolite 4.0 × 10⁻³ km³/yr.
  - Range 10⁻⁵–1 km³/yr. Most systems exceed 10⁻³ km³/yr, the thermal threshold for keeping a
    conduit open. The suggested mantle upwelling ceiling is about 1 km³/yr.

### 2.2 Arc geometry: slab depth, arc–trench distance, spacing

- **Slab depth below the volcanic front:** 839 volcanic centres along 33,000 km of arcs. Slab-top
  depth H ranges **72–173 km**, averaged per 500 km segment, with a **global mean ≈ 105 km**, or
  about 20 km more after correcting for hypocentre error. H correlates mainly with **slab dip**
  (r = 0.54), poorly with other parameters. Some arcs jump in position with no change in slab
  geometry, which points to upper-plate control
  ([Syracuse & Abers 2006, G³ 7:Q05017](https://doi.org/10.1029/2005GC001045)).
  England et al. (2004) give 65–130 km.
- **Arc–trench distance (derived):** horizontal distance ≈ H / tan(mean dip). H = 105 km with dips
  of 20–50° gives about **125–290 km**. Steep slabs, typically old and dense, give narrow gaps.
  Shallow slabs give wide gaps, up to flat-slab arc shutdown.
- **Volcano spacing:** across 16 margins and 479 volcanic systems, spacing follows a **Gamma
  distribution with no characteristic spacing**. It is statistically like random points in the
  same geometry ([de Bremond d'Ars, Jaupart & Sparks 1995, JGR](https://doi.org/10.1029/95JB01239)).
  Regional examples are about 50 km along the Alaska Peninsula and about 70 km west of Cook Inlet
  ([Alaska Science Forum](https://www.gi.alaska.edu/alaska-science-forum/volcano-spacing), a
  popular source). Spacing also varies with the age of the subducting plate
  ([SW Japan study, Sci. Rep. 2020](https://www.ncbi.nlm.nih.gov/pmc/articles/PMC7490715/)).

### 2.3 Plumes: tails, heads, tracks

- **Hawaiian supply:** Island of Hawaii **0.21 km³/yr** (revised up from 0.1). Hawaiian Islands
  0–6 Ma **0.095 km³/yr**. Hawaiian Ridge 0–45 Ma **0.017 km³/yr**. Emperor Seamounts 45–80 Ma
  **0.010 km³/yr** ([Robinson & Eakins 2006, JVGR](https://pubs.usgs.gov/publication/70030338)).
  Supply to Kīlauea is about 0.1 km³/yr (USGS PP1801). The flux of the strongest plume therefore
  varies about 20× over 80 Myr.
- **Buoyancy flux:** 37 hotspots span about **20×**: Hawaii 8.7 Mg/s, Iceland 1.4 Mg/s, Cape Verde
  similar to Iceland. The global total is about **50 Mg/s**, so Hawaii alone is about 17 %
  ([Sleep 1990, JGR 95:6715](https://doi.org/10.1029/JB095iB05p06715)). King (2014) re-analysed
  54 hotspots and found Pacific fluxes generally larger.
- **Counts:** 49 catalogued hotspots, of which 7 are "primary" (deep, from the core–mantle
  boundary) ([Courtillot et al. 2003, EPSL 205:295](https://doi.org/10.1016/S0012-821X(02)01048-8)).
- **Plume heads:** starting plumes from the core–mantle boundary reach the upper mantle with heads
  **≈ 800–1200 km in diameter**, about 1000 km nominal. They **flatten to ≈ 2000 km** beneath the
  lithosphere, matching the **2000–2500 km** extent of flood-volcanism uplift. Heads that start at
  the 660 km discontinuity reach only about 300 km
  ([Griffiths & Campbell 1990, EPSL 99:66–78](https://doi.org/10.1016/0012-821X(90)90071-5)).
  Companion paper: [Campbell & Griffiths 1990, EPSL 99:79–93](https://doi.org/10.1016/0012-821X(90)90072-6).
- **Track rates and plume drift:** plate motion over the plume sets the age progression. The
  Hawaiian plume itself drifted south at **40–50 km/Myr** until the bend at ≈ 47 Ma. Age
  progression was much faster after about 15–27 Ma
  ([O'Connor et al. 2013](https://epic.awi.de/35519/1/OConnor-2013-g3-HawaiiSmtAges.pdf)).
  The bend formed over about 8 Myr, not instantly (Sharp & Clague 2006, as reported).

### 2.4 Large igneous provinces and oceanic plateaus

- **Definition:** a LIP covers **> 0.1 Mkm²**, has igneous volume **> 0.1 Mkm³**, and lasts up to
  about 50 Myr. It is emplaced mostly in short pulses of **1–5 Myr carrying more than 75 % of the
  volume** ([Bryan & Ernst 2008, Earth-Sci. Rev. 86:175–202](https://doi.org/10.1016/j.earscirev.2007.08.008)).
  Volumes are commonly 10⁵ to more than 10⁶ km³.
- **Frequency:** "On average, LIPs occur every 20 million years or so"
  ([Nature news 2017](https://www.nature.com/articles/543295a); a secondary source, and I could not
  trace it to Ernst's catalogue). They are unevenly spaced: most Phanerozoic LIPs formed at
  150–50 Ma ([AWI](https://www.awi.de/en/science/geosciences/geophysics/research-focus/large-igneous-provinces.html)).
  The rate appears broadly constant back to 2.8 Ga ([arXiv 2204.12475](https://www.arxiv.org/pdf/2204.12475)).
  At least four of the five big mass extinctions coincide with flood basalts
  ([Green et al. 2022, PNAS](https://ui.adsabs.harvard.edu/abs/2022PNAS..11920441G)).
- **Oceanic plateaus and volcanic margins:** in Coffin & Eldholm's compilation of LIPs younger than
  250 Ma, crust is **20–40 km** thick with a 7.0–7.6 km/s lower crust. Ontong Java's emplacement
  rate may have **exceeded the global mid-ocean-ridge output** of its time
  ([Coffin & Eldholm 1994, Rev. Geophys. 32:1–36](https://doi.org/10.1029/93RG02508)).

### 2.5 Calderas and supereruptions

- **Mason, Pyle & Oppenheimer (2004):** 47 eruptions with **> 10¹⁵ kg** of ejecta (M ≥ 8), from the
  Ordovician to the Pleistocene, of which **42 are in the last 36 Myr**. The minimum rate of M ≥ 8
  is **≈ 1.4 per Myr**, clustered in **two pulses**. Fish Canyon Tuff (La Garita) was the only
  known M9 ([Bull. Volcanol. 66:735](https://doi.org/10.1007/s00445-004-0355-9)). Rougier et al.
  (2018, EPSL) note the magnitude–frequency curve for the largest eruptions is still poorly known.
- **Clustering (qualitative):** large silicic calderas come in **flare-ups and clusters within
  single volcanic fields**. Examples are La Garita and the San Juan field, the Altiplano–Puna
  field, Taupō, and the Yellowstone–Snake River Plain track. Calderas there lie within tens of km
  of each other, not hundreds. *(Field examples are general knowledge; no spacing statistic was
  verified.)*

### 2.6 Seamounts, guyots, subsidence

- **Census:** altimetry catalogues hold almost 13,000 seamounts, since altimetry detects only those
  taller than about 1.5 km. **More than 100,000 seamounts > 1 km tall remain uncharted.** About
  **25 million taller than 100 m** is flagged as speculative
  ([Wessel, Sandwell & Kim 2010, Oceanography 23(1):24–33](https://doi.org/10.5670/oceanog.2010.60)).
  A later census gives 40,000–55,000 in its detection range (Kim & Wessel 2011).
- **Density (derived):** about 10⁵ seamounts taller than 1 km over about 3 × 10⁸ km² of ocean floor
  is **≈ 1 per 3000 km²**, roughly **one per Standard (55 km) cell** and about three per Draft cell.
- **Subsidence:** ocean-floor depth is d ≈ 2500 + 350·√t m for t ≲ 70 Myr, flattening for older
  floor ([Parsons & Sclater 1977, JGR 82:803](https://doi.org/10.1029/JB082i005p00803); the
  coefficients come via a secondary source). An island built on 10 Myr floor therefore sinks about
  **1.4 km by 50 Myr** (derived), enough to drown a wave-planed summit into a guyot.

### 2.7 Volcanic CO₂

- **Subaerial, 2005–2015:** **51.3 ± 5.7 Tg CO₂/yr** non-eruptive plus **1.8 ± 0.9 Tg/yr**
  eruptive ([Fischer et al. 2019, Sci. Rep.](https://link.springer.com/10.1038/s41598-019-41901-y)).
  That is **≈ 14 Mt C/yr** (derived). Diffuse degassing in volcanic regions adds about 64 Tg CO₂/yr
  ([Werner et al. 2019, AGU abstract](https://ui.adsabs.harvard.edu/abs/2019AGUFM.V24C..03W);
  [chapter](https://pubs.usgs.gov/publication/70261970)).
- **All volcanic, including ridges:** about 540 Mt CO₂/yr ≈ **0.15 Gt C/yr** is attributed to
  [Burton, Sawyer & Granieri 2013, RiMG 75:323](https://doi.org/10.2138/rmg.2013.75.11). This is
  secondhand; I could not see the chapter.
- **Subduction carbon budget:** reviewed in [Plank & Manning 2019, Nature 574:343](https://doi.org/10.1038/s41586-019-1643-z).
  Fischer et al. note volcanic output is smaller than subducted input, so much carbon is stored
  in the forearc and arc crust.
- **The brief's "0.2–0.3 Gt C/yr" could not be verified.** Verified figures point to roughly
  0.01–0.03 Gt C/yr subaerial and about 0.15 Gt C/yr total. Treat 0.2–0.3 as an upper bound.

## 3. Comparison with the sim, and mismatches

| Quantity | Sim (derived from constants) | Earth | Verdict |
|---|---|---|---|
| Arc extrusive per km of arc at 5 cm/yr | continental Σw = 1.7 cells × ~110 km × 14 m/Myr ≈ **2.6 km³/km/Myr**; oceanic Σw = 1.2 → **1.9** | total arc addition 45–82 km³/km/Myr (1.5–2.7 AU over the 33,000 km Syracuse–Abers arc length, derived) → extrusive at I:E 5:1 ≈ **7–14**; regional total growth 12–60 | Sim extrusive is **≈ 3–7× low**, unless the separate arc crustal thickening (§6.2 step 3) is meant to carry the intrusive part. Even then, the erupted pile is thin. Medium confidence: the AU figures and arc length are uncertain. |
| Arc front position | fixed hops: peak at hop 2 (~220 km), tail to hop 4 | H ≈ 105 km (72–173); gap ≈ H/tan(dip) ≈ 125–290 km | Fine on average. It does **not respond to slab dip or slab age**: old, steep slabs should give narrow gaps and young, shallow slabs wide ones. |
| Arc volcano spacing | not represented (a continuous front band) | Gamma-distributed, no characteristic spacing; tens of km (e.g. 50–70 km) | Sub-cell at Draft and Standard. Matters only for detail tiles and landform placement. Random (Gamma) spacing is the right model, not a regular lattice. |
| Plume tail volume flux | ∫ 0.8 km/Myr × (1 − r²/R²)² dA = 0.8 × πR²/3 ≈ **0.021 km³/yr × strength** → 0.011–0.032 extrusive, plus underplating ≈ 0.027 intrusive | Hawaii 0.010 (Emperor) → 0.017 (Ridge avg) → 0.095 (0–6 Ma) → **0.21** (now); other hotspots weaker, 20× spread in flux | Sim equals the *long-term Hawaiian average* for every plume. The strongest plume is about 7× too weak at its peak, and the weakest is not weak enough. The spread (3×) is too narrow compared with Earth's 20×. |
| Plume head footprint | bell radius 1000 km (diameter 2000 km) | flattened head ≈ 2000 km; flood-volcanism uplift 2000–2500 km | **Good match.** |
| Plume head volume and duration | 0.52 km/Myr × 4 Myr × π(1000 km)²/3 ≈ **2.2 × 10⁶ km³ × strength** (1.1–3.3 × 10⁶) erupted in 4 Myr → 0.3–0.8 km³/yr; oceanic plateaus also +10 km crust at the axis (≈ 10⁷ km³) | LIP > 10⁵ km³, commonly 10⁵ to > 10⁶; pulses 1–5 Myr with > 75 % of volume; flood-basalt Qe 0.9 ± 0.2 km³/yr; Ontong Java > global MOR rate | **Good match** in rate and duration. Volume spread is narrow (3×); Earth spans at least 10×. |
| LIP frequency | only plumes "born" in 30–370 Myr have heads: about 0.45 × 8 ≈ **3–4 LIPs per run**, all before 370 Myr | about **1 per 20 Myr** (≈ 20 per 400 Myr; ≈ 150 per 3 Gyr), clustered in time | **Major mismatch for long runs.** A 3 Gyr world has no LIP after 370 Myr. Even a 400 Myr world has about 5× too few. |
| Number of active plumes | 8 (default), immortal | 49 catalogued, 7 primary, 37 with flux estimates | 8 is about right for the *deep, primary* class. There are no secondary or shallow hotspots, and plumes never die. |
| Plume fixity | fixed in the mantle frame | Hawaiian plume drifted 40–50 km/Myr before 47 Ma | Plume drift is missing, so tracks are too straight. |
| Caldera spacing | ≥ 350 km between calderas of a "system" | clustered nested calderas tens of km apart in flare-up fields (San Juan, APVC, Taupō) | **Mismatch.** 350 km forbids caldera clusters and nested calderas. It is a fair limit on separate *systems*, but within a system a few calderas 20–80 km apart should be allowed. |
| Supereruption (M ≥ 8) rate | not tracked (calderas are only a Phase F snapshot of ~1 Myr of supply) | ≥ 1.4 per Myr globally (last 36 Myr), in two pulses | An Earth-like world should show about 1–3 caldera systems from M8-class supply within the last ~1–2 Myr. That gives a check on `SILICIC_MIN_KM3`. |
| Caldera size | radius 9 km at 100 km³; 20 km at 1000 km³; cap 40 km | Lava Creek ≈ 1000 km³ with a 45 × 85 km caldera; La Garita about 35 × 75 km for about 5000 km³ (well-known values, not verified here) | Reasonable. |
| Seamounts | only plume-track piles (8 chains) | ≈ 10⁵ taller than 1 km ≈ one per Standard cell, mostly not on hotspot chains | **Missing population.** Abyssal floors are too smooth. |
| Guyots | piles subside with ageing floor and are wave-bevelled | √t subsidence, about 1.4 km in 50 Myr | **Good**, qualitatively. |
| Ridge magma | implicit (all oceanic crust) | 18 ± 3 km³/yr ≈ 75 % of the global budget | Fine. Production rate is not diagnosed (see tectonics T4). |
| Outgassing | ∝ ridge length and arc activity | ≈ 0.15 Gt C/yr total (unverified total); LIP pulses matter for climate events | Outgassing ignores plume heads and LIPs, and the event-scale CO₂ pulses that drive hyperthermals and extinctions. |

## 4. Candidate features

### V1. Continuous plume births, lifecycles and flux spread (LIP cadence)
- **What:** generate plume births as a Poisson process through the *whole* run, at about 1 per
  20 Myr × `mantleHeat`. Optionally place them at PGZ rings (tectonics T6). Each new plume gets a
  head (LIP) and a tail with a life of 50–300 Myr that wanes. Draw strength log-uniformly over
  about 20× (0.2–4 relative), and scale head volume with strength so LIP volume spans
  10⁵–10⁷ km³. Keep about 7–15 active deep plumes at once. Allow temporal clustering by modulating
  the birth rate with the supercontinent state: more births after assembly (tectonics T2).
- **Basis:** Bryan & Ernst 2008 (definition; 1–5 Myr pulses); Nature news 2017 (≈ 20 Myr cadence,
  secondary); AWI (clustering at 150–50 Ma); Sleep 1990 (20× flux); Robinson & Eakins 2006 (one
  plume varies 20× over its life); Courtillot et al. 2003.
- **Improves:** realism and consistency. Long histories get LIPs, traps and plateaus throughout,
  feeding flood-basalt strata, landforms ("traps"), CO₂ pulses and chronicle backdrop events.
- **Resolution:** Draft history. Plume list only.
- **Cost:** about 150 plumes per 3 Gyr. Each active plume touches about 10 cells (tail) or about
  350 cells (head, 4 Myr). Negligible.
- **Determinism:** births from a counter-hash keyed by step index; plume list order by birth index.
- **Validation:** LIPs per 100 Myr ≈ 4–6. Active plumes 7–15. Head volumes span ≥ 1.5 orders of
  magnitude. Tail flux at the strongest plume ≈ 0.1–0.2 km³/yr at peak.
- **Priority / effort:** **P1 / S**

### V2. Dip-aware arc placement and rebalanced arc flux
- **What:** set the arc front distance from a slab-dip proxy. Steeper for old, dense floor and
  slow convergence; shallower for young floor and fast convergence, continuously down to the
  existing flat-slab shutdown. Distance = H / tan(dip), H = 105 ± 20 km (noise per segment), so
  the gap is about 125–290 km. Recalibrate `ARC_RATE` so extrusive output is about 5–10
  km³/km/Myr at 5 cm/yr, *or* explicitly document that the intrusive 80 % (I:E 5:1) is the arc
  crustal thickening of step 3. Check that thickening rate against 12–60 km³/km/Myr.
- **Basis:** Syracuse & Abers 2006 (H 72–173 km, mean 105, correlates with dip); Scholl & von
  Huene 2009 (1.5–2.7 AU); Frontiers 2023 (12–60 km³/km/Myr); White et al. 2006 (I:E ≈ 5:1).
- **Improves:** realism and consistency. Arc–trench gaps vary along strike. Arc volcanic piles and
  arc-derived crust grow at Earth-like rates, which matters for continental growth and keeping
  continents from shrinking over Gyr.
- **Resolution:** Draft history. Hop weights become a function of distance instead of fixed hop
  indices. Interpolation is needed because 125–290 km is only 1–3 Draft cells.
- **Cost:** negligible.
- **Determinism:** pure.
- **Validation:** arc–trench distance histogram mean about 150–250 km with spread ±50 km; global
  arc addition (sum of arc pile and arc crust growth) 1.5–3 km³/yr on an Earth-sized world.
- **Priority / effort:** **P1 / S**

### V3. Caldera clusters and flare-ups
- **What:** replace the single ≥ 350 km spacing with two scales. Systems stay ≥ 300–400 km apart.
  Within a system, allow 2–6 calderas 15–80 km apart, nested or overlapping, ordered by age
  (oldest most eroded). Allow up to about 6 when the silicic flux is a flare-up, for example
  thick crust over a flat-slab rollback or a continental plume track. Track an M ≥ 8 count per Myr
  of silicic supply as a diagnostic.
- **Basis:** Mason, Pyle & Oppenheimer 2004 (≥ 1.4 M8 per Myr, two pulses); clustered caldera
  fields (qualitative).
- **Improves:** realism. Landform count and variety rise without placing features by rule; they
  stay emergent from flux. This fits the user's 20–32 landforms per world.
- **Resolution:** Phase F Standard with detail sculpting at 4 km–250 m, where 15–80 km spacing is
  resolvable.
- **Cost:** negligible.
- **Determinism:** strongest first, ties broken by index (as now).
- **Validation:** calderas per world 2–10; nearest-neighbour distance within a system 15–80 km;
  M8-class systems in the last 2 Myr ≈ 1–4.
- **Priority / effort:** **P2 / S**

### V4. Background seamount population
- **What:** seed a procedural seamount field on oceanic crust as a function of crust age and of
  formation spreading rate. More seamounts form at fast ridges and on plume-swell floor (a
  hypothesis; I verified no source for the age and rate dependence). Height distribution falls
  off steeply, with about 10⁵ taller than 1 km per Earth-size world, about 1 per 3000 km². Each
  subsides with its floor (√t). Old ones are guyots if they once reached sea level. Generate in
  Phase F as point features (position, height, radius) from a hash, and render as cones at
  Standard and detail scale.
- **Basis:** Wessel, Sandwell & Kim 2010 (> 100,000 taller than 1 km; 25 million taller than
  100 m, speculative); Parsons & Sclater 1977 (subsidence).
- **Improves:** realism of bathymetry at Standard and detail scale. Abyssal plains get relief and
  islands get guyot fields.
- **Resolution:** Standard (about 1 per cell) plus detail.
- **Cost:** about 1.6 × 10⁵ points on an Earth-size world. Rendering is a radial kernel per point
  in O(N). Under 50 ms.
- **Determinism:** point positions from counter-hash per cell.
- **Validation:** count taller than 1 km ≈ 0.3 per 1000 km² of ocean (Earth about 10⁵ over about
  3 × 10⁸ km²); hypsometry of seamount heights follows a steep fall-off.
- **Priority / effort:** **P2 / S**

### V5. Volcanic CO₂ tied to magma flux (with LIP pulses)
- **What:** in the optional carbon cycle, replace "ridge length + arc activity" with
  CO₂ = c_ridge × ridge magma flux + c_arc × arc flux + c_plume × plume/LIP flux. LIP heads inject
  Myr-scale pulses. Calibrate so an Earth-like world outgasses about 0.1–0.15 Gt C/yr at steady
  state.
- **Basis:** Fischer et al. 2019 (subaerial ≈ 14 Mt C/yr); Burton et al. 2013 (≈ 0.15 Gt C/yr
  total, secondhand); Plank & Manning 2019; Coltice et al. 2012 (production varies up to 2×);
  Green et al. 2022 (flood basalts and extinctions).
- **Improves:** consistency. Climate swings follow the actual tectonic and volcanic state; LIP
  hothouses emerge.
- **Resolution:** Draft history (global scalars).
- **Cost:** negligible.
- **Determinism:** fixed-order sums.
- **Validation:** steady-state outgassing 0.1–0.15 Gt C/yr Earth-equivalent; LIP pulse raises
  CO₂ over 1–5 Myr.
- **Priority / effort:** **P2 / S**

### V6. Plume drift and bent tracks
- **What:** let each plume drift in the mantle frame at 0–5 cm/yr, with its direction set by the
  low-degree mantle flow (tectonics T2) or a slow random walk. Combined with reorganisations, this
  gives bends like Hawaii–Emperor's.
- **Basis:** O'Connor et al. 2013 (40–50 km/Myr southward drift before 47 Ma).
- **Improves:** realism of chain shapes.
- **Resolution:** Draft history.
- **Cost:** negligible.
- **Determinism:** pure function of time and seed.
- **Validation:** track bends; plume drift RMS 1–3 cm/yr.
- **Priority / effort:** **P3 / S**

### V7. Arc volcano placement as a Gamma process (detail scale)
- **What:** when detail tiles or landform labels need individual stratovolcanoes on an arc band,
  place them along the front by a Gamma-distributed spacing renewal process (mean about 50–70 km,
  shape fitted so it looks random), not on a lattice.
- **Basis:** de Bremond d'Ars et al. 1995 (Gamma; no characteristic spacing); Alaska examples.
- **Improves:** realism of detail views.
- **Resolution:** detail (4 km–250 m) and labels.
- **Cost:** negligible.
- **Determinism:** hash along the arc's arclength parameter.
- **Validation:** spacing coefficient of variation ≈ 0.5–1 (random-like); mean 40–80 km.
- **Priority / effort:** **P3 / S**

## 5. References (verified in this session unless flagged)

- Bryan S.E., Ernst R.E. (2008) Revised definition of Large Igneous Provinces (LIPs). *Earth-Sci. Rev.* 86:175–202. [doi:10.1016/j.earscirev.2007.08.008](https://doi.org/10.1016/j.earscirev.2007.08.008) *(DOI from bibliographic knowledge; paper confirmed)*
- Burton M.R., Sawyer G.M., Granieri D. (2013) Deep carbon emissions from volcanoes. *Rev. Mineral. Geochem.* 75:323–354. [doi:10.2138/rmg.2013.75.11](https://doi.org/10.2138/rmg.2013.75.11)
- Campbell I.H., Griffiths R.W. (1990) Implications of mantle plume structure for the evolution of flood basalts. *EPSL* 99:79–93. [doi:10.1016/0012-821X(90)90072-6](https://doi.org/10.1016/0012-821X(90)90072-6)
- Coffin M.F., Eldholm O. (1994) Large igneous provinces: crustal structure, dimensions, and external consequences. *Rev. Geophys.* 32:1–36. [doi:10.1029/93RG02508](https://doi.org/10.1029/93RG02508) *(DOI from bibliographic knowledge)*
- Cogné J.-P., Humler E. (2004) Temporal variation of oceanic spreading and crustal production rates during the last 180 My. *EPSL*. [doi:10.1016/j.epsl.2004.09.002](https://doi.org/10.1016/j.epsl.2004.09.002)
- Courtillot V. et al. (2003) Three distinct types of hotspots in the Earth's mantle. *EPSL* 205:295–308. [doi:10.1016/S0012-821X(02)01048-8](https://doi.org/10.1016/S0012-821X(02)01048-8)
- Crisp J.A. (1984) Rates of magma emplacement and volcanic output. *JVGR* 20:177–211. [doi:10.1016/0377-0273(84)90039-8](https://doi.org/10.1016/0377-0273(84)90039-8)
- de Bremond d'Ars J., Jaupart C., Sparks R.S.J. (1995) Distribution of volcanoes in active margins. *JGR*. [doi:10.1029/95JB01239](https://doi.org/10.1029/95JB01239) *(DOI from bibliographic knowledge; paper confirmed)*
- Fischer T.P. et al. (2019) The emissions of CO₂ and other volatiles from the world's subaerial volcanoes. *Sci. Rep.* [doi:10.1038/s41598-019-41901-y](https://link.springer.com/10.1038/s41598-019-41901-y)
- Green T. et al. (2022) Continental flood basalts drive Phanerozoic extinctions. *PNAS*. [ADS](https://ui.adsabs.harvard.edu/abs/2022PNAS..11920441G)
- Griffiths R.W., Campbell I.H. (1990) Stirring and structure in mantle starting plumes. *EPSL* 99:66–78. [doi:10.1016/0012-821X(90)90071-5](https://doi.org/10.1016/0012-821X(90)90071-5) *(full text read)*
- Mason B.G., Pyle D.M., Oppenheimer C. (2004) The size and frequency of the largest explosive eruptions on Earth. *Bull. Volcanol.* 66:735–748. [doi:10.1007/s00445-004-0355-9](https://doi.org/10.1007/s00445-004-0355-9)
- O'Connor J.M. et al. (2013) Constraints on past plate and mantle motion from new ages for the Hawaiian-Emperor Seamount Chain. *G³*. [PDF](https://epic.awi.de/35519/1/OConnor-2013-g3-HawaiiSmtAges.pdf)
- Parsons B., Sclater J.G. (1977) *JGR* 82:803–827. [doi:10.1029/JB082i005p00803](https://doi.org/10.1029/JB082i005p00803)
- Plank T., Manning C.E. (2019) Subducting carbon. *Nature* 574:343–352. [doi:10.1038/s41586-019-1643-z](https://doi.org/10.1038/s41586-019-1643-z)
- Robinson J.E., Eakins B.W. (2006) Calculated volumes of individual shield volcanoes at the young end of the Hawaiian Ridge. *JVGR*. [USGS record](https://pubs.usgs.gov/publication/70030338)
- Scholl D.W., von Huene R. (2009) Implications of estimated magmatic additions and recycling losses at the subduction zones of accretionary and collisional orogens. *Geol. Soc. Spec. Publ.* [USGS record](https://pubs.usgs.gov/publication/70036630)
- Sleep N.H. (1990) Hotspots and mantle plumes: some phenomenology. *JGR* 95:6715–6736. [doi:10.1029/JB095iB05p06715](https://doi.org/10.1029/JB095iB05p06715)
- Syracuse E.M., Abers G.A. (2006) Global compilation of variations in slab depth beneath arc volcanoes and implications. *G³* 7:Q05017. [doi:10.1029/2005GC001045](https://doi.org/10.1029/2005GC001045)
- Werner C. et al. (2019) Carbon dioxide emissions from subaerial volcanic regions: two decades in review. In *Deep Carbon*, CUP, 188–236. [USGS record](https://pubs.usgs.gov/publication/70261970)
- Wessel P., Sandwell D.T., Kim S.-S. (2010) The global seamount census. *Oceanography* 23(1):24–33. [doi:10.5670/oceanog.2010.60](https://doi.org/10.5670/oceanog.2010.60)
- White S.M., Crisp J.A., Spera F.J. (2006) Long-term volumetric eruption rates and magma budgets. *G³* 7:Q03010. [doi:10.1029/2005GC001002](https://doi.org/10.1029/2005GC001002) *(full text read)*
- Frontiers in Earth Science (2023) gravity-based arc growth rates for Western Pacific arcs. [PDF](https://www.frontiersin.org/journals/earth-science/articles/10.3389/feart.2023.1107833/pdf) *(authors not recorded)*
- Nature news (2017) on LIP frequency. [link](https://www.nature.com/articles/543295a) *(secondary)*
