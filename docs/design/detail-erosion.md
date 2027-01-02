# Detail-scale erosion: ridge-and-spur relief (prototype)

Status: wired into deep-zoom map tiles and opt-in exports (render/export time only; see
SPEC §7.4 and §8, `worldcore::detail_view`, `worldhost::detail`). Default world output
and goldens are unchanged. Code: `crates/worldcore/src/detail/`, preview:
`crates/worldcore/examples/spur_preview.rs`. A fourth level at 62.5 m is solved only inside
user-picked high-detail regions: [region-detail.md](region-detail.md).

## Problem

Real mountain ranges have a main divide, side spurs every 2–10 km, and dendritic valleys
between the spurs. The Tier A mesh is far too coarse for that (Standard ≈ 56 km cells,
Ultra ≈ 14 km). Today, sub-cell relief comes from `World::detail_at`, which is ridged and
fBm noise. Noise has no drainage structure: zoomed in, it reads as lumpy texture, not as a
landscape cut by rivers.

## Approach

### 1. Steady-state stream power on a fine grid

See `detail/solver.rs`. We use detachment-limited stream power with n = 1:
`∂h/∂t = U − K·A^m·S`. At steady state the channel slope is `S = (U/K)·A^(−m)`. For a
fixed drainage tree, the steady surface is therefore an integral of slopes taken upstream
from the base levels. This is the steady-state formulation of Cordonnier et al. 2016 and
Schott et al. 2023. Each iteration does the following, all in O(n) apart from one initial
priority-flood:

1. Route water downhill on the current surface by **stochastic D∞**: take the steepest
   triangular facet (Tarboton 1997) and pick its cardinal or its diagonal neighbour with a
   probability set by where the facet's flow direction lies between them. The draw is a
   hash of the global grid cell, so it is the same in every patch and every iteration and
   the network still converges. Unlike D8 (even jittered D8), flow directions are unbiased,
   which removes the 0°/45° channels and the parallel-gully herringbone that D8 printed on
   planar hillslopes at 250 m. Jittered D8 remains the fallback when the D∞ pick is not
   lower or not allowed.
2. Build a topological order with donor lists and a BFS from the base levels.
3. Accumulate runoff-weighted drainage area (weight `(runoff_mm + 50) / 400`, clamped), plus
   the area that enters through the rim (section 4 below).
4. Integrate from the base levels `h = h_receiver + S(A)·d` with
   - `S = u·A^(−m)` below the channel head (`A ≥ A_crit`);
   - `S = u·A_crit^(−m) · A/A_crit` above it: the diffusive hillslope law (slope grows
     linearly with distance from the divide), so ridge crests are **convex and rounded**
     instead of knife edges with uniform planes below;
   - capped by a per-cell threshold gradient `S_max` (rock strength, section 5 below).
   `A_crit` is per cell (section 5) and scaled by the runoff weight, so wet climates do not
   turn every 250 m cell into a channel.
5. Low-pass constraints, both as multiplicative updates of a free field:
   - **mean**: `u *= (blur(target − h_outlet) / blur(h − h_outlet))^0.6`, where `h_outlet`
     is the height of the base level each cell drains to and the blur is a triple box
     (σ ≈ the constraint scale). This plays the role of the uplift-from-elevation inversion
     in Cordonnier 2016.
   - **relief**: `S_max *= (σ_target / σ_h)^0.5`, where `σ_h` is the local standard
     deviation of `h` at the constraint scale and `σ_target² = σ_lp² + σ_phys²` (`σ_lp` is the
     relief the low-passed target already has there, `σ_phys` the physical target of
     section 5). Gentler hillslopes force the mean constraint to raise the valley floors, so
     relief drops while the mean is kept. `S_max` stays between the rock's threshold and
     twice the gradient of the low-passed target (plateau edges stay steep enough to hold
     the mean).

The re-route / re-integrate loop lets captures and divide migration happen. After about 40
iterations the network is dendritic, and the interfluves between tributaries are the spurs.
The surface is pit-free by construction: every cell sits above its receiver.

**Base levels** are the sea (`target < 0`), coarse lakes, dry endorheic sinks and the patch
rim (fixed at the target):
- Lakes are fixed at `lake_level` inside the outline the maps draw: the contour halfway between
  the lake's mesh cells and those beside it. In the target their water surface stands in for
  the bed, or the mean constraint would push the land beside a deep lake down to make up for it.
- Cells beside a lake have a least height (`PatchInput::least`): the shore reaches the water level
  (1 m less for a river that leaves the lake), and the ground behind it falls at most 1 in 10 for
  16 cells, then 1 in 2 for 32 more down to the land below (`descend`). The bound is applied while
  heights are integrated upstream, so all water still runs downhill.
- A main river that leaves a lake starts at its shore. Its channel also has a greatest height
  (`PatchInput::most`), half a meter below the water and falling from there. Behind the shore it may
  sink below the ground beside it, by a tenth of its way and at most half a cell width, so it runs in a
  ravine without cliffs and not on a ridge. A lake whose river is smaller than a main river, and joins
  one in the next mesh cell, has no drawn outlet.
- Land drains to sea level, whatever the depth of the sea floor beside it.
- Dry endorheic sinks (land cells with no outflow and no lake) are fixed on a ≈ 2 km disc,
  so closed basins drain to their own floor (radial playa drainage) instead of being cut
  through to the patch rim.

### 2. Cascade (coarse to fine)

See `Cascade` in `detail/mod.rs`. A single fine level constrained directly to the 56 km
mesh failed in an important way. Each patch decided for itself which way its water leaves
through the rim, so neighbouring patches disagreed about whole valley systems. That showed
as straight seams, one patch incised and the next a smooth plateau (first iteration of the
preview).

The fix is a cascade of levels, each refined 4× from the one above:

| Level | Resolution | Constrained to | Scale of the constraint |
|---|---|---|---|
| 0 | 4 km | the world | mesh spacing (≈ 56 km) |
| 1 | 1 km | level 0 | 3× the parent resolution |
| 2 | 250 m | level 1 | 3× the parent resolution |

- **Level 0** uses large patches (256 + 2·64 cells, about 1500 km). It decides the main
  valleys and the main divides.
- **Finer levels** take the parent's eroded surface as their target and rim. They only add
  spurs and gullies, so rivers cross patch rims where the parent says they do, and seams
  disappear at 1 km.

`Cascade::new(res_km)` builds the chain down to any resolution.

### 3. Global grid, patches, seams and determinism

See `CubeGrid`, `patch_weights`, `PatchId` and `ensure_cascade`.

**Grid.** Each level is a fixed global grid of six equi-angular cube faces with `n × n` cells
each, where `n = ⌈(π/2)·R / res⌉`.

**Patches.** A patch is `patch²` core cells plus a `margin` on every side. The margin may run
past a face edge: the face's tan-mapping simply continues there.

**Blending.** A point's value is a partition-of-unity cross-fade:
- Per-axis smoothstep windows over a `blend`-cell band between neighbouring patches.
- Face weights that fade over the same band across cube edges and corners.

The weights sum to 1 (unit test).

**Determinism.**
- A patch is a pure function of `(world, level chain, PatchId)`. It is solved sequentially
  inside, using only basic IEEE operations and `crate::math`.
- The fine noise is evaluated on 3D positions. The D8 jitter is hashed from global
  `(face, i, j)` with `rng::Key`.
- Patches are solved with an order-preserving `par_iter().collect()` and stored in a
  `BTreeMap`.
- There is no rayon job inside a `OnceLock`, and no `Instant` outside the example.

So any tile, region or export that asks for a point gets the same value, whichever patches
were solved first. The unit test `cascade_independent_of_request_order` checks this with
two overlapping requests and a 2-level cascade.

### 4. Rivers that cross patch rims

A patch only sees drainage area inside its domain, so a trunk entering from outside used to
start as a headwater. Now every patch reads the river network of the level above — the
coarse `hydro.flow_to` tree (with its runoff-weighted upstream area, `Coarse::area_m2`) for
level 0, the parent patches' receiver directions (`Patch::dir`) and areas for finer
levels:
- A reach that crosses the domain boundary inwards injects its full upstream area on the
  first interior cell it crosses (`inflow`, ≥ 20 cells' worth).
- Rim cells within 8 cells of a major inflow (≥ 1000 km²) become `WALL`s: fixed, but never
  receivers. The initial priority-flood ignores them, so the injected river spills over the
  lowest *inward* path instead of leaving straight back through the rim.
- Where a major reach leaves the domain, the rim around the crossing becomes `RIM_OUT`, and
  major rivers may only drain into those rim cells (best effort: if no lower interior
  neighbour exists they still take the plain rim).
- `parent_needs` adds the same-face parent patches around the rim (`parent_ring_ids`) to the
  parent coverage, so the inflows read are always present and a patch stays a pure
  function of `(world, PatchId)` (`plan_cascade` uses the same function).

Trunk valleys now carry their full basin area across patches, are continuous over seams and
follow the world's rivers. The share of major inflow area that reaches an ordinary rim cell
again within 12 cells fell from 30–90 % (no walls) to 0–7 % at most patches (one level-0 set
at 14–27 %, one level-2 set at 22–25 %). An earlier attempt to pre-cut the coarse river
polylines into level 0's initial surface was dropped: the straight mesh-centre segments
survived as straight 50 km valleys.

### 5. Physical relief inputs

`relief_inputs` turns each coarse cell's geology and climate into solver inputs
(`ReliefModel`, all constants in one place):
- erosion-rate proxy `E = max(geology.uplift, geology.uplift_recent_m / 20 Myr)` (m/Myr);
  activity `a = 1 − exp(−E / 40)`. The scale (40 m/Myr) is calibrated to this engine's net
  surface uplift: over land above 2 km, `E` has p50 ≈ 25–32 and p90 ≈ 50–64 m/Myr in both
  test seeds, so `a` spans 0.2 (old) to 0.8 (the most active ranges);
- hardness from `geology.erodibility` (crust-type fallback): `(1 − erod) / 0.8`;
- `σ₂₈ = (140 + a · 900 · (0.55 + 0.45 · hard)) · wet` (m): the physical standard deviation
  of elevation at the 28 km scale. It rises with erosion rate and saturates at a ceiling
  set by rock strength (Montgomery & Brandon 2002). `wet = (500 / (runoff + 100))^0.12`
  (±15 %): for the same uplift, wetter ranges erode faster (K ∝ runoff) and stand lower.
  It is capped at `0.3 · coarse elevation + 30 m`, and scaled to each level's constraint
  scale by `relief_scale(L)` (∝ L^0.3 above 6 km, ∝ L^0.65 below: self-affine topography);
- `S_max = 0.45 … 0.85` from soft to hard rock;
- `A_crit = 0.12 km² · (1 + 13·(1 − a)) · (1 + (1 − hard))`: young, hard ranges have short
  hillslopes and sharp crests; old, slowly rising ones long convex hilltops (≈ 1.5–3 km²,
  which also rounds the 1 km level).

`crust_age` is not used: in this engine it dates the crust, not the orogeny.

## Results (seeds `terraforge`, `alpha`, Standard, engine 0.9 terrain)

PNGs are written by
`cargo run -p terraforge-worldcore --release --example spur_preview -- <out> terraforge,alpha 1 500 [bench|patch]`.

The preview takes the 3 highest regions plus the highest upland with little recent uplift
(`E < 12 m/Myr`, site 3) and writes two images for each:
- `<seed>_<k>_1km.png`: a 500 km window at 1 km.
- `<seed>_<k>_zoom.png`: a 160 km window at 250 m.

Each image has four panels: coarse barycentric, the current `Sampler::elevation`, the eroded
surface, and the eroded surface with drainage area > 300 km² in blue and patch seams in red.
The log prints the site's relief inputs, per-level solver diagnostics (mean-constraint
error, relief / target, injected inflow and rim leakage, capped fraction) and land
mean / p99 / max / mean 10 km-window range ("10 km relief") for the coarse, current and
eroded surfaces.

**Relief.** Same sites, previous solver (mean constraint only, D8, uniform 0.75 talus) →
this one:

| Site | coarse max | 1 km max | 1 km 10 km-relief | 250 m max | 250 m 10 km-relief |
|---|---|---|---|---|---|
| terraforge 0 (E 39) | 6745 | 9511 → 7664 | 2484 → 1484 | 9734 → 7886 | 3394 → 2040 |
| terraforge 1 (E 48) | 6588 | 8848 → 8481 | 2470 → 1527 | 8451 → 8848 | 2890 → 1955 |
| terraforge 2 (E 57) | 6870 | 9241 → 7872 | 2454 → 1594 | 9577 → 7799 | 3456 → 2144 |
| terraforge 3 (old, E 7) | 5414 | — → 5870 | — → 793 | — → 6144 | — → 1034 |
| alpha 0 (E 48) | 6659 | 8857 → 8364 | 2477 → 1476 | 8881 → 8655 | 3391 → 1899 |
| alpha 1 (E 42) | 6212 | 9711 → 7483 | 2102 → 1184 | 8228 → 7286 | 2693 → 1484 |
| alpha 2 (E 38) | 6344 | 8219 → 7056 | 2278 → 1242 | 8517 → 7071 | 2748 → 1623 |

(alpha's "old" site 3 lies 270 km from site 1, so its window is mostly that active range.)
Local relief is down 35–45 %; peaks now stand 0.5–1.9 km above the highest coarse cell
instead of 1.5–3.5 km. The old terraforge upland has half the relief of the active ranges,
with longer, rounded interfluves and broad valley floors (Appalachian-like), while the
active ranges keep sharp main divides and spurs. Land means stay within ≈ 50 m of the
current sampler. Per-patch relief / target ends at 0.8–1.2.

**1 km.** A clear main divide with side spurs at 2–10 km spacing and dendritic valleys.
Trunk rivers now carry their full basin and run continuously across the red seams; lakes
have smooth shorelines; dry closed basins drain radially to their playas.

**250 m.** The D8 herringbone (parallel diagonal gullies on every planar slope) and the
uniform talus planes are gone: stochastic D∞ gives irregular, branching first-order
valleys, hillslopes vary in steepness and crests are rounded. Remaining issues:
- big trunk valleys (≥ 10⁴ km²) can still run straight for 10–30 km along a grid axis or
  diagonal, with tributaries joining at right angles (they inherit the 1 km trunk and are
  nearly flat, so routing there follows tiny differences);
- a few short dark notches (sub-km scarps) at lake / sink edges;
- a safety cap (3 σ above the low-passed target, compressed 4:1) touches up to 5–10 % of a
  level-2 patch's cells; without it one terraforge patch grew an isolated 10.2 km massif.

## Cost

Single patch, single thread (`spur_preview … patch`, terraforge site 0, busy 24-thread
desktop):

| Level | Cells | Before | After | Scratch (after) | Result |
|---|---|---|---|---|---|
| 0 (4 km) | 384² | 1.11 s | 1.59 s | 19 MB | 1.3 MB |
| 1 (1 km) | 512² | 3.30 s | 3.96 s | 34 MB | 2.4 MB |
| 2 (250 m) | 512² | 3.21 s | 4.27 s | 34 MB | 2.4 MB |

The coarse fields (`Coarse::new`: relief inputs, upstream area, sinks) take 14 ms per
Standard world. The extra time is the relief constraint (two local-σ blurs per iteration)
and the D∞ facet search. Memory went down: buffers are f32 except the integrated height,
blur scratch is reused across iterations, and the D8 jitter is a u32 per cell —
≈ 131 B/cell of peak scratch (`solver::scratch_bytes`) against ≈ 160 B/cell before (≈ 42 MB
per 512² patch). The kept result is 9 B/cell (height 4, drainage area 4, receiver direction 1).
With ice upstream, today's water has a drainage area of its own (SPEC §6.7 item 7), and each of the two areas
takes 2 B/cell: a float with 6 bits of exponent and 10 of mantissa, which rounds by at most 0.05 %. So a
patch is the same size with and without ice, and the largest web region (100 km, 192 MiB) fits everywhere.
The finer levels read these areas, so the rounding reaches them. Measured around five meltwater rivers each on
cobalt1 and frost301 (ocean 0.2) against areas kept in full: at 4 km the heights are identical and rivers
differ by at most 0.04 %. Below that the solver is sensitive to any change of its inflow, so small valleys settle
elsewhere: a third of the cells at 1 km and nearly all at 250 m move by more than 1 m (median 0.05 and 80 m). Random
noise of the same size does the same, and noise of one part in a million already moves half of the cells at
250 m by more than 1 m. Slopes and steps between patches stay as they were, and large rivers keep their water (over
1,000 m³/s within 0.3 % and 2.6 % for 99 % of their cells at 1 km, 0.04 % at 250 m), and the mean height
shifts by 14 m, with noise by −19 to +1 m. Ground without ice upstream keeps its area in full and is not touched.

Wall-clock for whole requests is unchanged in shape: 500 km at 1 km ≈ 7–9 s, 160 km at
250 m ≈ 11–15 s on 24 threads (level 0 must finish before level 1 starts).

**Scaling.** Cost is linear in area and 4× per halving of the resolution. Patch overlap
adds a factor of about 2.5 (core 320, margin 96).

**Conclusion.** This is not suitable for synchronous per-tile rendering at interactive
rates. It is fine as an async, cached tile source, and fine for exports.

## Recommended integration

1. **Tiles.** Use detail erosion for `z` at or above the level where a pixel is ≤ 2 km, on
   land with coarse relief > about 500 m (elsewhere, today's noise detail is fine and much
   cheaper).
   - Solve patches asynchronously on the worldhost pool and keep them in an LRU keyed by
     `(engineVersion, worldHash, level, PatchId)`, spilled to the app cache directory (done on desktop, see "Persisting solved patches").
   - Until a patch is ready, render the tile from `Sampler::elevation` and swap it in when
     the patch arrives. A tile then reads patches; it does not own them.
   - Map pixels to the finest level whose resolution is ≥ the pixel size, and bilinearly
     resample below 250 m (there's no point going finer).
2. **Exports.** Heightmap, normal and hillshade exports at ≤ 2 km/px stream through
   `ensure_cascade` per row-chunk. A shared `CascadeCache` keeps level-0 and level-1
   patches resident across chunks, and finest-level patches can be evicted behind the
   cursor.
   - A full planet at 1 km is about 1.5 × 10⁸ land cells. That is roughly 600 level-1
     patches, about 10–20 min on 8 cores: acceptable for an explicit "high-detail export"
     option, not as the default.
3. **Precompute level 0 at Finish.** Level 0 (4 km) costs a few seconds for the whole
   planet's mountains. Baking it at Finish, or lazily on first zoom, would make every finer
   request cheaper and allow item 4.
4. **Feed back (later).** The level-0 surface and its drainage area could feed back into:
   - landform detection (canyons and gorges where large `area_km2` crosses high relief);
   - river polylines at zoom (done for map tiles from the solved patches, see "Rivers along the carved valleys");
   - snowline and glacier masks.

   This should be a separate, versioned stage, because it changes world output and goldens.

## Rivers along the carved valleys (map tiles)

Code: `crates/worldcore/src/detail_rivers.rs`, served by `worldhost::detail::render_rivers` as
Mapbox Vector Tiles (`/{worldId}/rivers/{z}/{x}/{y}.pbf?detail=1&v=N`, encoder
`worldhost::mvt`). QA mosaics: `cargo run -p terraforge-worldcore --release --example
river_tiles -- <out> <seed> <z> <tiles> <site>` (left: coarse network, right: river tiles).

**Why vector tiles.** The tile path already exists on both hosts (desktop URI scheme, web
`addProtocol` → worker), carries the detail version like the rasters, and MapLibre handles
per-zoom requests, caching, overzoom and clipping. A per-view GeoJSON request would need its own
tiling, merging and invalidation in the UI.

**Network.** Per tile, on the level's global cube grid (4 km at z6–7, 1 km from z8):

1. *Zone*: cells where detail relief is shown in full (coarse relief blend `k ≥ ½`, land
   ≥ 50 m, not a coarse lake). Only these need patches, the same ones the raster tiles queue.
2. *Area*: runoff-weighted drainage area in the patch that has the cell in its core. A blend of
   two patches fades a channel where the other patch has it some cells away, which used to break
   the lines into dashes.
3. *Channels*: area ≥ `2400 km² / 2^(z−6)` (at least 6 cells), so tributaries appear as you
   zoom in. Zooms here are 256-px raster zooms: MapLibre loads the 512-px vector tiles at
   `floor(m)` and rasters at `round(m + 1)`, so a river tile of zoom `z` uses the level of
   raster zoom `z + 2` (never coarser than the relief on screen) and the threshold of `z + 1`.
4. *Receiver*: the cell that the solver sends the water to, in the same patch (across cube faces
   via `CubeGrid::cell_of`). Where a channel leaves the core of its patch and the next patch has
   its channel elsewhere, the line goes on along the first patch's route for half a blend band,
   and then with the water of the next patch for as far again, until it meets a channel of the
   next patch with at least 30 % of its area. Longer ways would need more patches solved
   around each tile: twice as long needs 23 % more patches and still leaves some lines open.
5. *Vertex*: `½·cell + ¼·receiver + ¼·main donor` (a per-cell smoothing, the same in every
   tile, so lines still meet exactly at tile edges).
6. *Identity*: a channel cell within 0.6 mesh spacings of a coarse river polyline whose
   discharge it carries ≥ 25 % of (area × ≈ 0.0127 m³/s per weighted km²) takes the highest
   such river's Strahler order and id; otherwise the order comes from a per-world table of
   lower-quartile coarse discharge per order. Where a matched channel carrying ≥ 50 % of the
   river leaves the zone, a connector (≤ 0.35 spacings) joins its coarse polyline, which is drawn outside the zone.

A tile draws every segment that starts or ends in it (lines from in-tile heads down to the
first out-of-tile receiver, plus the segments entering from out-of-tile donors), so lines are
continuous across tiles while each tile only owns its cells. All per-cell values are pure
functions of `(world, level, cell)`; a tile with any missing patch (also one needed by a cell
just outside it) falls back to the coarse network and queues the patch, so a tile is a pure
function of `(world, z, x, y)` once its patches exist
(`detail_rivers::tests::tiles_independent_of_request_order`).

Cost: 13–21 ms per tile natively once patches are cached (9-tile mosaics at z6, z8, z9).

**Results.** At z6 (4 km level) the trunk rivers of the coarse network now wind along the
level-0 valleys instead of cutting straight across spurs; at z8–9 the trunks keep their
coarse width class and the tributary network fills the dendritic valleys. No seams at tile
edges. Remaining limits: trunk alignment with the coarse polyline relies on the solver's
valleys following the coarse network (rim inflow work in `solver.rs` improves this); a
detail line that exits the zone unmatched just ends; tiny gaps can appear at the zone boundary
where the coarse polyline is far from the carved valley.

## Rivers first: trunk channels and meanders (R14)

**Ends and crossings.** A trunk into the sea ends at the coast and is drawn no farther. In a patch
its path goes on to the first lake or sea cell. Where trunks cross, each cell follows the larger
river; a loop that this closes opens at its lowest cell with a way out (`open_loops`), so every
path ends and the solver reaches every cell. The wander fades out towards a shore, so that a river
starts and ends exactly there.

**Water.** Water enters a patch with each piece that crosses the rim, and at sources (lake, ice)
inside it (`PatchChannels::entries`). A piece brings its own water: a tributary that crosses the
rim just before its confluence does not bring that of the main river. Where the same river comes in
again further down, `Trunks::added` takes off what its channels already carry to that cell. Sources
add to the river and are never reduced. A reach of the level above that is as large as a trunk and
crosses the rim beside one is the trunk, also where the trunk itself does not cross.

**No dams.** The mean constraint steepens a trunk to reach the target height, while the slopes of the land beside it
are bounded by the relief constraint. In plains the river then climbed above its own valley, on a dam one cell
wide and up to 224 m high. Now a trunk cell with lower land on all sides halves its erosion drive in each
iteration until it lies in a valley (`above_its_banks`).

Code: `crates/worldcore/src/detail/trunks.rs` (network, planform, rasterisation), `solver::CHAN`
(fixed route in the solver), `detail_rivers` (drawing). Validation:
`cargo run -p terraforge-worldcore --release --example river_stats -- <out> <seed> <site> [box_km]`
(runs every check with `rivers_first` off and on).

**Problem.** The cascade decided valleys by itself and the river lines were extracted from it
afterwards, so the coarse network's big rivers and the carved valleys only agreed where the
rim inflow happened to steer them: on a 300 km test window only 27–30 % of the trunk axis had
the carved thalweg within one 1 km cell (15 % at 250 m). Big trunks also ran straight along
grid axes at 250 m (open question above), and drawn rivers were jagged cell chains.

**Approach (Génevaux et al. 2013; Schott et al. 2023; research L6/HY-2).** Lay the trunks down
first, then solve around them:

1. **Trunk network.** Coarse rivers whose runoff-weighted upstream area is ≥ 5 × 10⁴ km²
   (≈ 635 m³/s; 6.8 k of the Standard `terraforge` world's coarse cells, ≈ 390 000 km of
   axis). Each reach gets a cubic Bézier piece per upstream trunk donor, from edge midpoint
   through the cell to the next edge midpoint, so pieces meet with equal tangents; a
   tributary's last piece has a short end handle and pinches into the main stem. A valley
   wander (wavelength ≈ 8 λ, amplitude 4.5 % of it) breaks the mesh geometry. A reference
   profile (plain sampler every 2 km, breached downstream, minus a bankfull depth
   `0.27 Q^0.39`, minimum gradient 2 × 10⁻⁵) gives the valley slope and a strict downstream
   order. Built once per world in `Coarse::new` (sequential; 0.4–0.6 s on Standard).
2. **Channels in the solver.** `Trunks::rasterize` walks every piece crossing a patch at ¼-cell
   steps. Each cell on the path becomes `CHAN` and always drains to the next path cell (main
   stem wins shared cells; a cell whose successor is not lower on the reference profile stays
   free, which keeps the route acyclic). Its height is integrated by the solver with `u` held
   within 0.25–4× `u0` by the mean constraint (free cells use the full range), so the trunk is
   a gently graded floor that still follows the coarse mean, and everything else is carved
   above it. Slope and discharge on the path read the larger of the drained area and the
   river's own (`PatchInput::chan_area`). At a head the ground may supply almost nothing, and
   the channel then climbed at the steepest slope into a wall kilometers high. The excess is
   not passed downstream, where it would count the ground beside the channel twice.
   Where the path leaves the domain it is a fixed base
   level no higher than the reference profile and the rim around it. The trunk's upstream area
   is injected where the path enters the domain; reaches of the level above that duplicate a
   trunk crossing (within 12 cells at level 0, 3 parent cells below, area within 2×) are not
   injected again and do not open `RIM_OUT` cells. Cells within the floodplain half-width get a
   slope cap of `max(2 S, 5 × 10⁻⁴)`. Same path at every level and in every patch, so trunks
   are continuous across seams and levels.
3. **Planform** (drawing only). Sine-generated meanders (Langbein & Leopold 1966),
   `θ = ω sin ψ`, in closed form with Bessel coefficients: along-axis shift
   `(λ/2π)·Σ J₂ₖ sin 2kψ / k / J₀`, lateral offset `−(λ/2π)·2 Σ J₂ₖ₊₁ cos (2k+1)ψ / (2k+1) / J₀`,
   so a point is a pure function of `(piece, ψ)`. Per node: `W = 7.2 Q^0.5` (Moody & Troutman
   2002); `λ = 11 W` × U(0.7, 1.3) (Leopold & Wolman 1960); sinuosity
   `1 + 1.2·e^(−1.2 r)·jitter·(1 − 0.75 b)/(1 + W/2500 m)` with `r = S / (0.013 Q^−0.44)`
   (Leopold & Wolman 1957 meandering–braiding threshold) and `ω` from `1/J₀(ω)`; braiding
   `b = smoothstep(1, 2.5, r) × smoothstep(5, 30, E)` (steep and sediment-rich: the
   erosion-rate proxy), drawn as two extra threads splitting off the main channel around bars;
   floodplain half-width `(belt + W/2)·(1 + 1.5·lowland) + W`, so it scales with `Q^0.5`.
   Parameters interpolate along a piece (a tributary keeps its own until the last ~1.5
   main-stem wavelengths), and the phase is integrated with the local wavelength from hashed
   phases at each mouth, so the planform is continuous through confluences, patches and tiles.
4. **Drawing.** At detail zooms, river tiles draw trunk pieces along their planform (vertices
   at fixed phases per piece and zoom, and no step longer than 32 pixels, less than a tile's margin; meanders fade out below 4–10 px per wavelength, where the
   formula reduces to the axis). It does not depend on patches, so trunks do not jump when
   patches land. Detail channel cells within two cells of a trunk axis carrying ≥ 30 % of its
   area are the trunk's own and are not drawn; tributaries reaching one end on the drawn
   trunk; coarse polylines within half a spacing of a trunk that follows them are hidden.

**Results** (`terraforge`, Standard; trunk site 0 at 38.4° N 161.2° E, Q ≈ 7 800 m³/s, braided,
in 700 m coarse relief; 300 km window at 1 km, 60 km at 250 m):

| | before | after |
|---|---|---|
| Thalweg within 1 cell of the trunk axis, 1 km | 30 % | 85 % |
| … 250 m | 15 % | 100 % |
| Trunk-sized drainage area within 1 cell, 1 km / 250 m | 19 % / 3 % | 78 % / 100 % |
| Hack exponent, 1 km / 250 m (target 0.50–0.65) | 0.49 / 0.54 | 0.50 / 0.53 |
| Level-0 rim leakage of major inflow | 0 % | 0 % |
| Level-0 / level-1 mean-constraint error | 61 / 23 m | 87 / 34 m |

Site 1 (46.3° N 68.8° W, Q ≈ 7 500 m³/s, meandering, 850 m relief): thalweg within 1 cell
16 → 97 % at 1 km and 8 → 98 % at 250 m; Hack 0.50 / 0.49 → 0.50 / 0.49; level-0 / level-1
mean-constraint error 24 / 16 → 59 / 22 m. With `u` fixed at `u0` on trunk cells (an earlier
version) site 0 reached 90 % at 1 km but the level-0 error doubled (121 m) and the eroded
land mean of the old-upland `spur_preview` site 3 dropped by ~300 m (3 618 → 3 322 m); the
0.25–4× band gives 3 523 m.

Planform over the whole network (measured on the drawn lines, 7 312 pieces): sinuosity p10
1.02, p50 1.28, p90 1.82, p99 2.10 (30 % above 1.5); meander wavelength / width p10 9.3,
p50 11.4, p90 14.1 (target 10–14); bend radius / width p25 2.2, p50 2.7 (target 2–3); 8.5 %
of trunk length braided.

The remaining 1 km misses are at one confluence (the tributary pinching in puts the
cross-section's low point on the other channel) and upstream of a coarse lake whose fixed level
holds the trunk above the surrounding carved floor. The level-0 mean-constraint error grows
because the trunk floors stay below the coarse surface along their whole length (deep
valleys); the low-pass relief still matches (relief / target 1.07).

**Re-check on engine 0.16.4 (after the tectonics, sea-level and hydrology changes on master).**
The new `terraforge` world exposed three ways a trunk lost its area inside a patch, leaving
CHAN cells with almost no drainage area that the u-band then integrated into ridges up to 2 km
high along the channel (site 0 fell to 25 % at 1 km and 0 % at 250 m):
1. The 2.5-cell extension of an upstream piece into its downstream piece could end on a cell the
   downstream piece's own path skipped (a diagonal corner). That cell had no successor, so it
   became a fixed base level in mid-patch swallowing the trunk. Now a run that stops inside the
   domain links to its lowest claimed neighbour below it.
2. Lake cells are not trunk nodes, so a trunk leaving a coarse lake starts at the shore with a
   piece of its own, while the lake is a sink in the solver. The area draining from lake cells into
   a trunk node (`Piece::lake_in`) is now injected where that piece starts inside a patch.
3. A trunk cell whose upstream path cells all stayed out of the channel (detail lake cells, or
   cells left free because a lake level sits above the profile) gets the trunk's area again.

Results with the fixes (300 km window at 1 km, 60 km at 250 m; before → after):

| site | location | thalweg within 1 cell, 1 km | 250 m |
|---|---|---|---|
| 0 | 36.9° S 119.9° W, Q ≈ 7 800 m³/s, sinuosity 1.77, floodplain ±8.2 km | 31 → 96 % | 17 → 33 % |
| 1 | 52.0° N 157.1° W, Q ≈ 7 300 m³/s | 25 → 50 % | 7 → 30 % |
| 2 | 2.8° S 60.1° E, Q ≈ 6 900 m³/s, braided | 22 → 85 % | 11 → 100 % |
| 3 | 2.8° S 35.3° W, Q ≈ 6 400 m³/s | 22 → 75 % | 9 → 32 % |

Site 1 and 3 misses are where the trunk axis runs over detail sea near its mouth (cross-section
heights below 0 m: drowned lower valleys), so the window has no carved thalweg to find. Site 0 at
250 m carries the trunk's area on the axis (98 %), but the channel floor sits 3–20 m above a wide
low floodplain beside it (an open item; capping the channel slope at the floodplain cap did not
help). Network planform: sinuosity p10 1.02 / p50 1.20 / p90 1.78 / p99 2.08; λ/W p10 9.2 /
p50 11.5 / p90 14.4; bend radius / W p25 2.3 / p50 2.8; 10.9 % of trunk length braided
(6 179 nodes, 6 736 pieces, 354 000 km of axis).

**Cost.** `Coarse::new` +0.4–0.6 s per Standard world (once; the trunk profile samples the
plain sampler every 2 km). Patch solve time within noise of before (rasterisation is
O(path length × 4/cell)). River tiles: trunk planform adds the polyline evaluation of the
pieces touching the tile (see the PR for timings).

**Determinism.** The trunk network is sequential and a pure function of the world; a patch
reads only global piece geometry (`rasterize` is a pure function of the trunks and the domain);
tile vertices are fixed per piece and zoom; trunk ownership of a detail cell is the nearest
axis sample under a total order. `trunks_continuous_and_order_independent` checks continuity
of axis, profile and planform at every joint and request-order independence of a cascade
around the largest trunk. `rivers_first` is a `DetailParams` field, so persisted patches from
before are not reused.
## Persisting solved patches

**Question.** Patches live only in the per-process LRU. Is a disk cache worth it?

**Measurements** (Standard `terraforge`, highest range; single thread, other builds running;
`cargo run -p terraforge-worldhost --release --example patch_cache_bench`):

| Level | Cells | Solve (1 core) | Raw | Encoded (shuffle + deflate) | Encode | Decode |
|---|---|---|---|---|---|---|
| 0 (4 km) | 384² | 1.5–2.4 s | 1.18 MB | 0.78 MB (66 %) | 39 ms | 8 ms |
| 1 (1 km) | 512² | 3.5–5.0 s | 2.10 MB | 1.07–1.58 MB (51–75 %) | 54–81 ms | 8–10 ms |

Plain gzip/xz of the raw f32 fields only reach 85–90 %; byte-plane shuffling first gets
51–75 %. A 3 × 3 z8 view needs ~8 level-1 patches plus their level-0 parents (~7 s wall on
24 threads, ~20–30 s on an 8-core laptop's half-pool; 1–2 min single-threaded in the web
worker); the first deep zoom also bakes the 4 km level within 1500 km (10–30 patches). A
session over a few ranges touches 50–150 patches, 75–200 MB encoded.

**Decision: yes on desktop.** Reading a patch back is ~500× cheaper than solving it, so
reopening a project (patches are pure functions of the world, and the world is regenerated
bit-identically) or returning to a range after LRU eviction shows detail relief immediately.
Implemented in `worldhost::patchcache`:

- Files in `<app cache dir>/detail-patches`, 1 GB cap (~700 level-1 patches), LRU by
  modification time (touched on read), pruned at start-up and every 16 writes. Write-then-rename.
  Never part of the `.terracana` file: it would bloat a recipe-sized file by orders of
  magnitude for data that can always be recomputed.
- Key `(engine version, world fingerprint, solver probe, level params, patch id)`. The world
  fingerprint hashes the config, time, mesh size, elevation, runoff, ice and lakes; the probe is a
  3-iteration 20² solve of a real patch on that world (4 ms), so changes to the solver or its
  inputs invalidate entries even without an engine version bump.
- Payload checksum and key hash in the header; a corrupt or foreign file is ignored and the
  patch re-solved. `detail::tests::loaded_patches_are_bit_identical` checks a fresh service
  reads every patch back from disk, bit-identical to the solved ones, and renders the same tile.
- A job's own patches are read before planning, so stored patches do not pull in their
  parents.

**Web: not yet.** IndexedDB is asynchronous while the solver step is synchronous inside the
wasm worker, so it needs a prefetch protocol (worker asks JS for keys before `detail_step`)
and quota handling. Worth doing next: on the web a level-1 patch costs several seconds of the
only engine thread.

## Web: the engine worker blocks during a solve

One level-1 patch (≈ 4–8 s in wasm) runs between messages in the single engine worker, so tile
and inspector requests wait for it. Options considered:

- **Dedicated detail worker.** A second worker with its own wasm instance would need the world:
  regenerating it from the recipe costs as much as the original generation, and there is no
  world snapshot format yet (mesh, elevation, hydro and config would suffice for
  `solve_patch`). Patches would come back as `encode`d buffers (`patchcache`), which also
  gives the IndexedDB cache its format. Best long-term fix; not implemented here.
- **Smaller web patches** (256-cell cores): halves the stall but makes web relief differ from
  desktop relief.
- **Cooperative solve**: split `solver::solve` into resumable iterations (40 per patch) so a
  step yields every ~100 ms. Lowest effort, but touches `solver.rs` (being reworked).

## Open questions

- **Straight trunks at 250 m.** Solved for trunks (≥ 5 × 10⁴ km²) by rivers first (R14);
  smaller rivers with nearly flat valleys can still align with the grid.
- **Relief calibration.** `ReliefModel` is calibrated to this engine's net surface uplift
  (E p90 ≈ 60 m/Myr), not Earth rates; if tectonics changes its uplift scale, `e0` must
  follow. `crust_age` dates crust, not orogeny; an orogen-age field would make the
  old/young split more direct than the 20 Myr uplift window.
- **Safety cap.** Find why isolated blocks occasionally escape both constraints (likely
  regions whose only outlets are far, steep paths) instead of capping them.
- **Rim leakage.** 0–7 % of major inflow area still returns to the rim within 12 cells on
  most patches, 14–27 % on a few (where the coarse river runs along the patch edge).
- **Coastlines.** The sea mask is the existing coast-warped sampler. The eroded surface
  does not move coastlines, but deltas and fjords are not resolved at fine scale.
- **wasm.** The code is wasm-safe (no threads required, no `Instant`). Peak scratch per
  512² patch is ≈ 30 MB; on the web, 256-cell patches would bring that to ≈ 9 MB.
