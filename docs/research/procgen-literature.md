# Procedural planet and terrain generation: what we can adopt

Research note (no code changes). It covers the computer-graphics literature and worldbuilding
tools for planetary and terrain generation, and what each would add to the Terracana pipeline.
It gives special attention to **keeping continents coherent over Gyr-long histories**, because
of the >1000 Myr "spaghetti continent" problem.

**What we do today.** SPEC §6.2 calls the tectonics a simplified Cortial et al. 2019:
- rigid plates with Euler poles and Δt = 2 Myr;
- each step every Draft cell copies, by nearest neighbour, the crust of the reference cell
  found by inverse-rotating its position since the last "resample";
- gaps become new ocean crust, or rift on continental crust (−1.5 km/Myr, min 15 km);
- in overlaps the most buoyant crust wins and the other is lost, with partial merging for
  continent–continent.

Deep-time surface evolution (implicit stream power n = 2, diffusion, sediment routing, wave
planation, isostasy) runs every step on the Draft mesh. Phase F runs FastScape-style stream
power at Standard. On-demand detail tiles at 4 km → 1 km → 250 m use steady-state stream
power with stochastic D-inf (Cordonnier 2016 / Schott 2023 style).

---

## 1. Cortial et al. 2019, *Procedural Tectonic Planets* (CGF 38(2), Eurographics)

Source read in full:
[author PDF](https://perso.liris.cnrs.fr/eric.galin/Articles/2019-planets.pdf),
DOI [10.1111/cgf.13614](https://doi.org/10.1111/cgf.13614).

### 1.1 Crust model

Each plate P is a **spherical triangulation of sample points that moves with the plate**.
Values between samples come from barycentric interpolation. Per-sample attributes (their
Table 1):
- crust type x_C (oceanic / continental);
- thickness e and elevation z;
- for oceanic crust: age a_o and local ridge direction r;
- for continental crust: orogeny age a_c, orogeny type o (Andean or Himalayan) and local
  fold direction f.

A **terrane** R is *any connected region of continental crust* inside a plate, from an
island up to a whole continent. Terranes are the unit that resists subduction and is
transferred between plates.

### 1.2 Operators (constants from their Appendix A)

**Timestep and plates.**
- Δt = 2 Myr; R = 6370 km.
- Initial plates are spherical Voronoi cells of random centroids, with noise-warped
  geodesic distance.
- Plate motion is a rotation about axis w with angular speed ω: s(p) = ω w × p.

**Subduction.** It is continuous. In ocean–ocean subduction the older plate goes under;
oceanic crust always goes under continental crust; continent–continent starts as forced
subduction and evolves into collision. Uplift of the overriding plate:

  u_j(p) = u₀ · f(d(p)) · g(v(p)) · h(z̃_i(p)), with z_j(t+Δt) = z_j + u_j Δt
- u₀ = 0.6 mm/yr.
- f(d) is a piecewise cubic. It peaks at a control distance and falls to 0 at the
  subduction distance **r_s = 1800 km**.
- g(v) = v/v₀ with v₀ = 100 mm/yr.
- h(z̃) = z̃², where z̃ = (z − z_t)/(z_c − z_t), z_t = −10 km and z_c = 10 km. So subducting
  *high* crust (plateaus, island arcs) deforms the upper plate much more than abyssal floor.
- The fold direction is updated from the relative velocity.
- **Slab pull:** the subducting plate's rotation axis is nudged toward its subduction
  front, w_i += ε Σ_k (c_i × q_k)/‖c_i × q_k‖ Δt over front samples q_k. Long fronts
  therefore steer plates.

**Continental collision.** A **discrete event**.
- It fires when two continental triangles intersect and the interpenetration exceeds
  **300 km**.
- The terrane R detaches from its plate and is **re-attached to the collided plate**. Its
  samples change owner; nothing is deleted.
- The elevation surge is Δz(p) = Δ_c · A · f̂(d(p,R)/r), with f̂(x) = (1 − x²)², compact
  support, and Δ_c = 1.3 × 10⁻⁵ km⁻¹.
- The influence radius grows with relative speed and terrane area through a power law in
  v(q)/v₀ and A/A₀. Its maximum is r_c = 4200 km. A₀ is the mean initial plate area. The
  exact exponent did not survive PDF text extraction; check the typeset paper.
- New fold directions are radial from the terrane centroid.

**Oceanic crust generation.**
- New samples between diverging plates.
- Elevation z = α z̄ + (1 − α) z_ridge, where α = d_ridge/(d_ridge + d_plate). z̄ is
  interpolated from the plate borders; z_ridge is a template profile from z_r = −1 km at
  the ridge to z_a = −6 km on abyssal plains.
- The ridge direction is recorded for the transform-fault noise used later.

**Plate rifting.** A discrete Poisson event:
- P = λ e^(−λ), with λ = λ₀ f(x_P) A/A₀, where f is a function of the plate's continental
  fraction.
- The plate splits into n ∈ [2, 4] Voronoi sub-plates around random centroids, with warped
  boundaries and random diverging motions.

**Erosion and damping.** Per step:
- continental erosion z −= (z/z_c) ε_c Δt with ε_c = 0.03 mm/yr. Only 60 m per 2 Myr at
  10 km elevation;
- oceanic damping z −= (1 − z/z_t) ε_o Δt with ε_o = 0.04 mm/yr;
- trench sediment fill z += ε_t Δt with ε_t = 0.3 mm/yr;
- then low-frequency noise.

### 1.3 Resampling (the key to their continental coherence)

They do not remesh every step. Plates move as rigid triangulations, and a **global resample
happens only every 10–60 steps (20–120 Myr), depending on the maximum plate speed**. At a
resample:
- samples between diverging plates get oceanic-generation values;
- every other sample takes **barycentric interpolation** of the plate triangle it falls
  in;
- plates are rebuilt by partitioning the global triangulation by sample assignment.

Oceanic crust generation and rifting are also run only every 20–120 Myr, because they are
the most expensive operators.

Consequences for continental shape:
1. **Between resamples, continents are carried exactly.** A rigid rotation of a mesh
   accumulates no interpolation error.
2. **Interpolation error enters only 1/10–1/60 as often** as in a per-step scheme. When it
   does, it is barycentric (linear), not nearest-neighbour.
3. **Collision transfers continental crust; it never deletes it.** Continental area is
   conserved except where it is explicitly eroded.

Caveats:
- Their demos run a few hundred Myr. "Realistic planets are obtained after a few hundred
  iterations, ≈ 250 My." The paper does not show Gyr-scale shape stability.
- The geologist they consulted flagged several problems: too many forced subductions,
  rifting that "tears" instead of breaking, no passive margins or shallow continental
  shelves, and no hotspots. (We already model margins and hotspots.)

### 1.4 Amplification and timings

**Amplification.**
- Oceans: procedural. 3D Gabor noise oriented by the ridge direction r and accentuated on
  young crust, giving transform faults, plus high-frequency gradient noise.
- Continents: exemplar-based. Blended heightfield primitives (Génevaux 2015) taken from 19
  SRTM90 sets (7 Himalayan, 11 Andean, 6 old-mountain), chosen by terrain type
  (orogeny type / age → Andean, Himalayan, old mountains, plains) and rotated to the fold
  direction f.
- Output resolution ≈ 100 m.

**Timings** (i7-6700K; Table 2; 40 plates, 30 % land; seconds per step):

| Resolution | 102 km | 78 km | 50 km | 35 km |
|---|---|---|---|---|
| Samples | 60k | 100k | 250k | 500k |
| Subduction + collision + elevation | 0.19 | 0.28 | 1.24 | 1.90 |
| Oceanic crust (periodic) | 0.58 | 1.22 | 3.58 | 13.10 |
| Rifting (periodic) | 0.23 | 0.21 | 1.50 | 7.70 |

Our Draft mesh (40,962 cells, ≈ 110 km) is comparable to their 102 km column. Our whole
history must run in < 15 s for 200–1500 steps, so we are already about 10–100× faster per
step. Any adopted operator must stay O(N) and cheap.

**Adoptable now:**
- (a) terrane transfer instead of deletion;
- (b) barycentric interpolation and less frequent resets of the reference frame;
- (c) the h(z̃) = z̃² term, so subducting plateaus and arcs cause stronger upper-plate
  deformation (we have flat slabs, but not this buoyant-feature coupling);
- (d) slab-pull axis steering (we have force-driven motion; compare);
- (e) ridge-direction-oriented Gabor noise for seafloor fabric at Standard and detail.

## 2. Tectonics.js (davidson16807): lessons on crust transfer

Blog: [Version 2.0 post](https://davidson16807.github.io/tectonics.js/2017/09/16/version2.html),
[about](https://davidson16807.github.io/tectonics.js/blog).

**v1.0** kept a **per-plate grid of rock-column objects** and moved columns between plate
grids during continental collisions. The author describes this as error-prone. Collision
detection caused "missing crust, island arcs, and crumpled continents". That is our
spaghetti symptom class.

**v2.0** stores crust as **global structure-of-arrays rasters** (thickness, density, age) on
one mesh:
- plates are **bit masks** found by segmentation;
- crust is created and destroyed **only at plate boundaries**, using **binary morphology**
  ("margin" and "padding" operations);
- plate segmentation does repeated flood fill on an asthenosphere velocity field. That
  field is the gradient of a diffused "subductability" field (old dense ocean crust),
  compared by cosine similarity, followed by **binary morphology to round plate borders**;
- each plate's angular velocity is the mask-weighted average, so plates stay rigid.

Oceanic crust ages, densifies and founders past a threshold. Erosion is a Laplacian of
max(displacement, sea level) × rate.

**Take-aways for us:**
1. **Restrict destruction to a boundary band.** Continental crust should only change state
   at plate margins. Interior cells of a plate should be bit-exact copies of their
   reference.
2. **Morphological cleanup of masks is a cheap shape regulariser.** One opening/closing on
   the continental mask after each reset removes one-cell filaments and fills pinholes.
   On a Voronoi mesh: erode = cells all of whose neighbours are in the mask; dilate = any
   neighbour.
3. Deriving plates from a velocity field gives emergent, irregular plates. We already have
   irregular force-driven motion.

**Licence:** CC BY 4.0 (blog statement). Ideas only; no code reuse planned.

## 3. Erosion and uplift literature

### 3.1 Cordonnier et al. 2016, *Large Scale Terrain Generation from Tectonic Uplift and Fluvial Erosion* (CGF 35(2), 165–175)

[PDF](https://www.cs.purdue.edu/homes/bbenes/papers/Cordonier16CGF.pdf).

**Method.**
- Stream power ∂h/∂t = u − k A^m s^n, with **n = 1, m = 0.5**.
- Runs on a **random Poisson-disk planar graph**, not a grid: Delaunay connectivity, each
  node with its Voronoi area.
- Builds the receiver tree, then computes the drainage area by a reverse BFS in O(N).
- Implicit update solved root-to-leaves:
  h_i(t+Δt) = [h_i + Δt(u_i + k A_i^m h_j(t+Δt)/‖p_i−p_j‖)] / (1 + k A_i^m Δt/‖p_i−p_j‖).
- **Lake overflow:** lakes are abstracted as nodes of a lake graph connected by passes,
  then a minimum-pass spanning tree. O(N + M log M), instead of O(N√N) for the optional
  Braun–Willett lake step.

**Parameters.**
- Domain 50 × 50 km.
- Max uplift U = 5.0 × 10⁻⁴ m/yr.
- k = 5.61 × 10⁻⁷ yr⁻¹, so peaks reach ≈ 2000 m.
- Δt = 2.5 × 10⁵ yr.
- Convergence in ≈ 200 steps.

**Timings** (per step / to convergence): 10k nodes 0.031 s / 6.4 s; 40k nodes 0.177 s /
35 s; 160k nodes 1.27 s / 252 s.

**Relevance.** We already use this approach, on the Draft history graph and in detail
tiles. Their lake-graph pass is an alternative to Priority-Flood plus least-cost breaching
for lake outlets.

### 3.2 Cordonnier et al. 2017, *Authoring Landscapes by Combining Ecosystem and Terrain Erosion Simulation* (ACM TOG 36(4), 134)

Cited in Cortial et al. Couples vegetation growth with erosion: vegetation stabilises
slopes and debris kills vegetation. It is layered (bedrock, sediment, humus).

**Adds:** vegetation-dependent erodibility in the detail tiers. NPP from §6.9 could reduce
hillslope diffusivity and channel K, which gives forested vs bare badland contrasts.
**Tier:** detail (≤ 1 km). **Cost:** low if reduced to an NPP-dependent K multiplier.

### 3.3 Cordonnier et al. 2018, *Sculpting Mountains: Interactive Terrain Modeling Based on Subsurface Geology* (IEEE TVCG 24(5), 1756–1769)

[PDF](https://www.cs.purdue.edu/homes/bbenes/papers/Cordonnier18TVCG.pdf).

**Model.**
- Plate collision is **volume-preserving** (incompressible) crustal thickening, which
  gives isostatic uplift.
- A coarse uplift map u₀ is refined by a **thin-sheet multi-layer folding model**. Fold
  wavelength depends on stratigraphy (thick competent layers made of 1–10 sublayers of
  different resistance).
- Erosion and uplift run jointly, and folded strata are rendered on eroded cliffs.

**Adds:**
- (a) **volume conservation in collision.** Overlapping continental crust should become
  thickness, not be lost. This applies directly to spaghetti;
- (b) fold-oriented ridges and valleys inside orogens at detail tiers, driven by our
  existing 6-unit stratigraphy and the collision direction.

**Tier:** (a) Draft history; (b) 4 km–250 m.

### 3.4 Schott et al. 2023, *Large-scale Terrain Authoring through Interactive Erosion Simulation* (ACM TOG 42(5), 162)

[Project page](https://h-schott.github.io/p/uplift); DOI [10.1145/3592787](https://doi.org/10.1145/3592787);
code at [github.com/H-Schott/StreamPowerErosion](https://github.com/H-Schott/StreamPowerErosion).

**Idea.**
- Author in the **uplift domain**: the user paints uplift and stream power erosion runs
  continuously.
- Uses a fast *approximate* drainage area and flow routing, which makes it interactive
  (GPU).
- Tools: copy-paste, warp (folds/faults), point and curve elevation constraints.
- **Inverse modelling:** reconstruct uplift from an input DEM. It also supports
  hydrologically consistent blending of patches.

**Relevance.**
- We already use this approach for detail tiles.
- Inverse uplift would let a *user-edited* elevation (or the coarse Standard elevation) be
  turned into an uplift field. Erosion at detail scale would then reproduce the coarse
  shape with consistent drainage, so rivers follow carved valleys by construction.
- Patch blending addresses seams between detail patches.

### 3.5 Tzathas, Gailleton, Steer & Cordonnier 2024, *Physically-based Analytical Erosion for fast Terrain Generation* (CGF 43(2), Eurographics)

[EG digital library](https://diglib.eg.org/handle/10.1111/cgf15033); DOI 10.1111/cgf.15033.

**Idea.** Use **analytical solutions of the stream power law** to get terrain at a given
time t from an initial terrain and an uplift map. The result shows the transient from
early erosion to the uplift–erosion steady state without time stepping. It is procedural
(evaluate at t) and physically consistent.

**Relevance.**
- At steady state with n = 1, slope = (U/K)^(1/n) A^(−m/n). Elevation is then an
  integral along the flow path from the outlet, which costs **one pass over the receiver
  tree**.
- For our detail cascade (already "steady-state stream power") this is the principled
  formulation. The transient version lets young orogens (small t since uplift onset,
  which we track as `uplift_recent_m` and orogeny age) look less mature than old ones.
- **Cost:** O(N) per tile, which is cheaper than iterating.
- **Caveat:** I could not fetch the full text (403), so the exact handling of n ≠ 1,
  knickpoint propagation and drainage-area changes over time is not verified here. Read
  the paper before implementing.

### 3.6 Génevaux et al. 2013, *Terrain Generation Using Procedural Models Based on Hydrology* (ACM TOG 32(4), 143)

Cited in Cortial et al.; already in SPEC §15.

**Idea.** Build the **river network first**, from the coastline and a user sketch, by
geometric graph growth with Horton/Strahler-consistent branching. Then build terrain from
primitives along rivers (valley cross-sections by river class) and ridges in between, so
the terrain is hydrologically correct by construction.

**Relevance.** Answers "rivers follow carved valleys" at detail tiers:
- take the Standard river graph, which comes from flow routing, as the skeleton;
- place valley primitives (V or U shape, floodplain width ∝ Q^0.5) along it;
- fill inter-fluves with ridge primitives;
- use Schott/Tzathas erosion for the rest.

**Tier:** 4 km–250 m. **Cost:** primitive evaluation per pixel, O(pixels × nearby
primitives).

### 3.7 Galin et al. 2019, *A Review of Digital Terrain Modeling* (CGF 38(2), 553–577, Eurographics STAR)

[PDF](https://www.cs.purdue.edu/homes/bbenes/papers/Galin19CGF.pdf); DOI [10.1111/cgf.13657](https://doi.org/10.1111/cgf.13657).

**Content.**
- Taxonomy: procedural, physically-based (erosion, land formation) and example-based.
- Comparison criteria: landform variety, perceptual and geomorphological realism, scale,
  and control.
- Open problems: global consistency across scales, validation, and planet-scale
  hydrology.

**Use:** a checklist for our tiers. The STAR's call for quantitative geomorphological
validation is what `validation-stats.md` proposes, as an Earth-likeness scorecard.

### 3.8 Glaciers: Argudo et al. 2020; Cordonnier et al. 2023

- **Argudo, Galin, Peytavie, Paris, Guérin 2020**, *Simulation, Modeling and Authoring of
  Glaciers* (ACM TOG, SIGGRAPH Asia) ([PDF](https://perso.liris.cnrs.fr/egalin/Articles/2020-glaciers.pdf),
  [HAL](https://hal.archives-ouvertes.fr/hal-02929531)).
  - Interactive glacier simulation over hundreds of years under a user climate (an ice
    flow model).
  - Crevasses and moraines are added by procedural rules.
- **Cordonnier et al. 2023**, *Forming Terrains by Glacial Erosion* (ACM TOG)
  ([PDF](https://www.cs.purdue.edu/homes/bbenes/papers/Cordonnier23ToG.pdf)). A physically
  based glacial erosion model that builds on the 2020 work.
- **Relevance.** At detail tiers in formerly glaciated terrain (our ice-sheet/LGM history
  in §6.7/§6.8), run a short glacial erosion pass. Erosion proportional to sliding speed
  gives U-valleys, overdeepenings, cirques and fjords. Today this is a 3× buzzsaw factor
  at Standard.
- **Cost:** ice-flow solves are iterative. Likely 100s of ms per 1 km tile. Only for
  glaciated tiles.

### 3.9 Argudo et al. 2019, *Orometry-based Terrain Analysis and Synthesis* (ACM TOG, SIGGRAPH Asia)

[PDF](https://people.cs.uct.ac.za/~jgain/wp-content/papercite-data/pdf/argudo2019.pdf).

**Idea.**
- Represent mountain ranges by the **peak–saddle graph** with prominence and isolation.
- Classify ranges with sparse orometric metrics.
- Synthesize a peak/saddle graph from a coarse elevation map, then a continuous terrain.

**Relevance.**
- (a) **Validation:** peak prominence and isolation distributions of our orogens against
  real ranges (by orogen type) are scale-robust metrics for the scorecard.
- (b) **Labels:** prominent peaks give named summits.
- (c) Synthesis of peaks at detail tiers.

**Cost:** the peak/saddle graph is O(N log N), from a union-find on sorted heights.

### 3.10 Paris et al. 2019, *Desertscape Simulation* (CGF 38(7), 47–55, Pacific Graphics)

DOI [10.1111/cgf.13815](https://doi.org/10.1111/cgf.13815); [project page](https://perso.liris.cnrs.fr/aparis/public_html/projects/paris2019_Deserts.html).

**Idea.**
- Compute a relief-aware surface wind field.
- Simulate sand transport (saltation, reptation, avalanching), which yields barchans,
  longitudinal and anchored dunes.
- Model bedrock abrasion (yardangs).

**Relevance.** Detail tiers in BW climates: ergs placed in sand sinks of our sediment
routing (loose sand lithology from §6.2 stratigraphy), and dune type chosen by wind
variability and sand supply from monthly winds. **Cost:** cellular, iterative; cheap at
250 m tiles if limited to erg masks.

### 3.11 Guérin et al. 2016 / 2017: sparse primitives and cGAN amplification

- **Guérin, Digne, Galin, Peytavie 2016**, *Sparse Representation of Terrains for
  Procedural Modeling*, CGF 35(2), 177–187. A dictionary of feature-rich radial
  primitives, learned from exemplars and blended.
- **Guérin et al. 2017**, *Interactive Example-Based Terrain Authoring with Conditional
  GANs*, ACM TOG 36(6), 228. Sketch-to-terrain via cGAN.
- (Both cited in Cortial et al.)
- **Relevance:** limited. Both need **real DEM exemplars**, which conflicts with SPEC §14
  #5 (no third-party data in generation). They are viable only if trained on *our own*
  high-quality erosion output, i.e. learning a fast amplifier of our slow detail cascade.
  That is a research project, not a feature.

### 3.12 Peytavie, Cortial et al. 2020, *Real-time Hyper-amplification of Planets* (Visual Computer 36)

DOI [10.1007/s00371-020-01923-4](https://doi.org/10.1007/s00371-020-01923-4).

**Idea.** From low-resolution control maps (for example a tectonic-sim output), apply
**subdivision rules that keep hydrological consistency** to get a high-resolution planet
in real time on the GPU.

**Relevance.** Directly relevant to Tier B tiles and "saving computed detail". If
amplification is a deterministic subdivision with consistent drainage, a tile at any zoom
is a pure function of its parent. Nothing needs storing, and rivers continue across
levels. The full paper should be read for the specific rules.

## 4. Geoscience modelling tools

| Tool | What it is | What we can adopt | Licence |
|---|---|---|---|
| **GPlates / pyGPlates / GPlately** ([GPlately paper, Mather et al., Geosci. Data J., doi:10.1002/gdj3.185](https://doi.org/10.1002/gdj3.185); [repo](https://github.com/GPlates/gplately)) | Kinematic plate reconstruction: finite rotations, continuously closing plate polygons, reconstruction of points/rasters, plate velocities, trench/ridge lengths per Myr | (a) **Conventions:** rotation files of stage poles and closed topological plate polygons, as a clean format for our history. (b) **Export:** write our plate history as a `.rot` rotation model plus plate polygons, so users can open generated worlds in GPlates. (c) **Diagnostics:** total ridge and trench length per Myr as history sanity metrics | GPlates GPL-2; GPlately GPL-2 (check). Format and idea reuse only |
| **goSPL** (Salles et al. 2023, *Science* 379, doi:10.1126/science.add2541; [docs](https://gospl.readthedocs.io/)) | Parallel finite-volume global landscape evolution model on an unstructured sphere mesh; 100 Myr of Earth at ≈ 10 km, 1 Myr frames, driven by paleogeography and precipitation | Validates our approach (global LEM on a sphere mesh driven by a plate history). Reference for multiple-flow sediment routing and marine deposition at global scale | GPL-3 (check); ideas only |
| **Badlands** | Regional basin and landscape evolution (Salles) | Sediment, stratigraphy and delta formulations | GPL; ideas only |
| **FastScape / fastscapelib** (Braun & Willett 2013, doi:10.1016/j.geomorph.2012.10.008; [fastscapelib](https://github.com/fastscape-lem/fastscapelib)) | O(N) implicit stream power, flow routing, depression resolution, hillslope diffusion | Already our basis. fastscapelib is **GPL-3.0**, so do not link it; re-implement from the papers (as now) | GPL-3.0 |
| **Landlab** (Barnhart et al. 2020, ESurf 8, 379–397, [doi:10.5194/esurf-8-379-2020](https://doi.org/10.5194/esurf-8-379-2020)) | Modular Python toolkit: flow routers, SPACE sediment–bedrock erosion, lithology layers, glacial and diffusion components | Reference implementations for checking our components (for example SPACE erosion for mixed bedrock/sediment, which matches our sediment + strata model) | MIT |
| **WorldEngine / platec** ([plate-tectonics](https://github.com/Mindwerks/plate-tectonics), [WorldEngine](https://pypi.org/project/worldengine)) | 2D wrapped-map plate simulation (Viitanen 2012 BEng thesis) feeding erosion, rain shadow and Holdridge life zones | Secondary sources describe per-plate heightmaps, merging of overlapping continents when the overlap is large, and re-splitting into new plates once motion slows. That periodic re-segmentation is an Earth-like supercontinent cycle without area loss. Unverified against the thesis | platec GPLv3; WorldEngine MIT |

## 5. Worldbuilding applications

- **Undiscovered Worlds** (Jonathan Hill; [GitHub](https://github.com/fegennari/Undiscovered_Worlds), [blog](https://undiscoveredworlds.blogspot.com/2019/01/what-is-undiscovered-worlds.html); GPL).
  - Global and regional maps with terrain, climate, rivers, lakes; imports user maps and
    computes climate and rivers.
  - The author notes that the original diamond-square approach "can't" produce clumped,
    Earth-like continents and rewrote the global generator.
  - Four planet types (small continents, large continents, oceanic, non-tectonic).
    Mountain ranges are a separate layer, not plain elevation.
  - *Lessons:* planet-type presets are a good UX abstraction. Known artefacts are
    straight-sided continents and grid artefacts on imported ocean floors.
- **Azgaar's Fantasy Map Generator** ([GitHub](https://github.com/Azgaar/Fantasy-Map-Generator); licence reported as MIT in recent sources, GPL-3 in a 2018 gist, so check).
  - D3 Voronoi cells, heightmap templates and a template editor; rivers by flux
    accumulation.
  - Very strong on political and cultural layers, map styling and labels.
  - *Lessons:* template-based authoring ("archipelago", "pangea"), map styling and export
    UX. Not physics.
- **World Machine / Gaea** (commercial node-graph heightfield tools). Flat heightfields with
  layered macro/micro erosion nodes, thermal, hydraulic and sediment passes, masks, and
  deterministic seeds; no tectonics.
  - *Lessons:* the node-graph mental model of "erosion as a chain of passes with masks";
    exporting splat/flow/deposition masks alongside elevation, which users value for game
    engines. A cheap export feature: flow accumulation, deposition and wear masks for
    detail tiles.

## 6. Keeping continents coherent over Gyr: synthesis

Likely mechanisms of our spaghetti, set against what the literature does:

| Our mechanism | Effect | Literature counter-measure |
|---|---|---|
| Nearest-neighbour copy from a reference cell | Shapes jitter by ±½ cell at every reset. Thin necks break; protrusions random-walk | Cortial: rigid per-plate meshes and **barycentric** interpolation only every **20–120 Myr** |
| Overlap: "most buoyant wins, other lost" | Every continent–continent overlap removes area. Over Gyr continents shrink and fray | Cortial: **terrane transfer** (re-parent samples, never delete). Cordonnier 2018: **volume-preserving thickening** |
| Rift thinning to oceanic | Long rifts along noise-perturbed great circles cut continents into strips | Cortial: rifting is rare (Poisson in plate area × continental share) and makes 2–4 Voronoi blobs, not strips |
| Erosion and wave planation lower continental crust below sea level | Margins drown; filaments become submerged shelf | Cortial: continental erosion only ∝ z/z_c at 0.03 mm/yr. Isostasy keeps continental crust ≈ +0.5–1 km unless thinned |
| No shape regulariser | Filaments survive and multiply | Tectonics.js v2: **binary morphology** on masks; creation and destruction only in a boundary band |

## 7. Gaps in our sim

1. **Continental crust is not conserved.** Overlap loss, NN resampling and rift-to-ocean
   conversion all remove it, and nothing restores it. Cortial transfers terranes and
   Cordonnier 2018 conserves volume.
2. **Interpolation is nearest-neighbour.** Cortial uses barycentric interpolation, and less
   often.
3. **Uplift has no buoyant-feature coupling.** Cortial's h(z̃) = z̃² term is missing:
   subducting plateaus and arcs do not drive extra upper-plate uplift or accretion, except
   through flat slabs.
4. **No discrete terrane-accretion event.** Small continental fragments arriving at a
   trench should suture as a block, as in Cortial's 300 km interpenetration rule, rather
   than be resolved cell by cell.
5. **Detail tiers lack hydrology-first construction.** Génevaux; Peytavie/Cortial 2020.
   Rivers and valleys can disagree between the Standard map and the tiles.
6. **No glacial or aeolian landform modelling at detail tiers.** Argudo 2020 /
   Cordonnier 2023; Paris 2019.
7. **No orometric validation.** Peak prominence and isolation (Argudo 2019) are not
   checked.

## 8. Candidate features

### L1. Conserving terrane transfer in overlaps
- **What it is:** when continental crust overlaps continental crust, do not delete the
  loser. Either:
  - (a) for small fragments (connected component < A_t, e.g. 2 × 10⁵ km²), re-parent the
    whole terrane to the overriding plate (Cortial's suture event; trigger at ≈ 300 km
    interpenetration, i.e. 3 Draft cells); or
  - (b) for broad fronts, fold the lost crust's volume (thickness × area) into the winning
    cell as thickening, capped at 80 km, with any excess propagated inland. That is the
    volume-preserving collision of Cordonnier 2018.
- **Basis:** Cortial et al. 2019 §4.2, §6; Cordonnier et al. 2018.
- **Improves:**
  - *consistency*: continental area and volume become conserved quantities;
  - *realism*: compact continents and accreted terranes;
  - *reliability*: removes a monotone area sink that drives spaghetti.
- **Resolution:** Draft history (110 km, 2 Myr).
- **Cost:** connected components of overlapping continental cells per step, O(N) on
  41k cells (≈ 1 ms). Volume redistribution is a BFS limited to 8 cells. Negligible.
- **Determinism:** index-ordered union-find and BFS; no floats in decisions except
  thresholds.
- **Validation:** continental-area drift ≤ 5 %/Gyr; median distance-to-coast ≥ 330 km at
  1–3 Gyr (`validation-stats.md` M6–M8).
- **Priority / effort:** **P1 / M**.

### L2. Barycentric resampling with lazy reference resets
- **What it is:**
  - Replace the nearest-neighbour copy with barycentric interpolation from the reference
    triangle (Delaunay dual of the mesh) for continuous fields: thickness, elevation, age,
    sediment.
  - For categorical fields (crust type, plate id), use majority-of-three with a
    deterministic tie-break.
  - Lengthen the reset interval to 10–30 steps, adaptive to the maximum plate speed
    (reset when the maximum displacement since the last reset exceeds ≈ 8 cells).
  - Apply a **mass fix-up**: rescale continental thickness after interpolation so the
    total continental volume is unchanged.
- **Basis:** Cortial et al. 2019 §6 (resample every 10–60 iterations, barycentric).
- **Improves:** consistency (less numerical diffusion and jitter of coastlines) and
  realism (thin necks such as Panama-like isthmuses survive).
- **Resolution:** Draft history.
- **Cost:**
  - Point location: start from the NN cell and walk to the containing Delaunay triangle,
    O(1) average. ≈ 3× the current NN cost per reset.
  - Fewer resets offset this. Net ≈ 0 to +1 s per 3 Gyr run.
- **Determinism:** fixed-order walk; libm-free arithmetic (only mul/add); mass fix-up as a
  fixed-order sum.
- **Validation:** a pure-rotation test (one plate, no boundaries) for 1000 Myr. The
  continental mask must be identical at the end up to 1 cell of coastline, and its area
  conserved to < 0.5 %.
- **Priority / effort:** **P1 / M**.

### L3. Morphological shape regulariser for continental crust
- **What it is:** after each reference reset, apply one morphological **closing then
  opening** on the continental mask, restricted to cells near plate boundaries or rifts:
  - fill one-cell holes;
  - remove one-cell-wide spurs that touch ocean on ≥ 4 of ~6 sides;
  - convert the removed area into thickening of adjacent continental cells, so volume is
    conserved.

  Tectonics.js uses binary morphology both to round plate borders and to confine
  creation and destruction to margins.
- **Basis:** Tectonics.js v2 (blog).
- **Improves:** realism (compact shapes) and reliability (stops filament runaway).
- **Resolution:** Draft.
- **Cost:** two neighbour passes over 41k cells per reset, < 1 ms.
- **Determinism:** pure integer neighbour counts.
- **Validation:** interior fraction (k = 3 ring) stays within ±10 % of its t = 0 value
  over 3 Gyr; spike count (land cells with ≥ 4 ocean neighbours) under 1 % of land.
- **Priority / effort:** **P1 / S**.

### L4. Calmer, blob-shaped rifting
- **What it is:**
  - Cortial-style rifting: Poisson rate λ = λ₀ f(continental share) A/A₀.
  - Split into 2–4 warped Voronoi sub-plates seeded *away* from cratons.
  - Reject candidate rift paths that would create a continental fragment narrower than
    W_min (≈ 400 km: median width by distance transform) or smaller than A_min
    (≈ 10⁶ km²).
- **Basis:** Cortial et al. 2019 §4.4. Earth continents' median distance-to-coast is
  445 km (`validation-stats.md` §3.2).
- **Improves:** realism (rifts make blocks, not strips) and consistency.
- **Resolution:** Draft.
- **Cost:** a distance transform per candidate (≈ 10 ms) only when a rift event fires.
- **Determinism:** counter-based RNG per event index.
- **Validation:** the fragment-width distribution after rifting; median distance-to-coast.
- **Priority / effort:** **P1 / S–M**.

### L5. Buoyant-feature subduction coupling (Cortial h(z̃))
- **What it is:** scale upper-plate uplift and arc growth by h(z̃) = z̃² of the subducting
  crust's elevation, z̃ = (z − z_t)/(z_c − z_t). When z̃ is high (oceanic plateau, seamount
  chain, island arc), also trigger **accretion** of the feature to the upper plate, using
  terrane transfer from L1.
- **Basis:** Cortial et al. 2019 §4.1 (u₀ = 0.6 mm/yr, r_s = 1800 km, v₀ = 100 mm/yr);
  forced subduction (Cloos 1993, as cited there).
- **Improves:** realism (accreted terranes, cordilleran growth, plateau-collision orogens
  such as the Ontong Java–Solomons analogue). It also emerges continental growth from
  arcs.
- **Resolution:** Draft.
- **Cost:** per convergent boundary cell, O(boundary). Negligible.
- **Determinism:** pure.
- **Validation:** continental area slowly *grows* (≈ +1–3 %/Gyr) on worlds with long
  subduction margins. Accreted-terrane count per Gyr is 1–5 (indicative).
- **Priority / effort:** **P2 / S**.

### L6. Hydrology-first detail amplification
- **What it is:** for detail tiles:
  - (1) inherit the Standard river graph, refined by stochastic D-inf, as the skeleton;
  - (2) carve valley primitives sized by discharge Q (width ∝ Q^0.5) and by context (V in
    uplifting terrain, U where previously glaciated);
  - (3) fill with steady-state analytical stream power (L7) under an uplift field
    reconstructed from the coarse elevation (Schott 2023 inverse uplift).

  Rivers then always lie in carved valleys and match across zoom levels.
- **Basis:** Génevaux et al. 2013; Schott et al. 2023; Peytavie/Cortial et al. 2020.
- **Improves:** consistency between tiers (rivers and valleys agree) and realism.
- **Resolution:** 4 km / 1 km / 250 m.
- **Cost:** O(pixels) per tile plus a tree pass. Comparable to the current cascade, or
  cheaper.
- **Determinism:** tile-local and a pure function of the tile id (SPEC §3.2).
- **Validation:** 100 % of Standard river cells map to tile valley floors (local minimum
  across-channel); Hack exponent 0.5–0.65 within tiles.
- **Priority / effort:** **P1 / M** (directly serves "rivers follow carved valleys").

### L7. Analytical (closed-form) stream-power elevation
- **What it is:** compute steady-state, and optionally time-t transient, elevation from
  uplift U, erodibility K and drainage area A in one receiver-tree pass,
  h_i = h_receiver + (U/K)^(1/n) A_i^(−m/n) Δx. The transient follows Tzathas 2024.
- **Basis:** Tzathas et al. 2024. Steady state of the stream power law (Braun & Willett
  2013; Cordonnier 2016).
- **Improves:** reliability (no convergence iterations, deterministic) and realism (young
  vs mature orogens, using orogeny age as t).
- **Resolution:** detail tiles; also Phase F at Standard as a fast initial guess.
- **Cost:** O(N) single pass versus ≈ 200 implicit iterations (Cordonnier 2016 needed
  ≈ 200 steps to converge). 10–100× faster per tile.
- **Determinism:** pure; libm `pow`.
- **Validation:** matches the iterative solver within 2 % elevation RMS on test tiles.
- **Priority / effort:** **P2 / M**. Read the full paper first; its details are not
  verified here.

### L8. Glacial landforms at detail tiers
- **What it is:** for tiles inside the LGM ice extent or modern glaciers:
  - a shallow-ice ice-flow pass;
  - erosion ∝ sliding velocity, which gives U-valleys, overdeepened lakes, cirques and
    fjords at drowned coasts;
  - procedural moraines and crevasse fields.
- **Basis:** Argudo et al. 2020; Cordonnier et al. 2023.
- **Improves:** realism (fjords and lake districts consistent with the ice history).
- **Resolution:** 1 km / 250 m.
- **Cost:** iterative. Estimate 0.1–0.5 s per tile, only on glaciated tiles. Caching per
  tile helps (ties into "saving computed detail").
- **Determinism:** fixed iteration counts.
- **Validation:** fjord coasts have divider-D 1.2–1.3; lake density is higher on former
  ice-sheet beds.
- **Priority / effort:** **P2 / L**.

### L9. Aeolian ergs at detail tiers
- **What it is:** dune fields in BW climate sand sinks (sand lithology plus sediment
  routing). Dune type comes from the wind regime and sand supply; a short cellular sand
  simulation or procedural dune primitives oriented to the monthly winds.
- **Basis:** Paris et al. 2019.
- **Improves:** realism of deserts.
- **Resolution:** 250 m (1 km for erg outlines).
- **Cost:** cheap if procedural; moderate if simulated.
- **Determinism:** pure.
- **Validation:** erg share of BW land ≈ 20 % (indicative; needs a source).
- **Priority / effort:** **P3 / M**.

### L10. Seafloor fabric from ridge direction
- **What it is:**
  - Record the ridge-parallel direction at crust creation, as Cortial does.
  - Amplify the ocean floor with oriented (Gabor-like) noise: abyssal hills parallel to
    the ridge and transform-fault scarps perpendicular to it.
  - Amplitude decays with age and sediment cover.
- **Basis:** Cortial et al. 2019 §5. Ocean spectral exponent β = 1.63 (Gagnon et al.
  2006).
- **Improves:** realism of the ocean floor in the explorer.
- **Resolution:** Standard and detail.
- **Cost:** one extra f32×2 field on Draft parcels (advected); noise per pixel.
- **Determinism:** pure.
- **Validation:** ocean structure-function exponent ξ₂ ≈ 0.6.
- **Priority / effort:** **P3 / S**.

### L11. Orometric metrics and peak labelling
- **What it is:** a peak–saddle graph (union-find on height-sorted cells) giving prominence
  and isolation. Used as scorecard metrics per orogen and to choose named summits.
- **Basis:** Argudo et al. 2019.
- **Improves:** realism validation, and labels.
- **Resolution:** Standard and detail.
- **Cost:** O(N log N), ≈ 30 ms at Standard.
- **Determinism:** stable sort with index tie-break.
- **Validation:** prominence distributions per orogen type, compared with the same metric
  on ETOPO sampled to the mesh.
- **Priority / effort:** **P3 / S**.

### L12. GPlates-compatible history export
- **What it is:** export our plate kinematics as a GPlates rotation file (stage poles per
  plate id per time) plus plate and continent polygons per snapshot. Users can then open
  a generated world's history in GPlates or GPlately and use their tools.
- **Basis:** GPlates/pyGPlates/GPlately conventions (Mather et al., GPlately).
- **Improves:** consistency and interoperability (power-user value).
- **Resolution:** Draft history.
- **Cost:** export only.
- **Determinism:** pure.
- **Validation:** round trip. Reconstructing our t = 0 continents with the exported
  rotations reproduces our snapshots within 1 cell.
- **Priority / effort:** **P3 / M**.

### L13. Vegetation-modulated erodibility (detail)
- **What it is:** K and diffusivity multipliers from NPP and biome, e.g. 0.3–1.0 for
  forest vs bare ground, in the detail cascade.
- **Basis:** Cordonnier et al. 2017.
- **Improves:** realism (badlands in drylands, smooth forested hills).
- **Resolution:** detail.
- **Cost:** negligible.
- **Determinism:** pure.
- **Validation:** drainage density higher in semi-arid tiles than in humid forested tiles,
  qualitatively.
- **Priority / effort:** **P3 / S**.

## References (verified)

- Argudo, O., Galin, E., Peytavie, A., Paris, A., Guérin, E. (2020). Simulation, modeling and authoring of glaciers. *ACM TOG* (SIGGRAPH Asia). https://perso.liris.cnrs.fr/egalin/Articles/2020-glaciers.pdf
- Argudo, O. et al. (2019). Orometry-based terrain analysis and synthesis. *ACM TOG* (SIGGRAPH Asia). https://people.cs.uct.ac.za/~jgain/wp-content/papercite-data/pdf/argudo2019.pdf
- Barnhart, K. R. et al. (2020). Short communication: Landlab v2.0. *Earth Surf. Dynam.* 8, 379–397. https://doi.org/10.5194/esurf-8-379-2020
- Braun, J., Willett, S. D. (2013). A very efficient O(n), implicit and parallel method to solve the stream power equation. *Geomorphology*. https://doi.org/10.1016/j.geomorph.2012.10.008
- Cordonnier, G. et al. (2016). Large scale terrain generation from tectonic uplift and fluvial erosion. *CGF* 35(2), 165–175. https://www.cs.purdue.edu/homes/bbenes/papers/Cordonier16CGF.pdf
- Cordonnier, G. et al. (2017). Authoring landscapes by combining ecosystem and terrain erosion simulation. *ACM TOG* 36(4), 134 (as cited in Cortial et al. 2019).
- Cordonnier, G., Cani, M.-P., Benes, B., Braun, J., Galin, E. (2018). Sculpting mountains: interactive terrain modeling based on subsurface geology. *IEEE TVCG* 24(5), 1756–1769. https://www.cs.purdue.edu/homes/bbenes/papers/Cordonnier18TVCG.pdf
- Cordonnier, G. et al. (2023). Forming terrains by glacial erosion. *ACM TOG*. https://www.cs.purdue.edu/homes/bbenes/papers/Cordonnier23ToG.pdf
- Cortial, Y., Peytavie, A., Galin, E., Guérin, E. (2019). Procedural tectonic planets. *CGF* 38(2). https://doi.org/10.1111/cgf.13614 ; https://perso.liris.cnrs.fr/eric.galin/Articles/2019-planets.pdf
- Davidson (davidson16807). Tectonics.js blog, Version 2.0 (2017). https://davidson16807.github.io/tectonics.js/2017/09/16/version2.html
- Galin, E. et al. (2019). A review of digital terrain modeling. *CGF* 38(2), 553–577. https://doi.org/10.1111/cgf.13657
- Gagnon, J.-S., Lovejoy, S., Schertzer, D. (2006). Multifractal earth topography. *NPG* 13, 541–570. https://doi.org/10.5194/npg-13-541-2006
- Génevaux, J.-D. et al. (2013). Terrain generation using procedural models based on hydrology. *ACM TOG* 32(4), 143 (as cited in Cortial et al. 2019).
- Guérin, E., Digne, J., Galin, E., Peytavie, A. (2016). Sparse representation of terrains for procedural modeling. *CGF* 35(2), 177–187 (as cited in Cortial et al. 2019).
- Guérin, E. et al. (2017). Interactive example-based terrain authoring with conditional generative adversarial networks. *ACM TOG* 36(6), 228 (as cited in Cortial et al. 2019).
- Mather, B. R. et al. GPlately: deep time spatio-temporal data analysis using pyGPlates with PlateTectonicTools and GPlately. *Geosci. Data J.* https://doi.org/10.1002/gdj3.185
- Paris, A., Peytavie, A., Guérin, E., Argudo, O., Galin, E. (2019). Desertscape simulation. *CGF* 38(7), 47–55. https://doi.org/10.1111/cgf.13815
- Peytavie, A., Cortial, Y., Galin, E., Guérin, E. (2020). Real-time hyper-amplification of planets. *Visual Computer* 36. https://doi.org/10.1007/s00371-020-01923-4
- Salles, T. et al. (2023). Hundred million years of landscape dynamics from catchment to global scale. *Science* 379(6635). https://doi.org/10.1126/science.add2541 ; goSPL docs https://gospl.readthedocs.io/
- Schott, H., Paris, A., Fournier, L., Guérin, E., Galin, E. (2023). Large-scale terrain authoring through interactive erosion simulation. *ACM TOG* 42(5), 162. https://doi.org/10.1145/3592787
- Tzathas, P., Gailleton, B., Steer, P., Cordonnier, G. (2024). Physically-based analytical erosion for fast terrain generation. *CGF* 43(2). https://diglib.eg.org/handle/10.1111/cgf15033
- Undiscovered Worlds (J. Hill). https://github.com/fegennari/Undiscovered_Worlds ; https://undiscoveredworlds.blogspot.com/
- Azgaar's Fantasy Map Generator. https://github.com/Azgaar/Fantasy-Map-Generator
- Mindwerks plate-tectonics (platec fork) / WorldEngine. https://github.com/Mindwerks/plate-tectonics ; https://pypi.org/project/worldengine
- fastscapelib. https://github.com/fastscape-lem/fastscapelib
