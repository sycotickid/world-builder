# Continental crust, cratons and keeping continents solid over billions of years

Research notes for the deep-time tectonics engine (`crates/worldcore/src/tectonics/sim.rs`, SPEC §6.2).
Status: research only, no code changes. Sources were checked where linked. Anything marked
*(unverified)* comes from memory or a secondary source and should be checked before it is used as a
hard number.

## 1. Scope, and what the sim does today

This note covers why real continents stay compact for billions of years and how to make our
numerical continents do the same. Topics: cratons (keels, depletion, strength, destruction),
continental buoyancy and why continents do not subduct, conservation of continental crust through
Wilson cycles, continent shape, where rifts localise, microcontinents, terrane accretion, suturing
and orogenic collapse. §2.9 and §4 cover numerical transport.

**What the code does now.** I read `advect`, `resample`, `write_back`, `regularize`,
`rift_continent` and the rifting trigger in `sim.rs`.

- **Advection.** Each step, every Draft cell (~110 km) inverse-rotates its position with each
  candidate plate's accumulated rotation. It copies the nearest reference cell
  (`mesh.walk`) if that cell belongs to that plate.
- **Resampling.** `resample()` makes the current state the new reference every
  `RESAMPLE_EVERY = 5` steps (10 Myr), and also whenever the plate set changes (`changed`).
- **Gaps (no plate claims the cell).** The cell becomes `Rift` only if it was continental,
  had ≥ 3 continental neighbours and `thick > 25 km`; rift crust thins 1.5 km/Myr. Otherwise the
  cell becomes **new ocean, even if it was continental**.
- **Overlaps.** Continental beats oceanic, and among continental parcels the thicker one wins.
  In a continent–continent overlap the winner gains `0.012·h·thick_loser` (2.4 % of the loser's
  thickness per 2 Myr step) and becomes `Orogen`. **The rest of the losing parcel's crust
  (≈ 97.6 %) is deleted.**
- **`regularize`.**
  - Drowns continental cells with ≤ 1 continental neighbour.
  - Drowns shards under 10 cells that have no arc (every 5 steps).
  - Steers global continental area toward `cont_target` by drowning capes and filling notches.
    This is **global**, not per continent.
- **Rifting.**
  - Probability per step for a continental plate is
    `dt/220 · mantle_heat · min(A_cont/0.03·sphere, 4) · ramp(age)`. A continent of about 12 % of
    the sphere therefore has ≈ 3.6 % per step (mean ≈ 55 Myr after incubation). A South-America-
    sized one (≈ 3 % of the sphere) has ≈ 0.9 % per step.
  - The cut is a great-circle band chosen from 12 random candidates. Scoring favours short,
    balanced cuts through "weak" cells. `thick > 40 km` counts as weak, and nothing keeps cuts out
    of cratons.
- **Cratons.**
  - `CrustType::Craton` exists from initialisation (`init.rs`, cores of seed blobs).
  - In the sim it only lowers `margin_target` by 0.3 km and erodibility.
  - It does not resist rifting, collision or drowning, and no new craton ever forms
    (no cratonization).

## 2. Findings

### 2.1 Cratons: keels, depletion, strength

- **Keel thickness.**
  [Artemieva & Mooney (2001)](https://doi.org/10.1029/2000JB900439), a global thermal model,
  found that Archean and early-Proterozoic lithosphere has two typical thicknesses:
  **200–220 km** (South Africa, W. Australia, S. America, India) and **300–350 km** (Baltic,
  Siberia, W. Africa, perhaps Canada). Lithosphere thins with age of the crust: **> 200 km**
  under Archean cratons, **200 ± 50 km** under early-Proterozoic crust, **140 ± 50 km** under
  mid/late-Proterozoic crust. Typical post-Archean lithosphere is ~100 km, and cratonic
  lithosphere is at least about twice that ([Eos feature](https://eos.org/features/cratons-why-are-you-still-here)).
- **Chemical depletion.** Archean and early-Proterozoic mantle lithosphere is **≈ 1.5 % less
  dense** than the asthenosphere (melt-depleted). Mid/late-Proterozoic mantle lithosphere is
  depleted by **0.6–0.7 %** (Artemieva & Mooney 2001). This roughly cancels the extra density from
  being cold: Jordan's "isopycnic" tectosphere ([Jordan 1978](https://doi.org/10.1038/274544a0)).
  The **practical consequence: cratons are neither high nor low because of their keel.** Their
  surface elevation is set by crustal thickness, and old cratons tend to sit low (≈ 200–500 m)
  after billions of years of erosion.
- **Strength, not buoyancy, is what preserves cratons.**
  - Lenardic & Moresi (1999), as summarised in Eos: buoyancy alone cannot stabilise roots; the
    roots must be about **10³ times** more viscous than the mantle.
  - [Lenardic, Moresi & Mühlhaus (2003, JGR)](https://doi.org/10.1029/2002JB001859): the
    **dominant stabilising factor is a high brittle yield stress** of cratonic lithosphere. High
    root viscosity only helps if the chemically distinct root is **≥ 2× as thick as old oceanic
    lithosphere**. Weaker **mobile belts** around cratons lower the yield-stress contrast the
    craton needs: they buffer it from stress (the "crumple zone" model, Lenardic et al. 2000, GRL).
  - Later models give viscosity contrasts of **100–1000×** (Paul & Ghosh 2020, cited in
    [Eos](https://eos.org/features/cratons-why-are-you-still-here)).
- **Destruction.**
  - Hydration or metasomatism from slabs or plumes and thermal erosion by plumes weaken roots
    ([Lee, Luffi & Chin 2011, Annu. Rev.](https://doi.org/10.1146/annurev-earth-040610-133505);
    summary checked only via secondary sources).
  - The type example is the **eastern North China Craton**. It lost its keel in the Mesozoic,
    with peak destruction tied to Paleo-Pacific subduction and bimodal magmatism at
    **130–120 Ma**
    ([Science China Earth Sci. 2017](https://dx.doi.org/10.1007/s11430-017-9160-3)).
  - A global comparison suggests most cratons survive even when they thin, and that
    **destruction seems to need nearby oceanic subduction**.
  - The often-quoted thinning from about 200 km to < 80 km is *(unverified)*.

**For us:** cratons should be (a) **mechanically rigid**: rifts and far-field shortening go
around them, (b) **never deleted** by overlap or drowning rules, (c) **rarely destroyed**: only
after long exposure to an adjacent subduction zone (≥ 100 Myr) plus a plume or slab trigger, and
then they turn into ordinary continental crust, not ocean.

### 2.2 Continental buoyancy: why continents do not subduct

- **Densities.**
  - Continental crust ≈ **2.7 g/cm³** (upper), oceanic crust ≈ **3.0**, mantle ≈ **3.2–3.3**
    ([Ernst, Maruyama & Wallis 1997, PNAS](https://ui.adsabs.harvard.edu/abs/1997PNAS...94.9532E/abstract)).
  - Mean continental crustal density **2830 kg/m³**
    ([Christensen & Mooney 1995](https://pubs.usgs.gov/publication/70210156)).
- **Thickness.**
  - Weighted global mean continental crust **41 km** (σ ≈ 6 km) (Christensen & Mooney 1995).
  - Other compilations give **39.2 km** (Chulick & Mooney 2002) and **36 km**
    ([Cogley 1984](https://doi.org/10.1029/RG022i002p00101)).
  - Oceanic crust ≈ 7 km.
- **Isostatic consequence.** Airy freeboard per km of crust is `1 − ρc/ρm ≈ 1 − 2.83/3.3 ≈ 0.14`.
  The 34 km thickness difference therefore gives continents roughly 4–5 km of relief above the
  abyssal plain. Eroding 1 m of land lowers the surface only about 0.15 m. Continental relief is
  self-restoring; continents do not erode away to sea level and vanish.
- **Continental crust resists subduction.**
  - Buoyant continental crust reaches ultra-high-pressure depths (**85–160 km**) only when it is
    anchored to dense mafic/ultramafic lithosphere in ratios **< 1:3**, and extreme depths
    (> 160 km) only above 2:3
    ([Chapman et al. 2019, Sci. Rep.](https://doi.org/10.1038/s41598-019-56475-y)).
  - Most deeply subducted continental crust **comes back up** buoyantly, at rates up to > 60 km/Myr
    in models (Warren, Beaumont & Jamieson 2008, as summarised).
  - In a collision, the subducting plate can therefore drag at most a ~100–200 km wide strip of
    margin into the trench before the slab breaks off or the plates lock. A whole continent
    cannot be consumed.
- **Long-term crust budget.**
  - At modern subduction zones, recycling losses (subduction erosion and sediment subduction) are
    **≈ 3.2 AU** (Armstrong units, km³/yr) and arc additions **≈ 2.7 AU**
    ([Scholl & von Huene 2009, GSL SP 318](https://doi.org/10.1144/SP318.4); unit read from the
    abstract summary).
  - Loss is ≈ **60 km³ Myr⁻¹ per km of trench** at ocean margins and ≈ 115 at collision zones.
  - [Clift, Vannucchi & Morgan (2009)](https://flore.unifi.it/bitstream/2158/375652/1/2009_Clift_Vann_JPM_Rev.pdf)
    put net Cenozoic loss below 1.8 km³/yr.
  - [Cawood et al. 2009](https://doi.org/10.1144/SP318.1): growth and destruction rates are
    probably about equal, so **net continental growth since the Archean is roughly zero**.
  - Present continental crust volume ≈ 210·10⁶ km² × 36–41 km ≈ **7.6–8.6·10⁹ km³**. A net
    imbalance of ±0.5 km³/yr changes volume by only ±6 % per Gyr.
  - **For the sim:** continental volume and area should stay within about ±10 % over 1–3 Gyr,
    apart from explicit, slow, rate-limited sinks.

### 2.3 How much of the planet is continental, and continental shape

- [Cogley (1984)](https://doi.org/10.1029/RG022i002p00101): continental crust covers
  **210.4·10⁶ km² = 41 % of Earth's surface**, in **14 continents**. Continents are "more
  extensive and less dispersed" than conventionally thought. **Modal elevation of most large
  continents ≈ 250 m.**
- Land covers ≈ 29 %. So ≈ 70 % of continental crust is emergent today and ≈ 30 % is flooded
  shelf, slope and submerged plateau.
- **Shape.** Large Earth continents are compact blobs built around one or more cratons, with
  long thin shapes only where an arc or accreted margin hangs off a block (Central America, Chile,
  Japan, Italy). I found no peer-reviewed compactness statistic.
  - Recommended approach: **compute the reference numbers ourselves** from a real-Earth
    continental-crust mask (≈ the −1000 m isobath of ETOPO) resampled onto our Draft mesh, so the
    numbers match the sim's resolution.
  - Coastline length is fractal and depends on the measuring step, so it is useless across
    resolutions.
  - Use resolution-stable metrics instead (§4, "validation metrics"): fraction of continental
    area more than k cells from the coast, morphological-opening loss, and area share of the
    largest components.

### 2.4 Where rifts localise

- **Inherited weak zones.**
  - Rifting often reactivates **former suture zones**, which contain weaknesses at many scales:
    crustal-thickness steps, faults, shear zones and foliations
    ([Buiter et al. 2023, "Rifting continents"](https://doi.org/10.1016/B978-0-323-85733-8.00016-0),
    open preprint at
    [FLORE](https://flore.unifi.it/bitstream/2158/1330939/3/Buiteretal-Rifting-Continents.pdf);
    [Buiter & Torsvik 2014, Gondwana Res. 26, 627–653](https://doi.org/10.1016/j.gr.2013.06.007)).
  - Rifts **tend to follow the trend of orogenic fabric**, i.e. they break up **parallel to old
    collisional belts**
    ([Tommasi & Vauchez 2001, EPSL 185, 199–210](https://doi.org/10.1016/S0012-821X(00)00350-2)).
    Olivine fabric in the mantle lithosphere makes it mechanically anisotropic, and strain
    localises when extension is oblique (30–55°) to the fabric.
  - Example: the Baikal Rift sits **at the suture between the Siberian Craton and the Sayan-Baikal
    fold belt** (Buiter et al. 2023). Rifts run around the craton edge, not through it.
- **Plumes.** Buiter & Torsvik (2014) find **12 conjugate margin pairs** whose break-up coincided
  with a large igneous province (N Atlantic, NW Africa–Florida, Arabia–NE Africa, S Africa–E
  Antarctica…). Others, such as Iberia–Newfoundland, Equatorial Atlantic and Australia–Antarctica,
  are magma-poor.
- **Cratons.**
  - Strong cratonic lithosphere resists rifting. Where rifts do cut it, they are young, slow
    (< 10 mm/yr) and seismogenic, as in the East African rift (Buiter et al. 2023).
  - The usual pattern is **rifts in mobile belts between cratons** (e.g. the East African rift
    branches around the Tanzania craton) *(well known; not separately verified here)*.
- **Width.**
  - **Narrow rifts are < 100 km** (Baikal, Rio Grande, most of East Africa): cold, strong crust.
  - **Wide rifts span hundreds of km, up to > 500 km** (Basin and Range, Aegean). They form in
    hot crust of orogenic plateaus or collapsed orogens (Buiter et al. 2023).
- **Duration to break-up.** About **20 Myr** (Equatorial Atlantic) to **> 300 Myr** (polyphase NE
  Atlantic) (Buiter et al. 2023).
- **Failure.** Failed rifts (North Sea, West/Central African, Midcontinent Rift) stall when
  strengthening (cooling of upwelled mantle) overtakes weakening. Failed rifts are "dormant" and
  can be reactivated later. **I found no reliable global percentage of failed rifts.**
- **Stretching.** McKenzie's model ([McKenzie 1978](https://doi.org/10.1016/0012-821X(78)90071-7))
  thins crust and lithosphere by a factor β. Extension faster than about **60/β² Myr** behaves like
  instantaneous stretching (Jarvis & McKenzie 1980, as cited). Rifted margins reach β ≫ 3 before
  the mantle is exhumed or oceanic crust forms. Typical interior basins have β ≈ 1.1–2
  *(textbook range; unverified here)*.

**For us:** today a rift is a near-great-circle cut chosen from 12 random candidates. That is
the most likely way a compact continent becomes elongated pieces. Rifts should follow sutures,
orogens and mobile belts between cratons, should never cross a craton core, and should leave
pieces that are blobs (each holding ≥ 1 craton or a large old block).

### 2.5 Microcontinents

- Microcontinents (Jan Mayen, Seychelles, and Zealandia as a sunken continent) usually form by a
  **ridge jump** from the spreading axis to the adjacent continental margin. The jump is helped
  by plume heating and weakening of the passive margin
  ([EGU2013-11739](https://meetingorganizer.copernicus.org/EGU2013/EGU2013-11739.pdf); the
  Greenland–Iceland–Faroe Ridge had at least seven rift or ridge jumps).
- Fast extension and hillslope diffusion favour ridge jumps in models.
- Microcontinents are typically **10⁴–10⁵ km²** *(order of magnitude; Jan Mayen ~ 10⁴ km² —
  unverified)*. They sit at or below our Draft shard threshold of 10 cells ≈ 1.2·10⁵ km². Most are
  submerged, with crust 15–30 km thick.

### 2.6 Terrane accretion and collision

- Accretionary orogens have been active since **≥ 3.2 Ga**. They are **retreating** (upper-plate
  extension, back-arc opening, Western Pacific) or **advancing** (upper-plate shortening)
  ([Cawood et al. 2009](https://doi.org/10.1144/SP318.1)).
- Continents grow at their edges by welding on arcs, oceanic plateaus and microcontinents. That is
  why the edges are younger and the cores older (cratons): the "onion" structure.
- **Cortial et al. 2019** ([Procedural Tectonic Planets, CGF 38(2)](https://doi.org/10.1111/cgf.13614)) is the paper our engine simplifies.
  The full text was not accessible here. Implementation details below come from the
  [Driftworld Tectonics thesis](https://github.com/hecubah/driftworld-tectonics/blob/master/Doc/driftworld-tectonics.pdf),
  which re-implements the paper and states how it differs. Key points:
  - **Continental crust is never destroyed at a collision.** When continental crust of two plates
    overlaps, the connected continental region (a **terrane**) of one plate is **detached and
    attached to the other plate**, then the surface is resampled.
  - Collision uplift falls off within an influence radius
    `r = r_c · min(1, (v_rel/v_0)·(A_terrane/A_0))`, with `r_c` = 4200 km on Earth. It uses a
    discrete collision coefficient `c = 1.3·10⁻⁵ km⁻¹` and
    `Δz = c·A·(1 − (d/r)²)²`.
  - Cortial triggers a collision only after an overlap penetration of about **300 km**.
  - Resampling every **10–60 steps**, with barycentric interpolation on the plate triangulation.
  - Oceanic crust under continental crust subducts. Continental crust does not.

  Our overlap rule ("the loser is lost") departs from this. That departure is probably a main
  cause of continental attrition.

### 2.7 Suturing and orogenic collapse

- [Dewey (1988, "Extensional collapse of orogens", Tectonics 7(6))](https://doi.org/10.1029/TC007i006p01123)
  describes five phases of orogen evolution. In the late phase, **gravitational collapse** spreads
  over-thickened crust (≳ 55–70 km) sideways, often as wide rifts or core complexes. This turns
  vertical stacking back into continental *area*.
- The Basin and Range (> 500 km wide) and the Aegean are collapse-related wide rifts (Buiter et al.
  2023).
- **Volume budget of a collision.** Shortening a margin by L km along a front of length W piles
  ≈ L·W·41 km³ of crust into thickening. Collapse later spreads part of it back out. Little volume
  is lost overall (only subduction erosion and delamination, of order ≤ 1 AU globally).

### 2.8 Wilson cycles and area conservation

- Oceans open and close, and continents disperse and re-assemble every **400–800 Myr**
  ([Mitchell et al. 2021, Nat. Rev. Earth Environ.](https://doi.org/10.1038/s43017-021-00160-0);
  see `early-earth.md`).
- **The cratons and old blocks survive many cycles.** Africa's cratons have been through Nuna,
  Rodinia, Gondwana and Pangea. Break-up happens along the youngest sutures, so pieces that
  re-assemble get pulled apart again near their original seams. Continental area over this
  period has been roughly constant (§2.2).

### 2.9 Numerical transport of continental crust (algorithmic findings)

Why nearest-neighbour semi-Lagrangian transport erodes continents:

1. **Nearest-neighbour rounding at every resample.**
   - The map from a target cell to its rotated source cell is not a bijection: some source cells
     are copied twice, others never.
   - Between resamples this is harmless, because we always copy from the fixed reference. Each
     `resample()` **bakes in** that step's rounding, so a boundary cell's position jitters by up
     to ±½ cell (σ² ≈ Δx²/12 ≈ 1000 km² at 110 km).
   - With a resample every 10 Myr, that is a random walk of the coast with an effective
     diffusivity of about σ²/(2·10 Myr) ≈ **50 km²/Myr**. Over 1 Gyr that is an RMS displacement
     of √(2·50·1000) ≈ **300 km ≈ 3 cells**.
   - The jitter is area-neutral on average. Our asymmetric clean-up rules, however, convert
     roughness into loss: drown cells with ≤ 1 continental neighbour, drown shards of < 10 cells,
     and accrete only into notches with ≥ 4–5 continental neighbours. Rough coastlines then turn
     into thin necks, which then get cut.
   - Each rift or suture also forces an extra resample (`changed`), so tectonically busy eras
     degrade faster.
2. **Deletion at continent–continent overlaps.** ≈ 97.6 % of the losing parcel per step is
   discarded (§1). Over a 1000 km × 3000 km collision that is ~3·10⁶ km² of continent (a third of
   Europe) destroyed. The global `cont_target` controller then puts the area back somewhere else,
   in notches all over the world. Shape information is lost.
3. **Gap rule converts continent to ocean.**
   - Any gap at a continental cell with < 3 continental neighbours or ≤ 25 km thickness becomes
     ocean.
   - Gaps appear not only at true divergent boundaries but also as **one-cell rounding gaps along
     transform and convergent boundaries**, because neighbouring plates are rounded
     independently. Coasts that lie on any plate boundary therefore leak continental cells.
   - **Rift breakup at 25 km** (β ≈ 31/25 ≈ 1.2–1.5) is far too early compared with real rifted
     margins (β ≫ 3), so continents split almost as soon as rifting starts.
4. **Rifting frequency and geometry.**
   - Any continent ≥ 3 % of the sphere rifts at ≥ 1 per ~110–220 Myr once incubated, even if it
     is not a supercontinent. Over 1 Gyr a big landmass is cut 5–9 times.
   - The cut is a straight band that ignores cratons. Pieces trend toward the size threshold
     (a_min) and their shapes become polygons with straight sides.
5. **No craton rigidity.** Collision thickening (8 cells inland), drowning, rifting and the gap
   rule all treat cratons like any other continental crust.
6. **Possible separate effect, land vs crust.**
   - Sea level is solved for a fixed ocean fraction. If old continental interiors erode to near
     base level while orogens and arcs stay high, the **land** mask shrinks to the linear belts
     even when the **crust** mask is still compact.
   - **Diagnose first**: measure compactness on both masks (§4 metrics). Cogley's modal elevation
     of ≈ 250 m and the 70 %-emergent ratio are the targets.

**Known remedies:**

- **Conserve continental crust explicitly (Cortial et al. 2019).** Continental crust is never
  deleted at overlaps. It is transferred, as terranes, to the overriding plate, or it thickens the
  winner.
- **Marker-in-cell / Lagrangian particles.**
  [Gerya & Yuen (2003, PEPI 140)](https://doi.org/10.1016/j.pepi.2003.09.006) advect material
  identity on markers, which do not diffuse numerically, and only interpolate fields to the grid.
  For us that means continental crust as a set of markers moved by exact plate rotation, so it
  never passes through nearest-neighbour rounding.
- **Conservative remapping (finite-volume / volume-of-fluid style).** Carry a continuous
  continental *fraction* φ ∈ [0,1] per cell. Remap it on resample using area weights, and
  renormalise per plate so Σ φ·A is exactly conserved. The crust type is then a threshold on φ.
  This is standard practice in conservative remapping. I found no paper specific to plate
  models to cite, so treat it as an engineering recommendation.
- **Level sets** for continent outlines (a signed distance advected and re-initialised). They
  keep outlines sharp but **do not conserve area** without a correction step. Prefer φ or markers.
- **Craton rigidity and rift-path constraints.** Model rifts as least-cost paths through weak
  belts that avoid cratons (Lenardic 2003; Tommasi & Vauchez 2001; Buiter & Torsvik 2014).
- **Orogenic collapse.** Spread crust above about 60–65 km sideways while conserving volume
  (Dewey 1988). This restores continental area at collision zones.
- **Area-preserving curvature smoothing per continent.** Pair each drowned cape cell with an
  accreted notch cell *in the same connected component*, so local roughening does not turn into
  net loss or move area across the globe.

## 3. Gaps in our sim (science vs SPEC/code)

| # | Science | Sim today | Effect |
|---|---|---|---|
| G1 | Continental crust is not destroyed in collisions. It thickens, accretes as terranes, then collapses sideways (Cortial 2019; Dewey 1988; Scholl & von Huene 2009) | The losing continental parcel is deleted, except +2.4 %/step thickening of the winner | Continental attrition at every collision; `cont_target` re-grows it elsewhere |
| G2 | Only true divergence creates rifts or ocean | Any gap (including rounding gaps on transform and convergent boundaries) turns continental cells with < 3 continental neighbours into ocean | Coastlines on plate boundaries leak |
| G3 | Break-up needs β ≫ 3, over 20–300 Myr | Ocean after thinning to 25 km (β ≈ 1.2–1.5, a few steps) | Rifts open too fast and too often |
| G4 | Rifts follow sutures and mobile belts and avoid cratons (Tommasi & Vauchez 2001; Buiter & Torsvik 2014; Buiter et al. 2023) | Random great-circle bands. `thick > 40` counts as weak. Cratons are ignored | Straight, craton-cutting splits; pieces become slivers |
| G5 | Cratons are strong: viscosity 10²–10³× the mantle, high yield stress, keel ≥ 2× oceanic lithosphere | Craton only affects thickness by −0.3 km and erodibility | No rigid cores to hold shape |
| G6 | Cratons form (stabilise) over time and are rarely destroyed, only next to long-lived subduction plus plume or slab hydration (North China) | No cratonization and no destruction | Over Gyr, no new rigid cores replace those lost to editing rules |
| G7 | Continental area and volume are roughly constant (≈ 41 % area; growth ≈ destruction) | Global area controller only; volume not tracked | Area is conserved globally, but shape is not conserved locally |
| G8 | Supercontinents break up (thermal blanketing plus plumes); dispersed continents mostly do not | Rift chance rises with continental area, capped at 4× a_min, and does not depend on assembly state | Mid-sized continents keep splitting |
| G9 | Continents reach a size where they persist; microcontinents form rarely (ridge jumps) | Shards < 10 cells with no arc are drowned. Rounding makes shards often | Area sink; also kills legitimate microcontinents |
| G10 | ~70 % of continental crust is land; modal height ≈ 250 m (Cogley 1984) | Not measured | Can't tell crust spaghetti from land spaghetti |

## 4. Candidate features

Ordered by expected impact on spaghettification. F1–F5 are the core fix set. F6 (markers) is
the robust long-term replacement for F1–F3.

---

**F1. Volume-conserving continental overlaps (no deletion), with terrane transfer**

- **What.**
  - In `advect`'s overlap branch, when two continental parcels overlap, **add the loser's full
    crust volume to the winner** instead of 2.4 %: `thick_w += thick_l` (equal cell areas).
  - Clamp at `MAX_THICKNESS` (80 km) and put the excess into a per-cell `excess_km` buffer, which
    F4 spreads sideways.
  - At the plate level, when a continental collision's penetration exceeds about 2 cells (≈ 200 km,
    the UHP depth limit), either **suture** (existing logic) or, if the lower plate's colliding
    continental component is small (< ~50 % of the upper plate's continental area or < 2 % of the
    sphere), do a **terrane transfer**. Flood-fill the connected continental cells of plate B that
    touch the contact, reassign them to plate A, and resample.
  - Our scheme makes the transfer trivial: after `resample()` all rotations are the identity, so
    reassigning `plate[c]` is safe. Set `changed = true`.
- **Scientific basis.** Cortial et al. 2019 (terrane detachment; via the Driftworld thesis);
  Chapman et al. 2019 and Ernst et al. 1997 (continental crust can't subduct beyond ~100–160 km);
  Scholl & von Huene 2009 and Cawood et al. 2009 (net crust budget ≈ 0).
- **Improves.** Consistency (continental volume is conserved) and realism (collisions build
  plateaus, and continents weld together instead of eating each other).
- **Resolution.** Draft history only. Standard and detail inherit the result.
- **Cost.**
  - Overlap branch: O(1) per cell, no change.
  - Terrane flood-fill: O(cells in component), at most a few times per 100 Myr.
  - One extra `f32` array for excess (160 KB at 40 k cells).
- **Determinism.** The flood-fill must start from the lowest cell index and use the BFS order of
  the mesh adjacency lists. Choose the upper plate as the more buoyant (larger continental area,
  then lower index).
- **Validation.** `V_cont(t) = Σ_cont A·thick` stays within ±10 % over 3 Gyr if F7's explicit
  sinks are off. Continental area fraction drift should be < 2 percentage points with the
  `cont_target` controller **disabled** (a diagnostic run).
- **Priority / effort.** **P1 / S–M**

---

**F2. Divergence-aware gap filling (stop continental leakage)**

- **What.** In the `nf == 0` branch, compute the relative velocity of `st.plate[c]` and the
  candidate plates at the cell and project it on the local boundary normal.
  - Only if the boundary is **opening** (> ~0.5 cm/yr) create ridge or rift crust.
  - Otherwise it is a rounding gap: **copy the crust of the majority same-plate neighbour**
    (continental wins ties when ≥ 2 neighbours are continental) and keep `src = u32::MAX`.
  - Also, a continental cell in a true divergent gap should become `Rift` regardless of neighbour
    count, unless it is a one-cell spur.
- **Scientific basis.** Ocean crust forms only at spreading ridges. Continental rifting is a
  divergent process (McKenzie 1978; Buiter et al. 2023). Rounding gaps are numerical artefacts.
- **Improves.** Reliability (removes a leak caused only by numerics) and consistency
  (coastlines on transform and convergent margins stop eroding).
- **Resolution.** Draft.
- **Cost.**
  - Per gap cell, one cross product per candidate plate. Gaps are < 1 % of cells, so negligible.
- **Determinism.** Pure function of current state. Break ties by the lowest neighbour index.
- **Validation.** Count cells per step that switch from continental to oceanic, split by
  boundary class. Expect **≈ 0 on transform and convergent boundaries**. Today: measure it, since
  it is probably non-zero.
- **Priority / effort.** **P1 / S**

---

**F3. Realistic rift maturation (β-based break-up)**

- **What.** Rift cells thin by a strain rate set by the plates' opening rate, not a flat
  1.5 km/Myr.
  - Track a per-cell β. Rift crust becomes ocean only when **β ≥ 3–4** (crust ≲ 10 km) *and* the
    cumulative opening across the rift exceeds the rift width.
  - Narrow rifts (< 100 km, 1 cell) occur in strong or cold crust. Wide rifts (3–5 cells) occur in
    hot or thick crust: orogens, thermal-blanket highs, collapsed plateaus.
  - Optional failure: if the opening rate falls below a threshold for longer than ~20–30 Myr, the
    rift "fails" and becomes a dormant **aulacogen** weak zone (flag it for F5's path cost).
- **Scientific basis.** McKenzie 1978 (β model); Jarvis & McKenzie 1980 (60/β² Myr); Buiter et
  al. 2023 (narrow < 100 km vs wide > 500 km; break-up in 20 to > 300 Myr; failed rifts are
  dormant weaknesses).
- **Improves.** Realism (rifts last tens of Myr, some fail and leave inland basins) and
  consistency (fewer premature splits).
- **Resolution.**
  - Draft: rift zone 1–5 cells.
  - Standard: conjugate margin widths.
  - Detail: half-graben noise, already contextual.
- **Cost.** One more `f32` per cell (β), plus O(rift cells) per step.
- **Determinism.** Fine.
- **Validation.**
  - Rift-to-breakup duration distribution: median ~30–50 Myr, tail to > 100 Myr (Earth range
    20–300 Myr).
  - Fraction of rift episodes that fail: no firm Earth number; target 30–60 % as a tunable
    *(no verified statistic)*.
- **Priority / effort.** **P2 / M**

---

**F4. Orogenic collapse: volume-conserving lateral spreading of thick crust**

- **What.** Each step (or every 5 steps), crust above a threshold `t_c ≈ 60 km` (plus the
  `excess_km` buffer from F1) diffuses into neighbouring cells of the same plate.
  - Flux `q = −κ·max(0, thick − t_c)·∇thick`, so it switches on only for thick crust.
  - Spreading into an oceanic neighbour converts it to continental (accreted wedge), with
    thickness taken from the flux.
  - Tune κ so that a 70 km plateau relaxes over ~30–60 Myr into a 500–1000 km wide belt.
  - Volume is exactly conserved: fluxes are antisymmetric on edges.
- **Scientific basis.** Dewey 1988 (extensional collapse); Buiter et al. 2023 (wide rifts in
  collapsed orogens or hot plateaus: Basin and Range > 500 km, Aegean).
- **Improves.** Realism (Tibet-like plateaus that later relax; collision zones widen the
  continent) and consistency (with F1, area lost by stacking returns as area).
- **Resolution.** Draft. Standard inherits.
- **Cost.**
  - One edge-flux pass: ~40 k cells × 6 neighbours ≈ 0.25 M flops. Negligible.
- **Determinism.** Edge loop in fixed order; apply fluxes from a snapshot (Jacobi style).
- **Validation.**
  - Maximum crust thickness histogram: a few % of continental area > 55 km in collision eras,
    almost none > 75 km.
  - Collision zones should gain continental area roughly equal to the shortened area × (1 −
    thickening share).
- **Priority / effort.** **P1 / S**

---

**F5. Rigid cratons and craton-avoiding, suture-following rifts**

- **What.**
  1. **Rift path.** Replace the great-circle band search in `rift_continent` with a **least-cost
     path** (Dijkstra on the cell graph) from coast to coast across the plate's continent.
     - Cell cost: `∞` for `Craton`; `0.2–0.4` for young sutures, orogens, relic arcs, failed
       rifts and craton-margin rings 1–2 cells around a craton; `1` otherwise; plus a little
       low-frequency noise (amplitude 0.2).
     - Accept the cut only if both pieces have ≥ 20 % of the continental area (as now) and each
       contains at least one craton cell, or a core more than 4 cells from the coast.
     - Also allow three-armed paths from a triple junction near an active plume (Buiter & Torsvik
       2014).
  2. **Rigidity.**
     - Collision far-field thickening (the 8-hop BFS) and flat-slab stress do not enter `Craton`
       cells.
     - `regularize` never drowns them, and rounding-gap filling (F2) always restores them.
     - Overlap scoring puts craton above other continental crust.
  3. **Rifting trigger.** Make rift probability depend on **supercontinent state**: plate
     continental area above ~15–20 % of the sphere, or thermal-blanket uplift above ~300 m.
     - Plates below that: probability × (A/A_super)², plus a plume-head boost (most LIPs coincide
       with break-up).
     - Target: continents of ≥ 5·10⁶ km² survive ≥ 300–500 Myr intact.
- **Scientific basis.** Lenardic et al. 2003 (yield stress; mobile belts buffer cratons);
  Artemieva & Mooney 2001 (keels); Tommasi & Vauchez 2001; Buiter & Torsvik 2014; Buiter et al.
  2023 (Baikal at a craton suture; rifts reactivate sutures).
- **Improves.** Realism (blob-shaped, craton-cored pieces; repeated break-up along old seams, as
  in the Wilson cycle) and consistency (shape kept over > 1 Gyr).
- **Resolution.** Draft.
- **Cost.**
  - Dijkstra over ≤ 15 k continental cells per rift event (a few per 100 Myr): < 1 ms each.
- **Determinism.** Binary heap with a (cost, cell index) key. Noise from the counter hash with
  `key.derive("rift-path")`.
- **Validation.**
  - Share of rift-path cells that are craton: 0 %.
  - Share that are suture, orogen or mobile belt: > 50 %.
  - Median continent count over time: 4–10 major (> 1 % of the sphere), similar to Earth's 6–7
    plus microcontinents. Cogley counts 14 including small ones.
- **Priority / effort.** **P1 / M**

---

**F6. Lagrangian continental markers (marker-in-cell), the robust fix**

- **What.** Represent continental crust as **markers** (e.g. 4 per Draft cell of continental
  crust ≈ 60–80 k markers; each carries a volume, age, craton flag and lithology index) that move
  by **exact rotation** of their plate. They are never nearest-neighbour resampled.
  - **Cell state.** After moving, bin the markers into cells (with `mesh.walk` from each marker's
    previous cell). Continental cell = holds ≥ 1 marker (or summed volume ≥ ½ cell). `thick` =
    Σ volume / cell area (+ oceanic base).
  - **Overlaps.** Markers of both plates in one cell mean stacking (thickness adds), and the
    terrane rule decides plate ownership (F1).
  - **Gaps.** Cells without markers become ocean or rift (F2/F3).
  - **Rifting** stretches crust: assign a strain to markers and split them into two when the
    cell is depleted (create markers only to fill cells of a continental plate whose neighbours
    are continental). Markers are destroyed only by explicit sinks (F7).
  - **Keep** the existing cell-based reference arrays for oceanic crust and everything else
    (surface, strata). Markers only define *where* continental crust is and *how much*.
- **Scientific basis.** Gerya & Yuen 2003 (marker-in-cell avoids numerical diffusion of material
  boundaries); Cortial et al. 2019 (samples carried by plates).
- **Improves.** Reliability (continental area and volume conserved to round-off by construction,
  for any resample frequency) and consistency (shapes don't diffuse).
- **Resolution.**
  - Draft history: 4–8 markers per cell is enough for ~55 km effective boundary precision.
  - Standard and detail are unaffected (they read the final cells).
- **Cost.**
  - 80 k markers × (3×3 rotation + walk of ~1 hop) per step ≈ 1–2 ms.
  - 1500 steps (3 Gyr) ≈ 2–3 s worst case. Within the < 15 s history budget, but not free.
  - Memory: about 32 B per marker ≈ 2.5 MB.
  - Checkpoints grow by about the same amount.
- **Determinism.**
  - Markers are stored in a Vec in a stable order; parallel moves are fine.
  - Binning uses a counting sort by cell index (stable).
  - Splitting appends in cell order.
  - No hash-map iteration.
- **Validation.** Continental marker volume changes only via logged sinks and sources, to round-off.
  The F8 shape metrics should not drift between runs with RESAMPLE_EVERY = 5 and 20.
- **Priority / effort.** **P2 / L** (do F1–F5 first; F6 if the shape metrics still drift)

---

**F6b (cheaper alternative to F6). Conservative continental-fraction field φ**

- **What.** Add `cfrac: Vec<f32>` (0–1), advected like the other fields.
  - At `resample()`, instead of baking nearest-neighbour copies, compute each cell's φ as the
    area-weighted mean over its source cell and that cell's neighbours (weights from
    distance-to-source, Gaussian with σ ≈ 0.4 cells).
  - Then **renormalise per plate**: multiply that plate's φ by
    `Σ_before φA / Σ_after φA` (clamp to [0,1], iterate twice). `is_cont = φ ≥ 0.5`.
  - Sub-cell positions of coastlines survive resampling, and area per plate is conserved exactly.
- **Basis.** Conservative remapping and volume-of-fluid practice (engineering; no plate-specific
  citation found).
- **Improves.** Reliability (removes the resample random walk of §2.9 item 1).
- **Cost.** One 7-point stencil per cell per resample (every 5 steps): negligible.
  `f32` × n memory.
- **Determinism.** Per-plate sums in fixed order (sequential or a fixed tree reduction).
- **Validation.** Per-plate continental area before and after resample equal to 1e-6.
- **Priority / effort.** **P1 / S–M**

---

**F7. Explicit continental volume budget (sources and sinks with Earth rates)**

- **What.** Replace the hidden `cont_target` area controller (keep it only as a weak safety net)
  with logged processes:
  - **Sources.** Arc growth (already present) and terrane and plateau accretion.
  - **Sinks.** Subduction erosion at ocean–continent trenches, about
    `60 km³ Myr⁻¹ per km of trench` (removes forearc margin thickness); collision-zone loss about
    115 km³ Myr⁻¹ km⁻¹ of active collision front (Scholl & von Huene 2009); delamination of
    eclogitised roots under crust thicker than ~70 km.
  - Report `V_cont`, sources and sinks in the history metrics.
- **Basis.** Scholl & von Huene 2009 (3.2 AU loss vs 2.7 AU addition); Clift et al. 2009;
  Cawood et al. 2009.
- **Improves.** Consistency and transparency (area changes have a physical cause; no silent
  regrowth in random notches) and realism (Andean forearcs retreat).
- **Resolution.** Draft.
- **Cost.** Negligible.
- **Determinism.** Fine.
- **Validation.** Net global rate within about ±1 AU; for a 41 km mean crust that is ±0.025·10⁶
  km²/Myr of area. Volume within ±10 % over 3 Gyr.
- **Priority / effort.** **P2 / S**

---

**F8. Shape and freeboard metrics, plus a real-Earth reference (diagnostic harness)**

- **What.** Compute every frame and assert in a long-run test (seeded 3 Gyr run):
  1. **Interior fraction:** share of continental-crust area ≥ k cells (k = 3, 5) from the
     nearest ocean cell, from `coast_hops`. Filaments drive this to 0.
  2. **Opening loss:** share of continental cells removed by morphological opening with radius
     2 cells (erode 2, dilate 2). This measures "spaghetti" directly.
  3. **Largest-component shares** and number of components > 1 % of the sphere.
  4. Items 1–3 **on both the crust mask and the land mask** (land/crust ratio target ≈ 0.7;
     modal continental elevation ≈ 250 m; Cogley 1984).
  5. Reference values: run the same metrics on Earth's continental mask (ETOPO −1000 m isobath)
     resampled to the Draft and Standard meshes, and store them as constants in the test.
- **Basis.** Cogley 1984 (41 % continental crust, 14 continents, modal height 250 m); resolution-
  stable morphology instead of fractal coastline length.
- **Improves.** Reliability (catches regressions; separates crust spaghetti from land spaghetti).
- **Cost.**
  - BFS and opening: O(n) per frame, about 1 ms at Draft.
  - Run every frame (5 Myr) or only in tests.
- **Determinism.** Fine.
- **Validation.** Metric targets come from the Earth reference. Suggested pass thresholds: the
  interior fraction at 3 Gyr is ≥ 70 % of its value at t = 0, and the opening loss is ≤ 1.5× the
  Earth value.
- **Priority / effort.** **P1 / S** (do first; it tells which of F1–F6 matter)

---

**F9. Cratonization and craton destruction**

- **What.**
  - **Cratonization.** Continental cells with no thickening, rifting or arc activity for ≥ 300 Myr
    and crust age ≥ 1 Gyr (thresholds tunable) become `Craton`. A low-frequency noise mask makes
    the cores blob-shaped. The craton area share then grows over time.
  - **Destruction.** Craton cells within 2–3 cells of an active trench for ≥ 100 Myr *and* over a
    plume or flat slab can de-cratonise into `Continental`, with lower elevation and extra
    volcanism. Rare: ≤ 1 event per Gyr.
- **Basis.** Artemieva & Mooney 2001 (three stages of lithosphere formation: > 2.5 Ga,
  2.5–1.8 Ga, < 1.8 Ga, with thinner and less depleted keels later); Lee et al. 2011; the North
  China case (oceanic subduction needed).
- **Improves.** Realism (onion-structured continents; old cores) and consistency (feeds F5).
- **Resolution.** Draft.
- **Cost.** Negligible (per-cell counters, `u16` "quiet Myr").
- **Determinism.** Fine.
- **Validation.**
  - Craton share of continental area grows to about 30–50 % after 2–3 Gyr *(Earth share of
    Precambrian shields and platforms ~ that range; unverified)*.
  - No craton is ever cut by a rift (F5 metric).
- **Priority / effort.** **P2 / S**

---

**F10. Microcontinents by ridge jump instead of drowning shards**

- **What.**
  - **Shards.** Small continental components (< 10 cells) with thickness > 20 km are **kept** as
    submerged continental fragments, Zealandia/Rockall-like (elevation set by isostasy).
    `regularize` only drowns 1–2 cell pieces thinner than 20 km.
  - **Ridge jumps.** Add a rare event: when a plume sits under a young passive margin (< 30 Myr
    since break-up), relocate the ridge to the margin. Split off the margin strip (2–4 cells) as
    part of the oceanic plate across the ridge.
- **Basis.** EGU2013-11739 (Jan Mayen, Seychelles; plume plus ridge-jump mechanism); seven jumps
  on the Greenland–Iceland–Faroe Ridge.
- **Improves.** Realism (a few named-feature-worthy microcontinents per world) and consistency
  (removes an area sink).
- **Resolution.** Draft geometry; Standard shows them as banks and plateaus.
- **Cost.** Negligible.
- **Determinism.** Event chosen by hash per plume and step.
- **Validation.** 1–4 microcontinents of 10⁴–10⁵ km² per world at any time.
- **Priority / effort.** **P3 / M**

---

### Suggested implementation order (for the agent fixing spaghettification)

1. **F8** (metrics): establish whether the crust mask or the land mask is degrading.
2. **F2** (gap leak) and **F1** (no deletion at overlaps) plus **F4** (collapse): small,
   local, high-yield fixes.
3. **F5** (craton-avoiding rifts plus supercontinent-gated rift probability), then
   **F6b** (φ conservative remap).
4. Re-run F8 at 1 and 3 Gyr. If the interior fraction still decays, do **F6** (markers).
5. **F3, F7, F9, F10** for realism once shapes are stable.

## 5. References

- Artemieva, I.M. & Mooney, W.D. (2001). Thermal thickness and evolution of Precambrian lithosphere: a global study. *JGR* 106(B8), 16387–16414. https://doi.org/10.1029/2000JB900439 (full text checked)
- Buiter, S.J.H., Brune, S., Keir, D. & Peron-Pinvidic, G. (2023). Rifting continents. In *Encyclopedia of Geology* (2nd ed.). https://doi.org/10.1016/B978-0-323-85733-8.00016-0. Preprint: https://flore.unifi.it/bitstream/2158/1330939/3/Buiteretal-Rifting-Continents.pdf (full text checked)
- Buiter, S.J.H. & Torsvik, T.H. (2014). A review of Wilson Cycle plate margins: a role for mantle plumes in continental break-up along sutures? *Gondwana Research* 26(2), 627–653. https://doi.org/10.1016/j.gr.2013.06.007 (abstract-level; DOI from memory, *verify*)
- Cawood, P.A., Kröner, A., Collins, W.J., Kusky, T.M., Mooney, W.D. & Windley, B.F. (2009). Accretionary orogens through Earth history. *GSL Spec. Publ.* 318, 1–36. https://doi.org/10.1144/SP318.1
- Chapman, T., Clarke, G.L., Daczko, N.R. et al. (2019). The role of buoyancy in the fate of ultra-high-pressure eclogite. *Sci. Rep.* 9. https://doi.org/10.1038/s41598-019-56475-y
- Christensen, N.I. & Mooney, W.D. (1995). Seismic velocity structure and composition of the continental crust: a global view. *JGR* 100(B6), 9761–9788. https://pubs.usgs.gov/publication/70210156
- Clift, P.D., Vannucchi, P. & Phipps Morgan, J. (2009). Crustal redistribution, crust–mantle recycling and Phanerozoic evolution of the continental crust. *Earth-Sci. Rev.* https://flore.unifi.it/bitstream/2158/375652/1/2009_Clift_Vann_JPM_Rev.pdf
- Cogley, J.G. (1984). Continental margins and the extent and number of the continents. *Rev. Geophys.* 22(2), 101–122. https://doi.org/10.1029/RG022i002p00101
- Cortial, Y., Peytavie, A., Galin, E. & Guérin, E. (2019). Procedural Tectonic Planets. *Computer Graphics Forum* 38(2), 1–11. https://doi.org/10.1111/cgf.13614 (abstract only; details via the Driftworld thesis below)
- Dewey, J.F. (1988). Extensional collapse of orogens. *Tectonics* 7(6), 1123–1139. https://doi.org/10.1029/TC007i006p01123
- Driftworld Tectonics documentation (re-implementation of Cortial et al. 2019). https://github.com/hecubah/driftworld-tectonics/blob/master/Doc/driftworld-tectonics.pdf (full text checked; secondary source)
- Ernst, W.G., Maruyama, S. & Wallis, S. (1997). Buoyancy-driven, rapid exhumation of ultrahigh-pressure metamorphosed continental crust. *PNAS* 94, 9532–9537. https://ui.adsabs.harvard.edu/abs/1997PNAS...94.9532E/abstract
- Eos feature, "Cratons, why are you still here?" https://eos.org/features/cratons-why-are-you-still-here (secondary; cites Lenardic & Moresi 1999, Paul & Ghosh 2020)
- Gerya, T.V. & Yuen, D.A. (2003). Characteristics-based marker-in-cell method with conservative finite-differences schemes for modeling geological flows with strongly variable transport properties. *PEPI* 140, 293–318. https://doi.org/10.1016/j.pepi.2003.09.006
- Jordan, T.H. (1978). Composition and development of the continental tectosphere. *Nature* 274, 544–548. https://doi.org/10.1038/274544a0
- Lee, C.-T.A., Luffi, P. & Chin, E.J. (2011). Building and destroying continental mantle. *Annu. Rev. Earth Planet. Sci.* 39, 59–90. https://doi.org/10.1146/annurev-earth-040610-133505 (via secondary summaries)
- Lenardic, A., Moresi, L.-N. & Mühlhaus, H. (2003). Longevity and stability of cratonic lithosphere: insights from numerical simulations of coupled mantle convection and continental tectonics. *JGR* 108(B6), 2303. https://doi.org/10.1029/2002JB001859
- McKenzie, D. (1978). Some remarks on the development of sedimentary basins. *EPSL* 40, 25–32. https://doi.org/10.1016/0012-821X(78)90071-7
- Mitchell, R.N. et al. (2021). The supercontinent cycle. *Nat. Rev. Earth Environ.* 2, 358–374. https://doi.org/10.1038/s43017-021-00160-0
- Scholl, D.W. & von Huene, R. (2009). Implications of estimated magmatic additions and recycling losses at the subduction zones of accretionary (non-collisional) and collisional (suturing) orogens. *GSL Spec. Publ.* 318. https://doi.org/10.1144/SP318.4
- Tommasi, A. & Vauchez, A. (2001). Continental rifting parallel to ancient collisional belts: an effect of the mechanical anisotropy of the lithospheric mantle. *EPSL* 185, 199–210. https://doi.org/10.1016/S0012-821X(00)00350-2 (DOI from memory, *verify*)
- North China Craton destruction and Paleo-Pacific slab: *Science China Earth Sciences* (2017). https://dx.doi.org/10.1007/s11430-017-9160-3
- EGU2013-11739 (microcontinent formation; Jan Mayen, Seychelles). https://meetingorganizer.copernicus.org/EGU2013/EGU2013-11739.pdf
