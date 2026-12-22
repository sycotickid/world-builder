# High-detail regions: 62.5 m terrain for an area the user picks

Status: implemented on `feature/region-detail` (render and export time only; world generation,
goldens and default exports are unchanged). Code: `worldcore::detail_view` (`REGION_LEVEL`,
`blend_finer`, `RegionSource`, `KnownPatches`), `worldhost::detail` (`plan_region`,
`generate_region`, `remove_region`, `known_patches`), `worldexport::raster::with_known_patches`,
UI `apps/ui/src/features/explore/RegionDetailControls.tsx`, `features/export/ExportRegionDetail.tsx`,
`map/regionSync.tsx`. Measurements: `cargo run -p terraforge-worldcore --release --example
region_bench -- <out> terraforge 100,50,25 2`.

## Problem

The detail-erosion cascade ([detail-erosion.md](detail-erosion.md)) stops at 250 m on desktop and
1 km on the web. A 100 km area exported at 4096 px is ~25 m/px, so every output pixel is
interpolated from a 250 m grid (10 × 10 px per cell): ridges look blocky and valleys soft. Map
tiles from zoom 11 (76 m/px at the equator) magnify the same 250 m level.

The fix cannot be "solve finer everywhere": the cost is 16× per 4× refinement, and a planet at
62.5 m is ~10⁷ patches. The user picks the area instead.

## Target resolution

**Default: one more cascade level at 62.5 m** (4× below 250 m, `detail_view::REGION_LEVEL = 3`).

- Real DEMs that users compare against are SRTM-3 (90 m), SRTM-1 / Copernicus GLO-30 (30 m).
  62.5 m sits between them; exports up to ~3 px per cell (≈ 20 m/px) still look sharp.
- **What changes physically at this scale.** The channel head moves from sub-cell to resolved:
  - Channel-head source areas on soil-mantled slopes are 10³–10⁵ m² (Montgomery & Dietrich 1988,
    1992). The solver's channel-head area `A_crit` is 1.2 × 10⁵ m² on active ranges and up to
    ~3 × 10⁶ m² on old ones (`ReliefModel`). At 250 m that is 2–50 cells, so in active ranges
    nearly every cell is a channel. At 62.5 m it is 30–770 cells: hillslopes with the
    diffusive slope law (slope ∝ distance from the divide) above the channel head, and
    stream-power channels below it, are both resolved.
  - Grid-size studies (Zhang & Montgomery 1994; Montgomery & Foufoula-Georgiou 1993) find that
    channel networks and hillslope gradients are represented from ~30 m grids and badly
    biased at 90 m and coarser.
  - **Hillslope diffusion across flow paths.** The steady-state solve integrates heights along
    flow paths only; neighbouring paths are independent, which at 62.5 m shows as one-cell
    notches and parallel streaks on planar slopes. Real slopes are smoothed laterally by soil
    creep, which sets a minimum valley spacing of a few hundred metres (Perron, Kirchner &
    Dietrich 2009; Roering et al. 1999). The region level therefore ends with 12 explicit
    linear-diffusion passes (`REGION_SMOOTH_PASSES`, `D·dt = 0.05 cell²` per pass, Gaussian
    σ ≈ 1.1 cells ≈ 70 m; coarser levels keep 1 pass). With `D ≈ 5 × 10⁻³ m²/yr` this is the
    relaxation of ~0.5 Myr of creep, the timescale on which sub-100 m relief decays.
    Measured: the mean 62.5 m elevation step falls from 20.4 m (1 pass) to 17.1 m (12 passes)
    against 12.0 m for the interpolated 250 m level; the streaks are gone and valleys are V-shaped.
  - Trunk rivers (R14) are rasterised at every level, so they keep their paths at 62.5 m.
- **Not modelled yet:** alluvial fans and debris-flow channels. Fans (radius 1–10 km, Blair &
  McPherson 1994) need a deposition step where confined channels exit onto low gradients; the
  solver is detachment-limited (incision only). This is the next process to add for this level.

**Alternative: 31.25 m** (a 2× step below 62.5 m, constrained at 3 × 62.5 m). A patch costs the
same (512² cells, 6.5 s single-threaded vs 6.7 s at 62.5 m on this machine) but covers a quarter
of the area, so a region costs ~4× (100 km ≈ 200 finest patches, ~25 min on 2 busy threads,
~480 MB). Left as an owner decision; switching is one `DetailParams` in `detail_view::cascade`.

Iterations stay at 40: with 24 the 62.5 m network is visibly less dissected and shows a straight
seam-aligned streak, for ~35 % less time.

## Cost (measured)

Machine: 4 cores shared by ~6 agents (load average 18–20), so times are ~1.5–2× an idle desktop
(compare `detail-erosion.md`: 1.6 / 4.0 / 4.3 s for levels 0–2). Seed `terraforge`, Standard,
highest range (47.9° N, 147.2° E), 1 pass of smoothing except where noted.

Single patch, single thread:

| Level | Cells | Core | Solve | Scratch | Result |
|---|---|---|---|---|---|
| 0 (4 km) | 384² | 1024 km | 3.3 s | 17.5 MB | 1.3 MB |
| 1 (1 km) | 512² | 320 km | 6.1 s | 31.2 MB | 2.4 MB |
| 2 (250 m) | 512² | 80 km | 7.3 s | 31.2 MB | 2.4 MB |
| 3 (62.5 m) | 512² | 20 km | 6.7 s | 31.2 MB | 2.4 MB |
| (31.25 m) | 512² | 10 km | 6.5 s | 31.2 MB | 2.4 MB |

Whole regions (square, from empty caches, 2 threads):

| Region | Patches L0 / L1 / L2 / L3 | Wall | Held (all levels) | Held (62.5 m only) | Peak scratch |
|---|---|---|---|---|---|
| 25 km | 4 / 2 / 4 / 8 (18) | 104 s (95 s with 12 passes) | 38 MB | 19 MB | 62 MB |
| 50 km | 4 / 2 / 6 / 18 (30) | 201 s | 66 MB | 42 MB | 62 MB |
| 100 km | 4 / 4 / 9 / 51 (68) | 385 s | 156 MB | 120 MB | 62 MB |

Cost is about `n_L3 × 6.7 s + parents` of one core; a desktop with 8 cores (4-thread half pool)
does 100 km in ~1.5–2 min. Coarser levels already solved by map tiles (or on disk) are not
solved again: the plan counts them as `cached`, and the estimate only includes the rest. The
time estimate uses `PATCH_SECONDS = [2.4, 5.0, 5.5, 5.5]` s per patch and level divided by the
solver threads (web: one thread, × 1.6 for wasm).

## Limits per platform

| | Desktop | Web |
|---|---|---|
| Longest side | 200 km (~150–200 L3 patches, ~470 MB, ~5 min on 4 threads) | 100 km (~51 L3 patches + 17 coarser, ~10–20 min in the worker) |
| Memory for all regions' 62.5 m patches | 640 MB | 192 MB |
| Regions kept | 8 (oldest removed first) | 8 |
| Solver | the background detail thread (half the cores) | one patch per idle tick of the engine worker |
| Persistence | 62.5 m patches go to the disk patch cache like other levels; regenerating a region after reopening the project reads them back | none (as for other levels) |
| Levels shown in a region | 62.5 m from z11 | 250 m from z9 and 62.5 m from z11 (the web's own tiles stop at 1 km) |

`plan_region` refuses larger areas ("Zoom in further") and areas that would push the regions'
memory over the cap ("Remove a region first").

## Determinism and caching

- **A region does not own values.** Region-level patches are patches of the same global cube
  grid, keyed `(world, cascade, level, PatchId)` like every other level. A patch is a pure
  function of the world and its id (`docs/design/detail-erosion.md` §3). The user's box only
  chooses *which* level-3 patches are solved: every patch whose blend window reaches into the
  box, found by `GeoBox::cover_points` every 1 km (a quarter of the blend band).
- Adding the level did not change levels 0–2: `Cascade::new(0.0625)` has the same parameters for
  them as `Cascade::new(0.25)` (unit test `cascade_levels`), so in-memory and on-disk patches of
  those levels, and every tile and export that does not use a region, are unchanged. The disk
  cache key includes the level parameters, so level-3 entries are distinct.
- Tests (`worldhost::detail::tests`, with small patches so whole regions solve in < 1 s):
  `region_patches_are_pure_functions_of_the_world` (a region's patches are bit-identical to a
  direct `ensure_cascade` solve, its 250 m patches to those map tiles solve, and its 62.5 m
  patches to those of the same box generated after an overlapping region);
  `region_edge_is_continuous_and_tiles_use_it`; `exports_use_region_patches`.
- **Pinning.** Region patches finer than tiles solve (62.5 m; on the web also 250 m) are never
  evicted by the LRU while their region exists, since nothing else would bring them back. While
  a region is being solved, all its levels are pinned (the next level needs its parents).
  Removing or cancelling a region drops its finest patches unless another region needs them.

## How tiles and exports use them

**Blend at the region edge (`detail_view::blend_finer`).** At a point, the finer level's
patches that exist give `Σ wᵢ hᵢ` and the missing ones a weight `m` (the blend weights are a
partition of unity). The height is
`Σ wᵢ hᵢ + m · h_base`: the region level where it is complete (`m = 0`, identical to sampling
that level), the base level where nothing of it exists (`m = 1`), and a smooth cross-fade over
the region level's 64-cell (4 km) blend band in between. So the surface is continuous across
the region's edge (test: at a quarter of the sample spacing the largest step across the edge
shrinks below 0.6× of it, which a hard switch would not), and the region level keeps the 250 m level's mean (it is
constrained to it at 750 m).

**Tiles.** `level_for_pixel_km` gains level 3 below 87.5 m/px (z ≥ 11 on an Earth-sized planet).
`render_tile` renders z ≥ 11 from `RegionSource`: the finest region level the zoom calls for that
has patches, blended into the tile level (250 m; 1 km on the web). Tiles never queue region-level
patches; only the base level's missing patches are queued, as before. Outside regions z ≥ 11
tiles are exactly the 250 m tiles. Each solved batch bumps the detail version, so tiles refine as
the region fills in.

**Exports.** The host hands the export the patches it holds for the world's regions
(`known_patches`, through `worldexport::raster::with_known_patches`; only for `detailErosion`
exports and only when the world has a region). `RasterSpec::enable_detail` picks the base level
from the pixel size as before and, below 87.5 m/px, blends in the region level where it exists
(`StreamingDetail::with_known`). The held coarser patches seed the export's own cache, which only
saves solves (patches are pure functions). Heightmap metadata `detailErosionKm` reports 0.0625.
Exports never solve the region level themselves: a fine export outside regions uses 250 m as
before, so export cost stays bounded by the existing cascade.

**Rivers.** River vector tiles keep using the tile level (250 m); trunk rivers follow the same
fixed paths at 62.5 m. Drawing channels from the region level is a follow-up.

## UI flow

- **Layers → Relief & view** (shown with "Detailed mountains (erosion)" on):
  - *Generate high detail for this area* plans the current view; *Draw area* turns on a
    rectangle tool (drag on the map, Esc cancels).
  - The engine's plan is shown for confirmation ("90 × 89 km at 62.5 m: 37 patches to solve,
    about 2 min, 68 MB."), or its refusal; *Generate* / *Discard*.
  - Each region of the current world is listed with its progress bar ("Solving 20/37") and
    *Cancel*, then "High detail ready" with *Remove*; clicking the entry frames the region.
- **Map:** regions are outlined (dashed orange while solving, solid yellow when ready; the
  proposed area dashed white).
- **Export dialog:** with *Detail erosion* on and ≤ 87.5 m/px, a row says whether the crop (or
  the view) has high detail, shows its progress with *Cancel*, or offers *Generate high detail
  for this area*. The estimate line notes "Inside generated high-detail areas: 62.5 m."
- Progress comes from `EngineAPI.detailStatus().regions`, polled with the existing detail poll.
  Regions live for the session (per world id); they are not saved in the project file. On
  desktop, regenerating one after reopening reads its patches back from the disk cache.

## Web vs desktop

Both run the same code. Desktop solves regions on the background detail thread in batches of one
patch per pool thread (tile jobs run between batches, so panning stays responsive; a parked
region resumes when they are done). The web worker solves one patch per idle tick and yields to
calls, so a 100 km region takes 10–20 minutes of idle time; the progress bar and Cancel work the same.
Measured in the web build (headless Chromium, swiftshader, machine load ≈ 18 on 4 cores): a
95 × 50 km region at 46 N, 145 E took 603 s for 36 patches (≈ 17 s per patch; the plan said
"about 6 min"). Status polls used to count as waiting calls and restarted every patch solve
longer than the 1 s poll interval, so web regions (and long 250 m solves) never finished; polls
are now `quiet` calls that do not interrupt a solve.
The web's base level stays 1 km; inside a region it shows the region's 250 m patches from z9 and
62.5 m from z11.

## Open items

- Alluvial fans and debris-flow channels at the region level (deposition at mountain fronts).
- River vector tiles from the region level.
- Saving regions with the project (the box list is tiny; patches stay a cache).
- An IndexedDB patch cache on the web (see detail-erosion.md).
