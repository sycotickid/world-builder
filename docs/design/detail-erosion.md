# Detail-scale erosion: ridge-and-spur relief (prototype)

Status: wired into deep-zoom map tiles and opt-in exports (render/export time only; see
SPEC §7.4 and §8, `worldcore::detail_view`, `worldhost::detail`). Default world output
and goldens are unchanged. Code: `crates/worldcore/src/detail/`, preview:
`crates/worldcore/examples/spur_preview.rs`.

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
- Lakes are fixed at `lake_level` where the *interpolated* coarse bed lies below the water
  level, so shorelines follow a smooth contour instead of the hexagonal outline of the
  lake's mesh cells.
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
| 0 (4 km) | 384² | 1.11 s | 1.59 s | 17 MB | 1.3 MB |
| 1 (1 km) | 512² | 3.30 s | 3.96 s | 30 MB | 2.4 MB |
| 2 (250 m) | 512² | 3.21 s | 4.27 s | 30 MB | 2.4 MB |

The coarse fields (`Coarse::new`: relief inputs, upstream area, sinks) take 14 ms per
Standard world. The extra time is the relief constraint (two local-σ blurs per iteration)
and the D∞ facet search. Memory went down: buffers are f32 except the integrated height,
blur scratch is reused across iterations, and the D8 jitter is a u32 per cell —
≈ 115 B/cell of peak scratch (`solver::scratch_bytes`) against ≈ 160 B/cell before (≈ 42 MB
per 512² patch). The kept result is 9 B/cell (height, area, receiver direction).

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
     `(engineVersion, worldHash, level, PatchId)`, spilled to the project cache directory.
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
   - river polylines at zoom (they follow the eroded valleys instead of mesh edges);
   - snowline and glacier masks.

   This should be a separate, versioned stage, because it changes world output and goldens.

## Open questions

- **Straight trunks at 250 m.** Large, nearly flat trunk valleys still align with the grid.
  Options: a meander/sinuosity term for `A` above ~10⁴ km², re-drawing the D∞ choice per
  iteration on low-gradient cells, or MFD routing on the floodplain.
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
