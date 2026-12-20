# R23: continental crust budget: thickening, recycling and steady state

Status: implemented on branch `feature/r23-collisional-thickening`, rebased on master after R18
(engine 0.16.0) as engine 0.16.1, PR base `master`. Research PR: not to be merged until the
owner reviews it.

Naming: the branch name says "collisional thickening", after R18's first label for the
largest thickening flux. §3 shows that flux is not collisional: it is flat-slab far-field
shortening and arc growth at ocean–continent margins. This note is about the whole crust
budget.

## 1. Question

R18 (PR #8) built a continental mass ledger and found that the largest crust flux in long
histories is tectonic thickening (≈ 8 km³/yr), which the relaxation rule then deletes again.
Crust regrowth was only 15–20 % of erosion. Mean continental crust thickened from 35.4 to
37.8 km in 250 Myr (≈ 39–40 km over 1–3 Gyr). History sea level follows the rising
continents, so the ocean stays ≈ 1 km too deep (R8, PR #6). What drives the thickening? Does
Earth have a sink the model lacks? Can a simulated process hold the crust near a steady state?

## 2. Earth constraints

**Continental crust volume is close to steady.** Continental crust has had roughly its present
volume since ≈ 2.5–3 Ga. New crust made at arcs is balanced by crust returned to the mantle
(Armstrong 1981; Hawkesworth et al. 2010; Dhuime et al. 2012).

- **Additions.** Arc magmatism adds ≈ 2.5–3 km³/yr, of which continental arcs supply about
  half; plumes and oceanic plateaus add a few tenths more (Scholl & von Huene 2009; Clift et
  al. 2009). Scholl & von Huene's 2006 abstract argues that additions are at least ≈ 5 AU
  (1 AU = 1 km³/yr).
- **Losses at subduction zones.** Scholl & von Huene (2007, 2009) estimate ≈ 60 km³ per km of
  trench per Myr recycled at non-collisional margins, about 60 % of it by subduction erosion
  (≈ 36 km³/km/Myr). At collisional margins they estimate ≈ 115 km³/km/Myr, which they call
  far less secure. Their global total is ≈ 3.2 AU, rounded to ≈ 3 AU. Clift, Vannucchi & Morgan
  (2009) split it into ≈ 1.65 km³/yr of trench sediment and ≈ 1.3 km³/yr of eroded forearc
  basement. Subduction erosion acts on about three quarters of trench length (Clift &
  Vannucchi 2004).
- **Root foundering.** Lower crust below ≈ 40–50 km (≈ 1.2–1.5 GPa) turns to garnet
  pyroxenite or eclogite, which is denser than peridotite. Such roots drip or delaminate.
  Examples: arclogite foundering under the Sierra Nevada and the Andes (Kay & Kay 1993; Ducea
  2002; DeCelles et al. 2009). Hot roots go unstable within a few Myr (Jull & Kelemen 2001);
  dry granulite roots can stay metastable for tens of Myr.
- **Orogens stall and collapse.** Thickened crust spreads under its own weight. Orogens
  collapse by extension once they stand high (Dewey 1988), so plateaus stall near 65–75 km
  (Tibet, Altiplano). Old orogens keep only modest roots.
- **Crust thickness.** The mean continental crust is ≈ 35–41 km thick (Christensen & Mooney
  1995 ≈ 39 km; Rudnick & Gao 2003 ≈ 40 km). Collisional plateaus reach ≈ 70–80 km and
  stretched margins and rifts reach ≈ 20–30 km.
- **Flat slabs are rare and short-lived.** About 10 % of modern subduction is flat. Most flat
  slabs lie where a buoyant ridge or plateau is subducting (Peru: Nazca Ridge; central Chile:
  Juan Fernández Ridge; Gutscher et al. 2000). Young lithosphere alone rarely suffices (van
  Hunen et al. 2002). Episodes last ≈ 10–30 Myr; the Laramide lasted ≈ 80–50 Ma (Humphreys et
  al. 2003; Ramos & Folguera 2009).

## 3. What the model did (engine 0.14.1, before R18 and R23)

The R18 ledger was cherry-picked (commit `diag(R18)`; it overlaps PR #8) and extended:

- **Volume by stage.** Each step records the change in total continental crust volume by stage:
  plate motion, convergent growth, relaxation, area regulation, surface processes, crust loss,
  and plate events with resampling.
- **Gross fluxes.** Thickening is split into collision suture (≤ 3 cells), collision far field,
  continental arc, and flat-slab far field. Also recorded: crust created and drowned by area
  regulation, subduction erosion, foundering, and the share of ocean–continent margins over a
  flat slab.
- **Output.** `examples/longrun` prints all of these every interval, together with the
  excess thickness over the margin profile by crust type.

**Findings (terraforge, then four seeds):**

| Flux, mean of 1–3 Gyr (km³/yr) | 0.14.1 |
|---|---|
| Collision, suture + far field | **0.1–0.2** |
| Continental arc (hop ≤ 4, flat < 0.5) | 2.5–3.6 |
| Flat-slab far-field shortening | **5–9, rising over time** |
| Relaxation rule (removed) | 7–9 |
| Area regulation, net (drown 1.5–2.8, accrete 0.9–1.8) | −0.6 to −1.0 |
| Surface processes (rock eroded) | −1.3 to −1.9 |
| Plate motion and resampling | ≈ 0 |

- **"Collisional" thickening is not collisional.** Continent–continent collision adds only
  0.1–0.2 km³/yr. Most of the thickening flux is Andean-type: arcs add ≈ 3 km³/yr (close to
  Earth's magmatic addition) and flat-slab far-field shortening adds 5–9 km³/yr.
- **Half the margins are flat.** In the model 52 % of ocean–continent margin length is over a
  flat slab, against Earth's ≈ 10 %. The rule was `smoothstep(40 → 12 Myr)` of the youngest
  slab cell, and slabs at model margins are young. This is not an artifact of the youngest
  neighbour: the mean age of the neighbours, and the age two rings into the slab, give the same
  share.
- **Orogens spread.** Orogen-type crust grows from 15 % to 41 % of continental area by
  2 Gyr. It carries nearly all the excess thickness (≈ 15 km over the margin profile). Old
  belts are always "weak", so flat-slab and collision far fields re-thicken them. Cratons
  fall from 29 % to 14 % of continental area: interiors are converted into orogens.
- **The model has no sink for continental crust.** Crust is removed only by the relaxation
  rule (lower-crust flow, 250 Myr while any convergence lies within 8 cells), by erosion and
  by drowning. Subduction erosion, sediment subduction from the margin and root foundering are
  missing. (Sediment on oceanic crust already vanishes at trenches.)

## 4. Implementation (engine 0.16.1, on top of R18)

All changes are in `tectonics::sim` (`interact`, `lose_crust`, `spread_lower_crust`) and the
ledger. R18 (merged as 0.16.0) already stopped regrowing eroded inland crust and buries deep
cover; R23 adds the sinks, makes flat slabs Earth-like, and adds two shortening and flow
processes that keep interior relief once flat slabs are rare.

1. **Flat slabs need buoyancy and an advancing overriding plate.** A slab flattens if it is
   buoyant: the youngest slab cell is younger than 16 Myr (fully flat at 4 Myr), or the slab
   carries plume crust 9 → 16 km thick (oceanic plateaus and hotspot tracks, which the model
   already makes). It must also be overridden: the overriding plate's speed toward the
   trench over the mantle ramps the flat strength from 0 to 1 between 0 and 2 cm/yr
   (`FLAT_SLAB_ADVANCE_CM`). Convergence must still exceed 2–6 cm/yr. Buoyancy alone does
   not flatten a slab in models; trenchward motion of the upper plate does (van Hunen et al.
   2002, 2004; Manea et al. 2012). The Laramide and the Peruvian and Pampean flat slabs all sit
   under an upper plate moving trenchward. The model frame is the hotspot frame (hotspots are
   fixed in it), so plate velocities are absolute.
   - Flat share: 11.5 % of ocean–continent margin length over 1–3 Gyr (8 seeds, 8.9–13.8 %).
     Earth: ≈ 10 % (Gutscher et al. 2000). It was 52 % before R23 and 24–31 % in R23's
     first version, which had no upper-plate condition.
2. **Retroarc shortening.** Behind a normal steep-slab arc, an overriding plate moving
   toward the trench (0 → 3 cm/yr, `RETROARC_ADVANCE_CM`) shortens and thickens its crust
   3–7 cells inland. The profile is 0.02, 0.10, 0.16, 0.14, 0.08 km/Myr at 5 cm/yr
   convergence, peaking ≈ 550 km from the trench, in weak zones only, like the flat-slab far
   field. The arc keeps erupting. A retreating overriding plate builds no retroarc belt. On
   Earth, back-arc stress follows the upper plate's absolute motion: compression where it
   advances, extension where it retreats (Lallemand et al. 2005; Heuret & Lallemand 2005).
   The Andes, the Altiplano–Puna and the Subandean belt grew this way without a flat slab
   as South America moved west (Isacks 1988; Oncken et al. 2006; Schellart 2008; Capitanio et
   al. 2011). Before R23, the model's only inland shortening at ocean–continent margins was
   the flat slab, so flat slabs had to be common to build interior ranges.
3. **Lateral lower-crustal flow.** In active belts, half of the lower-crustal relaxation
   (the > 65 km collapse and the 250 Myr flow, `LATERAL_FLOW_SHARE = 0.5`) now moves into
   thinner continental neighbours of the same plate, in proportion to the thickness step,
   instead of leaving the model. Hot, thick lower crust flows down its pressure gradient and
   widens plateaus (Bird 1991; Clark & Royden 2000). Idle belts still collapse as R18
   calibrated them.
   - A share of 1.0 put terraforge's coast at 407 m in the relief gate; 0.5 passes all four
     seeds. The share stands in for how much of the thinning is lateral flow and how much
     is lost from the column (root foundering below 52 km is booked separately). It is a
     calibration, not a measured constant.
4. **Subduction erosion** (unchanged from R23's first version): 30 km³ per km of trench per
   Myr at 5 cm/yr, on the margin cell and the next one inland, only above the margin profile.
5. **Root foundering:** arc and orogen crust thicker than **52 km** (owner decision, between
   the 48 km first shipped and the 55 km tried) loses its excess with an e-folding time of
   65 Myr. The 52 km depth is ≈ 1.5 GPa, where garnet-rich lower crust becomes denser than
   peridotite (Jull & Kelemen 2001).

The ledger gains a `retro` flux. The arc, flat and retroarc parts of one cell's growth are
booked separately. The ledger, the stage budget and the flat share are diagnostics only.

## 5. Results (master 0.16.0 → 0.16.1)

### Long run (`examples/longrun`, history mesh, mean of the 1000–3000 Myr samples every 125 Myr)

| Seed | Crust (km) | Land mean (m) | Land ≥ 1 km | Sea level − ridge (m) | Fatness mean (min) | Flat share |
|---|---|---|---|---|---|---|
| terraforge | 38.2 → 37.7 | 882 → 806 | 23.9 → 23.5 % | 598 → 577 | 0.61 (0.52) → 0.62 (0.53) | 10.5 % |
| alpha | 39.0 → 37.8 | 891 → 828 | 25.1 → 24.6 % | 793 → 567 | 0.45 (0.33) → 0.56 (0.46) | 11.9 % |
| kepler | 39.6 → 37.5 | 1055 → 758 | 32.3 → 20.5 % | 665 → 596 | 0.51 (0.38) → 0.51 (0.40) | 10.2 % |
| beta | 38.9 → 37.2 | 1001 → 768 | 30.4 → 21.3 % | 600 → 547 | 0.56 (0.46) → 0.52 (0.43) | 8.9 % |
| gamma | 38.9 → 36.9 | 947 → 723 | 26.0 → 19.6 % | 762 → 539 | 0.48 (0.43) → 0.53 (0.43) | 10.9 % |
| delta | 39.3 → 38.0 | 1051 → 884 | 32.2 → 27.4 % | 581 → 480 | 0.52 (0.44) → 0.60 (0.52) | 13.8 % |
| omega | 38.5 → 37.4 | 912 → 793 | 27.1 → 23.2 % | 609 → 501 | 0.61 (0.45) → 0.57 (0.47) | 12.7 % |
| zeta | 38.4 → 37.4 | 955 → 748 | 28.8 → 21.3 % | 508 → 563 | 0.55 (0.46) → 0.57 (0.42) | 12.8 % |
| **mean** | **38.8 → 37.5** | **962 → 788** | **28.2 → 22.7 %** | **640 → 546** | **0.54 (0.33) → 0.56 (0.40)** | **11.5 %** |

Earth: mean land 790 m and 25.5 % of land ≥ 1 km on the same mesh (ETOPO1, R7); mean
continental crust ≈ 35–41 km; flat slabs ≈ 10 %. Master overshoots land by ≈ 170 m and
2.7 points. 0.16.1 matches the mean and is 2.8 points low on land ≥ 1 km. The history's mean
ocean floor is unchanged (−4621 → −4629 m).

Ledger, mean of 1–3 Gyr over 8 seeds, km³/yr:

| Term | Value |
|---|---|
| Arc | 7.3 |
| Flat slab | 1.1 |
| Retroarc | 0.56 |
| Collision, suture + far field | 0.14 |
| Relaxation stage, net of lateral flow | −4.3 to −5.7 |
| Subduction erosion | 1.25 |
| Foundering | 0.91 |
| Area regulation, net (accrete 1.7, drown 2.4) | −0.6 to −1.0 |
| Surface processes | −1.5 to −2.3 |
| **Net change of continental volume** | **−0.03 to +0.16 (steady)** |

Subduction erosion plus foundering return ≈ 2.2 km³/yr to the mantle, close to Earth's
≈ 3 AU (Scholl & von Huene 2009). The model's "arc" term includes tectonic shortening at
the arc. That is redistribution on Earth, but the model, with fixed continental area, books
it as growth, so it exceeds Earth's ≈ 2.5–3 km³/yr of magmatic addition.

### Relief gate, 400 Myr (`PREVIEW_TERRAIN_ONLY=1 preview`, first `[profile]` line)

| Seed | 0–100 km | 300–700 km | Land ≥ 2000 m | Peak | Crust | Interior ≥ 1500 m |
|---|---|---|---|---|---|---|
| terraforge | 273 → 332 m | 1085 → 869 m | 7.8 → 5.8 % | 8868 → 6649 m | 39.0 → 38.2 km | 6.0 → 2.3 % |
| alpha | 264 → 306 m | 1231 → 703 m | 8.9 → 4.6 % | 8863 → 7458 m | 38.5 → 37.5 km | 7.5 → 0.8 % |
| kepler | 254 → 280 m | 805 → 705 m | 5.0 → 5.3 % | 7902 → 8481 m | 38.4 → 38.6 km | 4.1 → 2.6 % |
| beta | 339 → 348 m | 1194 → 1071 m | 10.2 → 9.8 % | 7874 → 7536 m | 39.4 → 38.9 km | 6.4 → 5.3 % |

All four seeds pass: coast 250–350 m, land ≥ 2000 m ≤ 15 %, peaks 6–9 km, interior above the
coast. `continent_shape` passes. The finished maps (full `preview`, `[final]`) have land
≥ 2000 m of 5.2, 3.4, 4.6 and 8.6 % (master 6.7, 8.2, 4.3, 9.2 %) and peaks of 5669, 5482,
7139 and 6403 m (master 6351, 6840, 6841, 6112 m).

Intermediate steps, gate on the same seeds:
- Flat-slab condition alone, without retroarc or lateral flow: coasts 354, 230, 199 and
  360 m, all four fail; interior ≥ 1500 m 1.0–2.2 %.
- Adding retroarc: beta's coast is 390–400 m.
- Lateral-flow share 1.0: terraforge's coast is 407 m.

### R7 scorecard (standard quality, 4 seeds)

| Snapshot | Aggregate (mean) | terraforge | alpha | kepler | beta |
|---|---|---|---|---|---|
| 400 Myr | 0.871 → 0.824 | 0.835 → 0.847 | 0.905 → 0.762 | 0.850 → 0.801 | 0.894 → 0.887 |
| 2000 Myr | 0.828 → 0.846 | 0.869 → 0.798 | 0.829 → 0.914 | 0.847 → 0.790 | 0.766 → 0.882 |

| Metric, mean of 4 seeds | 400 Myr | 2000 Myr | Earth |
|---|---|---|---|
| Mean land | 669 → 591 m | 906 → 693 m | 790 m |
| Land ≥ 1 km | 16.2 → 13.4 % | 26.9 → 19.5 % | 25.5 % |
| Land ≥ 3 km | 3.1 → 1.8 % | 5.8 → 2.1 % | 4.85 % |
| Elevation 0–150 km from coast | 371 → 387 m | 458 → 374 m | 333 m |
| Elevation > 500 km from coast | 607 → 518 m | 845 → 639 m | 1018 m |
| Mean ocean depth | 4836 → 4857 m | 4881 → 4826 m | 3689 m |

## 6. Interpretation and limits

- **Crust budget.** The continental crust is now in steady state over Gyr, with Earth-like
  recycling (≈ 2.2 km³/yr) and an Earth-like flat-slab share. Long-run land matches Earth's
  mean (788 vs 790 m), and continents stay as compact as before or more so (min fatness
  0.33 → 0.40).
- **Interior relief at 400 Myr is still short.** Before R23, half the margins were flat and
  their 8-cell far field built the interior ranges of young worlds. Retroarc shortening and
  lateral flow restore part of that through the right mechanisms. Interior land ≥ 1500 m is
  still 0.8–5.3 % against master's 4.1–7.5 %. The 400 Myr aggregate falls (0.871 → 0.824),
  mostly on alpha through land ≥ 2–3 km and W₁ land. The 2000 Myr aggregate rises
  (0.828 → 0.846).
  - Earth's deep interiors (> 500 km from the coast, 1018 m) are high mainly through
    collisional plateaus (Tibet, Iran), dynamic topography (African superswell) and the
    Antarctic ice sheet. The model is low there before and after R23 (607 → 518 m).
  - The next process to add is mantle-driven dynamic topography under continents (R9's
    design notes are on master). Collisions are also short in the model, ≈ 0.14 km³/yr
    against Earth's several km³/yr from India–Asia alone: plates suture after ≈ 20 cells of
    contact, so indentation stops early. Lengthening it would change plate reorganization,
    which R24 owns, so it is left for after R24.
- **The relief gate's coastal mean is chaotic.** Variants move single seeds by ±50–100 m
  with no consistent sign (§5, intermediate steps). The chosen constants pass all four
  seeds, but neighbouring variants do not.
- **Ocean depth and sea level (R8 and R24, PR #16).** Thinner continental crust lowers the
  history sea-level offset by ≈ 95 m (640 → 546 m, 8 seeds); the mean ocean floor does not
  move. As found in R23's first version, the offset follows `margin_target` and the
  sediment lift, because the area-pinned sea level cuts the continents on the margin ramp.
  R23 does not touch the margin profile, the sea-level solve, the ridge or ocean-floor
  subsidence, so it does not work against PR #16's ocean-depth fix.
  - PR #16 changes plate motions and ocean-floor production. The flat-slab and retroarc
    conditions read the overriding plate's absolute velocity and the slab age, so after #16
    merges the flat share (11.5 %) and the retroarc strength should be re-measured.
  - The two PRs edit different parts of `tectonics/sim.rs` (R24: advection and isostasy;
    R23: `interact`, crust loss, relaxation). Merge conflicts should be small.
- **Not addressed.**
  - Back-arc extension under retreating upper plates (Lallemand et al. 2005), the
    counterpart of retroarc shortening.
  - Collisional-margin losses (Scholl & von Huene's ≈ 115 km³/km/Myr): collisions are rare
    in the ledger.
  - Cratons are still converted to orogens over Gyr. Old belts stay weak.

## 7. References

- Armstrong, R. L. (1981). Radiogenic isotopes: the case for crustal recycling on a
  near-steady-state no-continental-growth Earth. *Phil. Trans. R. Soc. A* 301.
- Christensen, N. I. & Mooney, W. D. (1995). Seismic velocity structure and composition of the
  continental crust. *JGR* 100.
- Clift, P. D. & Vannucchi, P. (2004). Controls on tectonic accretion versus erosion in
  subduction zones. *Rev. Geophys.* 42.
- Clift, P. D., Vannucchi, P. & Morgan, J. P. (2009). Crustal redistribution, crust–mantle
  recycling and Phanerozoic evolution of the continental crust. *Earth-Sci. Rev.* 97.
- DeCelles, P. G., Ducea, M. N., Kapp, P. & Zandt, G. (2009). Cyclicity in Cordilleran
  orogenic systems. *Nature Geosci.* 2.
- Dewey, J. F. (1988). Extensional collapse of orogens. *Tectonics* 7.
- Dhuime, B., Hawkesworth, C. J., Cawood, P. A. & Storey, C. D. (2012). A change in the
  geodynamics of continental growth 3 billion years ago. *Science* 335.
- Ducea, M. N. (2002). Constraints on the bulk composition and root foundering rates of
  continental arcs. *JGR* 107.
- Gutscher, M.-A., Spakman, W., Bijwaard, H. & Engdahl, E. R. (2000). Geodynamics of flat
  subduction. *Tectonics* 19.
- Hawkesworth, C. J. et al. (2010). The generation and evolution of the continental crust.
  *J. Geol. Soc.* 167.
- Humphreys, E. et al. (2003). How Laramide-age hydration of North American lithosphere by
  the Farallon slab controlled subsequent activity in the western United States. *Int. Geol.
  Rev.* 45.
- Bird, P. (1991). Lateral extrusion of lower crust from under high topography in the
  isostatic limit. *JGR* 96.
- Capitanio, F. A., Faccenna, C., Zlotnik, S. & Stegman, D. R. (2011). Subduction dynamics
  and the origin of Andean orogeny and the Bolivian orocline. *Nature* 480.
- Clark, M. K. & Royden, L. H. (2000). Topographic ooze: building the eastern margin of
  Tibet by lower crustal flow. *Geology* 28.
- Heuret, A. & Lallemand, S. (2005). Plate motions, slab dynamics and back-arc deformation.
  *Phys. Earth Planet. Inter.* 149.
- Isacks, B. L. (1988). Uplift of the central Andean plateau and bending of the Bolivian
  orocline. *JGR* 93.
- Jull, M. & Kelemen, P. B. (2001). On the conditions for lower crustal convective
  instability. *JGR* 106.
- Kay, R. W. & Kay, S. M. (1993). Delamination and delamination magmatism. *Tectonophysics*
  219.
- Lallemand, S., Heuret, A. & Boutelier, D. (2005). On the relationships between slab dip,
  back-arc stress, upper plate absolute motion, and crustal nature in subduction zones.
  *Geochem. Geophys. Geosyst.* 6.
- Manea, V. C., Pérez-Gussinyé, M. & Manea, M. (2012). Chilean flat slab subduction
  controlled by overriding plate thickness and trench rollback. *Geology* 40.
- Oncken, O. et al. (2006). Deformation of the central Andean upper plate system: facts,
  fiction, and constraints for plateau models. In *The Andes*, Springer.
- Ramos, V. A. & Folguera, A. (2009). Andean flat-slab subduction through time. *Geol. Soc.
  Spec. Publ.* 327.
- Rudnick, R. L. & Gao, S. (2003). Composition of the continental crust. *Treatise on
  Geochemistry* 3.
- Schellart, W. P. (2008). Overriding plate shortening and extension above subduction
  zones: a parametric study to explain formation of the Andes Mountains. *GSA Bull.* 120.
- Scholl, D. W. & von Huene, R. (2007). Crustal recycling at modern subduction zones applied to
  the past. *GSA Memoir* 200.
- Scholl, D. W. & von Huene, R. (2009). Implications of estimated magmatic additions and
  recycling losses at the subduction zones of accretionary (non-collisional) and collisional
  (suturing) orogens. *Geol. Soc. Spec. Publ.* 318, 105–125.
- van Hunen, J., van den Berg, A. P. & Vlaar, N. J. (2002). On the role of subducting oceanic
  plateaus in the development of shallow flat subduction. *Tectonophysics* 352.
- van Hunen, J., van den Berg, A. P. & Vlaar, N. J. (2004). Various mechanisms to induce
  present-day shallow flat subduction and implications for the younger Earth.
  *Phys. Earth Planet. Inter.* 146.
