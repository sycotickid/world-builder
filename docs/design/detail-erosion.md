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

1. Route water to the D8 steepest-descent receiver on the current surface. The slope
   comparison is jittered by a hash of the global grid cell (`d8_jitter`), so channels do
   not lock onto the 8 grid directions.
2. Build a topological order with donor lists and a BFS from the base levels.
3. Accumulate runoff-weighted drainage area. The runoff weight is the world's
   `hydro.runoff_mm`, so wet flanks incise more deeply.
4. Integrate `h = h_receiver + min(u·max(A, A_crit)^(−m), S_max)·d`, starting from the base
   levels.
   - `A_crit` (0.5 km²) is the channel-head area. Hillslopes above it are planar rather
     than having a gully in every cell.
   - `S_max` (0.75) is the talus limit.
5. Apply the low-pass constraint on `u = U/K`:
   `u *= (blur(target − h_outlet) / blur(h − h_outlet))^0.6`. Here `h_outlet` is the
   height of the base level each cell drains to, and the blur is a triple box (σ ≈ the
   constraint scale).

   Uplift is the only free field, and it ends up wherever it is needed to keep the coarse
   world's large-scale elevation. This plays the role of the uplift-from-elevation
   inversion in Cordonnier 2016.

The re-route / re-integrate loop lets captures and divide migration happen. After about 40
iterations the network is dendritic, and the interfluves between tributaries are the spurs.
The surface is pit-free by construction: every cell sits above its receiver. Base levels
are the sea (`target < 0`), coarse lakes (fixed at `lake_level`) and the patch rim (fixed at
the target).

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

## Results (seeds `terraforge`, `alpha`, Standard)

PNGs are written by
`cargo run -p terraforge-worldcore --release --example spur_preview -- <out> terraforge,alpha 1 500 [bench]`.

For each of the 3 highest regions the preview writes two images:
- `<seed>_<k>_1km.png`: a 500 km window at 1 km.
- `<seed>_<k>_zoom.png`: a 160 km window at 250 m.

Each image has four panels: coarse barycentric, the current `Sampler::elevation`, the eroded
surface, and the eroded surface with drainage area > 300 km² in blue and patch seams in red.

**1 km.** This works well. A clear main divide appears, with side spurs branching off it at
2–10 km spacing and dendritic tributary valleys between them. Trunk rivers run to the coast
along the coarse lowlands. No seams are visible at the red patch boundaries. The current
noise detail, in comparison, is lumpy, with no drainage.

The land mean stays within about 30 m of the current sampler (and within about 50 m of the
coarse surface). For example, on site 1 of `terraforge` the land mean is 2908 m coarse and
2862 m eroded, against 2862 m for the current sampler. Peaks rise to 6.2–8.6 km above
coarse cells of 4.1–5.7 km, with valleys
cut correspondingly deep. That is Himalayan relief, plausible for the world's highest
ranges but probably too much for ordinary ones (see the open questions).

**250 m.** Dendritic gullies and planar hillslopes appear within the 1 km spurs. This is
weaker than 1 km:
- Some straight D8 segments and polygonal ridge outlines inherited from the coarser levels
  remain.
- Hillslopes are uniformly at the talus limit, so it looks rougher than real terrain.
- Faint seams can show where two level-2 patches disagree about small catchments.

## Cost

Numbers below are wall-clock times from the example on a 24-thread desktop. Other jobs were
running at the same time, so treat them as upper bounds.

| Request | Pixels | Patches (all levels) | Time |
|---|---|---|---|
| 500 × 500 km at 1 km | 500² | 12–13 | 6–15 s |
| 160 × 160 km at 250 m | 640² | 17–22 | 10–19 s |
| 770 × 1000 km at 2 km (cascade 4→2 km) | 385 × 500 | 17 | 8.3 s |
| 770 × 1000 km at 1 km (4→1 km) | 770 × 1000 | 26 | 12.9 s |
| 770 × 1000 km at 500 m (4→2→0.5 km) | 1540 × 2000 | 67 | 27.5 s |
| 1000 × 1000 km at 2 km (`alpha`, 30° N) | 500 × 500 | 21 | 6.9 s |
| 1000 × 1000 km at 1 km (`alpha`) | 1000² | 30 | 10.9 s |
| 1000 × 1000 km at 500 m (`alpha`) | 2000² | 92 | 34.9 s |

(The bench box sits at 81° S, so `GeoBox::around` clamps its width to 770 km. Wall-clock
parallelism is limited: the level-0 patches must finish before level 1 starts, and a
request needs only a few patches per level. The `alpha` rows are a true 1000 km box: about
11 s at 1 km and 35 s at 500 m on 24 threads. Expect roughly 2–3× that on an
8-core laptop.)

**Per patch.** A level-1 patch is 512² ≈ 262k cells × 40 iterations. Its single-threaded time
was not measured in isolation; the wall-clock rows above bound it at a few seconds. Profiling
is still to do, but most of the time probably goes into:
- sampling the parent / coarse surface for every cell (Sampler and mesh locate);
- the 2 × 6 box-blur passes of the constraint.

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

- **Relief amplitude.** Steady-state stream power, under a mean-only constraint, makes
  peaks about 1.8× the coarse cell height. We may want to cap it with:
  - a `max_slope` that scales with the coarse orogen age (`geology.crust_age`, `uplift`);
  - an erodibility map (old cratons give low relief);
  - a constraint on the blurred variance as well as the mean.
- **Big rivers crossing patches.** Patches only see drainage area inside their domain.
  Level 0's large patches capture most of it. A cleaner option is to inject the coarse
  `hydro.discharge` as inflow at rim cells where coarse rivers enter.
- **Endorheic basins.** These are drained to the rim unless the coarse mesh marks a lake.
  Coarse sink cells could be added as base levels.
- **D8 artifacts at 250 m.** Options: switch to a jittered D∞ / MFD receiver for the
  finest level, or add a short explicit diffusion and talus pass instead of the single
  smoothing pass.
- **Coastlines.** The sea mask is the existing coast-warped sampler. The eroded surface
  does not move coastlines, but deltas and fjords are not resolved at fine scale.
- **wasm.** The code is wasm-safe (no threads required, no `Instant`). The memory per
  level-1 patch is about 25 MB of f64 scratch. On the web, use 256-cell patches and a
  smaller LRU.
