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
solver threads (web: one thread, × 2.8 for wasm, `WASM_SLOWDOWN`).

## Limits per platform

These are the limits of areas held in memory, on the web. All others are stored: see "Areas of any size".

| | Desktop | Web |
|---|---|---|
| Longest side in memory | 200 km (~150–200 L3 patches, ~470 MB, ~5 min on 4 threads) | 100 km (~51 L3 patches + 17 coarser, ~10–20 min in the worker) |
| Memory for all regions' patches (every level, overlaps once) | 640 MB | 192 MB |
| Regions of open worlds | 8 (a ninth is refused) | 8 |
| Solver | the background detail thread (half the cores) | one patch per idle tick of the engine worker |
| Persistence | 62.5 m patches go to the disk patch cache like other levels; regenerating a region after reopening the project reads them back | none (as for other levels) |
| Levels shown in a region | 62.5 m from z11 | 250 m from z9 and 62.5 m from z11 (the web's own tiles stop at 1 km) |


## Areas of any size

Until engine 0.16.28 an area could be at most 200 km wide (100 km on the web), and areas with
under 1% rugged land were refused too. Every ordinary view of a world is larger than that, so
"Generate high detail for this area" always answered with an error at once. Views centered on
land were refused as not rugged at 25, 50, 100 and 190 km in 44 to 73% of cases (four worlds).
Now an area of any size works, and the size decides which resolutions are practical.

**Which resolution.** `RegionPlan.options` lists all four levels. Patches needed for the
window of its size with the largest reshaped share (36.3, 24.2 and 13.9% of the three windows, land
and sea), the time at the built-in speed in core-hours, and disk space (engine 0.16.29):

| Area (world "terraforge") | 1 km | 250 m | 62.5 m |
|---|---|---|---|
| 5,000 × 4,000 km | 224, 0.28 h, 0.32 GB | 2,467, 3.7 h, 3.6 GB | 33,942, 52 h, 48 GB |
| 10,000 × 7,000 km | 707, 0.90 h, 1.0 GB | 7,139, 10.7 h, 10.3 GB | 119 GB |
| 20,000 × 10,000 km | 1,046, 1.3 h, 1.5 GB | 10,440, 15.7 h, 15.1 GB | 175 GB |
| Whole planet | 1,749, 2.2 h, 2.5 GB | 15,794, 23.6 h, 22.8 GB | 248 GB |
| 5,000 × 4,000 km, 4 worlds | 198–269, 0.25–0.35 h, 0.28–0.38 GB | 1,884–3,050, 2.8–4.6 h, 2.7–4.4 GB | 37–62 h, 34–57 GB |
| Whole planet, 4 worlds | 1,749–2,042, 2.2–2.6 h, 2.5–2.9 GB | 15,794–18,497, 23.6–27.7 h, 22.8–26.7 GB | 248–295 GB |

Divide the times by the solver threads (half the cores). Whatever takes over 32 GB is refused, so
62.5 m is for smaller areas. The preselected level is
the finest that takes at most 30 minutes and 4 GB, else the coarsest available.

**Planning.** `worldcore::detail::cover::DetailCover` walks the mesh once per world and maps where
the gate is open at all, so a whole planet is planned in seconds instead of sampling every
kilometer. It only leaves out patches without any detail-erosion weight. Nothing in it knows
what detail is made of: if flat land gets detail too, only the gate changes.

**Storage (`worldhost::areafiles`, `patchcache::DirStore`).** Patches keep the format and the keys
of the patch cache. On the desktop an area of any size is stored, so it is there after a restart.
Its patches and its record are in the folder `areas` inside the patch cache. Eviction only looks
at the files beside that folder, so neither this app, a second running one nor an older version
can evict them. The solver reads a batch's parents back from the store, so memory does not grow
with the area. The web uses `MemoryStore`, for areas that do not fit in the patch cache only.

- *Names.* Every area has a name of its own, so two areas over the same ground have two records.
  A file is deleted when no record on disk names it, records of other running apps included.
  Names read from a record count only if they have exactly the form the app gives patches.
- *Space.* At most `AREA_DISK_BYTES`, and `DISK_RESERVE_BYTES` of the disk stay free. Every write
  checks this, also when a map tile solves the patch. A plan also leaves out what unfinished
  areas were promised.
- *Order.* The record is written first, then patches. An area whose record cannot be written is
  refused. Files are written beside their place, synced and renamed. Files no record names (after
  a crash) go back to the evictable ones at the next start.
- *Damage.* When a world opens, and before an export, each file's header (format and key) is
  checked; missing or emptied files are solved again, and the export asks to wait. A file damaged
  behind its header is found when it is read: coarser parents are solved again, and an export
  that had to leave out a finer patch ends with an error that says so.

**Turns.** Tiles and areas alternate, one batch each (one patch on the web), so an area goes on
while the user looks around; the 4 km prefetch waits for both. The list says when an area waits
for another one or shares its time with the map. An area can be paused or removed at any moment,
also while it is planned or its world is opening.

**When files go.** Removing an area; deleting its project, unless another project in the library
has a world with the same settings and time; an engine update (at the first start, and the area
is listed as *generate it again*). Worlds that are only closed keep their areas. If any project in
the library cannot be read, deleting a project deletes no areas. Projects kept outside the
library are not looked at: if one has the same world, its areas have to be generated again.

**Exports and tiles.** `detail_view::PatchLoader` lets `StreamingDetail` read stored patches
when a chunk of rows reaches them, own level, parents and finer levels alike. A patch that
cannot be read is solved (own level) or reported (finer levels, see *Damage*).

**Measured** with engine 0.16.28, before high ground counted as rugged, and not repeated since
(`area_bench`; 4 cores shared with other work, so wall times are upper bounds):

| World "terraforge", 5,000 × 4,000 km | 1 km, whole area | 250 m, first 18% (stopped) |
|---|---|---|
| Patches | 240 | 447 of 2,532 (176 at 250 m) |
| Estimated | 553 s on 2 free cores (1,106 core-seconds), 0.34 GB | 6,838 s on 2 free cores, 3.66 GB |
| Solver time per patch | 4.6 core-seconds (estimate 4.6) | 5.1 core-seconds at 250 m (estimate 5.5) |
| Wall time | 1,848 s (the machine gave it 0.65 cores; load 14–21) | 3,862 s (0.55 cores) |
| Disk | 0.35 GB | 0.67 GB, 1.5 MB per patch |
| Peak memory of the process | 1.07 GB | 1.29 GB, level after about 300 patches |

After the 1 km run the measured times replaced the built-in ones, and the same area was planned
at 1,662 s on the same busy machine. Reopened, the area was ready with nothing solved again. Its
export at 0.8 km (6,017 × 5,000 px, 16-bit PNG heightmap) took 189 s and 41 MB with no patch
solved, and stayed under the solve's peak memory; 32% of it is reshaped.

Plans take 3–4 s the first time in a world with its map and 0.5–1.2 s after, up to the whole planet.
Larger areas than 5,000 × 4,000 km were planned but not solved to the end natively. In the web
build a whole Draft planet at 4 km (227 patches, 178 MB) was solved in about 26 minutes.

**Flat land.** Detail erosion reshapes 20.7 / 24.6 / 33.5 / 21.4% of the land by mean weight on the
worlds terraforge / alpha / kepler / beta (the gate is open on 27.9 / 31.0 / 42.1 / 29.3%; with
engine 0.16.28 it was 17.7 / 22.9 / 31.0 / 20.2% and 24.8 / 29.7 / 39.8 / 28.0%). The
rest of a continent looks the same with and without high detail. The plan states the share for
its area. Detail for flat land is separate work.

**Settings with long fractions.** An area finds its world again by a key over the settings. Reading
a number with 16 or 17 digits from JSON can change its last digit: a continent clicked at
longitude 12.246913578000001 is read as 12.246913578. In the app this does no harm, because
settings reach the engine as JSON, and a value that was read once is read the same ever after (20
million random values). Code that puts such a number into `WorldConfig` itself, for example a mantle
heat of `7.0 * 0.2` = 1.4000000000000001, gets a world that reopens with 1.4 and another key, so
its areas stay listed but do not attach.

## Determinism and caching

- **A region does not own values.** Region-level patches are patches of the same global cube
  grid, keyed `(world, cascade, level, PatchId)` like every other level. A patch is a pure
  function of the world and its id (`docs/design/detail-erosion.md` §3). The user's box only
  chooses *which* level-3 patches are solved: every patch whose blend window reaches into the
  box and that can change a pixel (below). The box is sampled every 1 km (a quarter of the
  blend band) plus every 62.5 m in a band from 4.25 km inside its edges to 250 m outside them
  (`region_points`): a patch's support is an open quadrilateral at least a core wide, so any
  point of the box where it has weight has a square of its support next to it that one of
  those samples falls in. Sampling only the edges cannot be exact (a support can clip a corner
  of the box), hence the outer margin. Test: `region_points_find_every_patch_with_weight_in_the_box`
  (dense probes along and just inside the edges of 0.7–100 km boxes; the old 1 km sampling
  missed patches at the edges of 3 of 40 boxes of 100 km, up to 1.4e-5 of a pixel's weight).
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
  Removing or cancelling a region drops its finest patches unless another region needs them,
  including patches that arrive from a batch or a store read after the removal.
- **Two budgets.** Pinned patches are budgeted by `plan_region` (all regions' patches at every
  level, overlaps counted once, against 640 MB desktop / 192 MB web) and never count against
  the tile-patch cap (`CAP_BYTES`, 640 / 96 MB), so a region larger than the tile cap cannot
  make the LRU evict every unpinned patch each round (endless re-solves). Pinning protects
  patches, not worlds: only 2 finished worlds stay resident on the web (4 on desktop), and
  making room for a new one unloads worlds without regions first; when every candidate has
  regions, the least recently used goes and its regions stay listed as failed ("Dropped: the
  world was unloaded to free memory…"), so the user sees what was lost
  (`eviction_spares_worlds_with_high_detail_areas_and_reports_lost_ones`). The rows survive
  reopening that world (`DetailService::replace_world` keeps failed regions; the test reopens
  it), and a batch still in flight never moves a failed region back to solving or ready
  (`dropped_regions_stay_failed`). Worst case held: both budgets (1.28 GB desktop, 288 MB web).
  Tests lower both caps (`set_caps`): `eviction_keeps_pinned_region_patches`.
- **Ready means held.** Every status poll checks each ready region's pinned patches against the
  cache; a region missing one is queued again (`ready_regions_missing_patches_are_solved_again`).
  A region whose world was released or replaced under its id is removed (a failed one stays
  through a replace), and a panicking solve marks the region `failed` with the reason.

## Only rugged and high land gets detail erosion

Detail erosion changes a pixel only where the gate in `render::detail_gate` opens: relief above
350 m (full at 650 m) and base elevation above 50 m (full at 250 m), on land. The relief is the
interpolated coarse relief, plus up to 700 m on high ground (`World::erodible_relief`), which is
rugged inside its cells even where it is level from cell to cell.
Rendering, planning and reporting share that one function (`render::detail_gate`,
`detail_gate_possible`, `detail_gate_at`), so they cannot drift apart:

One measure says how much detail erosion changes an area, in the plan and in the report: the
**mean detail-erosion weight**, the gate's value (0 to 1) averaged over the area. A pixel where
the gate is half open counts as half detail eroded and half plain. A share of pixels where the
gate is open at all would overstate it: a box full of foothills with the gate barely open
would say "30% rugged" while its relief changed by under 5%.

- **Plan.** `RegionPlan.benefit` is the mean weight over 64 × 64 samples of the box. The dialog
  shows it before Generate ("Detail erosion reshapes about 12% of it…") and warns under 30%.
  At 0 nothing would change: the plan is `flat`, names the nearest rugged or high land, and the dialog
  offers to go there. Every patch with weight anywhere in the box is solved. For boxes over
  the memory limit the mean is taken over `DetailCover`'s map instead.
- **Report.** The export adds up the weight per level (`DetailView::tally`), so `detailLevels`
  gives each level the mean weight of the pixels it covers and `{km: null, share}` the rest
  ("no detail erosion (low relief or water)"); `detailErosionKm` is the coarsest level with any
  weight (null when none has). It never claims more than the file holds: a sea pixel inside a
  region is reported plain, not 62.5 m.

**Why the gate exists.** The stream-power solver works on the coarse surface's relief: on low
relief its incision and diffusion add noise-scale channels that look like artifacts (terraced
plains, channels on lakes and in the sea), and the base elevation floor keeps coastlines exactly
those of the plain sampler. **A physically based low-relief approach** (a separate change) would
need: a depositional model (floodplains, alluvial fans, deltas: sediment transport capacity
with deposition where slope drops), meandering and avulsion for channels on gentle slopes,
lakes as filled depressions with outlets instead of breached sinks, coastal processes (beach
ridges, dunes) at the land edge, and calibration of the relief threshold against those, so
that the gate can fade out instead of acting as an on/off switch.

## How tiles and exports use them

**Blend at the region edge (`detail_view::blend_finer`).** At a point, a region level's
patches that exist give `Σ wᵢ hᵢ` and the missing ones a weight `m` (the blend weights are a
partition of unity). The height is `Σ wᵢ hᵢ + m · h_below`, where `h_below` is the same blend
of the next coarser region level, and finally the base level: the finest level where it is
complete (`m = 0`, identical to sampling that level), the next level where nothing of it
exists (`m = 1`), and a smooth cross-fade over the level's blend band in between. So the
surface is continuous across the region's edge (test: at a quarter of the sample spacing the
largest step across the edge shrinks below 0.6× of it, which a hard switch would not), the
region level keeps the 250 m level's mean (it is constrained to it at 750 m), and a region
with only 250 m patches keeps them next to a region with 62.5 m ones (the chain does not fall
straight to the 1 km base on the web).

**Tiles.** `level_for_pixel_km` gains level 3 below 87.5 m/px (z ≥ 11 on an Earth-sized planet).
`render_tile` renders z ≥ 11 from `RegionSource`: every region level the zoom calls for that
has patches, finest first, blended into the tile level (250 m; 1 km on the web). Tiles never
queue region-level patches; only the base level's missing patches are queued, as before.
Outside regions z ≥ 11 tiles are exactly the 250 m tiles. Each solved batch bumps the detail
version, so tiles refine as the region fills in.

**Exports.** The host hands the export the patches it holds for the world's *ready* regions
(`known_patches`, through `worldexport::raster::with_known_patches`; only for `detailErosion`
exports). Patches are `Arc`-shared with the host cache, not copied. A region still solving
contributes nothing, so a file never mixes 62.5 m and 250 m inside one area; the dialog says
to wait. `RasterSpec::enable_detail` picks the base level from the pixel size as before and,
below 87.5 m/px, blends in the region levels where they exist (`StreamingDetail::with_known`).
The held coarser patches seed the export's own cache, which only saves solves (patches are pure
functions). Exports never solve the region levels themselves, so a fine export outside regions
uses 250 m as before and export cost stays bounded by the existing cascade.

**What the file contains.** A detail raster that contains relief (heightmaps, normal maps,
color maps of an elevation layer or with hillshade; a biome or climate map without hillshade
reports nothing) is counted while it renders: each chunk of rows, once its patches are solved,
adds every pixel's weight to the finest level whose patches fully cover it
(`RasterSpec::tally_rows`, parallel per row and folded in order). So the report costs about as
much as sampling the gate once per pixel, progress reaches 100% only when the count is done, and
Cancel stops the count with the rows (`detail_reports_are_counted_while_rows_render`,
`cancelling_stops_the_detail_count`). Heightmap metadata gets `detailErosionKm` = the coarsest
resolution any pixel has (0.0625 only when the whole raster is covered) and, when the file
mixes resolutions, `detailLevels` (`[{km, share}]`, finest first). The export result
(`ExportResult.detail`) carries the same for heightmaps, colour maps and normal maps, and the
dialog shows it ("Relief in the file: 62.5 m over 80%, 250 m over 20%.").

**Hillshade in exports.** A shaded color map multiplies land by a Lambertian light factor with
a vertical exaggeration of `3·√px` (pixel size in km) from 1 to 30 (`maps::hillshade`). Crops
and azimuthal views use their real pixel size at the center (`RasterSpec::pixel_km`); other
full maps keep the equatorial one (circumference / width), so their output is unchanged. Under
1 km a pixel shows nearly true slopes, and a 62.5 m crop of steep rugged land has many slopes
the old clamp to [0.45, 1.25] would flatten to its limits (13% of land pixels at 1×, 54% at the
26.6× the full-map rule gave such a crop). For those the light factor rolls off with `tanh`
towards 0.35 and 1.3 instead, so steep slopes keep their texture: 1.3% / 1.5% of land pixels
sit within 0.01 of the old limits, like a full map's 0.6% / 2%
(`crops_and_full_maps_with_equal_pixels_shade_alike`,
`fine_crops_use_true_slopes_and_full_maps_are_unchanged`, `soft_shading_keeps_steep_slopes_apart`).

**Rivers.** River vector tiles keep using the tile level (250 m); trunk rivers follow the same
fixed paths at 62.5 m. Drawing channels from the region level is a follow-up.

## UI flow

- **Layers → Relief & view** (shown whenever the engine supports regions; with "Detailed
  mountains" off a hint says the map needs it, exports use regions either way):
  - *Generate high detail for this area* plans the current view; *Draw area* turns on a
    rectangle tool (mouse, pen or touch; pointer capture, so releasing outside the map still
    ends the drag; the live rectangle and its size in km are shown; Esc cancels wherever the
    focus is). Boxes across the antimeridian keep their true width.
  - The engine's plan is shown for confirmation ("90 × 89 km at 62.5 m: 37 patches to solve,
    about 2 min, 68 MB."), or its refusal; *Generate* (disabled while starting) / *Discard*.
    A proposal is dropped when the world changes.
  - Every region is listed with its progress bar ("Solving 20/37") and *Cancel*, then "High
    detail ready" with *Export this area* and *Remove*; a failed one shows its reason with
    *Generate again*, which plans the same bounds (shown like any proposal) and, once
    generated, removes the failed row. Regions
    of other worlds are listed too ("Another world: …", *Remove*), since they share the memory
    budget. Clicking an entry of the current world frames it.
- **Map:** regions are outlined (dashed orange while solving, solid yellow when ready, dotted
  red when solving failed; the proposed area and the drag rectangle dashed white). While
  drawing, map panning and the browser's touch panning (`touch-action: none` on the canvas) are
  off; the click the browser sends after a mouse drag is swallowed (for 300 ms) so it does not
  inspect the point and leave the Layers panel.
- **Export this area** opens the Export tab with the area as crop, *Detail erosion* on and one
  pixel per 62.5 m cell at the center, or 250 m, 0.8 km or 2.5 km for coarser areas (at most
  65,536 px a side; 16,384 on the web). It keeps the chosen kind if it
  uses detail relief (heightmaps, colour map, normal map), else picks a 16-bit PNG heightmap,
  and switches to equirectangular unless the projection is already Mercator. A colour map of a
  layer without relief gets *Blend hillshade*, so the file shows the relief. An area across the
  antimeridian offers its two sides instead (*Export the part west of 180°* / *east of 180°*).
- **Export dialog** (Geometry section), for the crop:
  - overlapping a ready area: "62.5 m high-detail relief over the whole image" (or "over about
    N% of the image; the rest at 250 m"); or, when the file would not get it, why and the fix:
    *Detail erosion* off (*Use high detail*), pixels coarser than 87.5 m (*Set W × H px*), a
    kind without detail relief (which kinds have it; also for tiles and cube maps, which
    cannot be cropped), a colour map layer without relief (*Blend hillshade*); a partly
    covered crop also offers *Generate high detail for this area* for the whole crop;
  - overlapping an area still solving: its progress, *Cancel*, and "exporting now gives 250 m
    there; wait until it is ready";
  - no area, ≤ 87.5 m/px: "exported from 250 m relief (1 km on the web), interpolated" and
    *Generate high detail for this area* with the plan or refusal;
  - nothing cropped (or an azimuthal / orthographic export): the ready areas as *Export
    high-detail area N* buttons (two per area across the antimeridian).
  - a crop across the antimeridian: *Export* is off, with "the crop crosses the 180° meridian,
    which an export crop cannot", and *Crop to the part west / east of 180°*.
- Progress comes from `EngineAPI.detailStatus().regions`: the existing detail poll, plus a 1 s
  poll while any region is queued or solving, whatever the detail-relief setting or zoom (one
  request at a time).
  Areas held in memory live for the session; stored ones come back with their world.

## Web vs desktop

Both run the same code. Desktop solves regions on the background detail thread in batches of one
patch per pool thread (tile jobs run between batches, so panning stays responsive; a parked
region resumes when they are done). A batch solves from a snapshot of the shared patches and
coarse fields and holds no cache lock, so tiles, the status poll and removing an area never wait
for it; the desktop's detail commands run off the main thread. A panic while a region's job is
planned fails the region; a ready region that loses patches is solved once more and fails if it
still misses them, so it can never be queued over and over. The web worker solves one patch per idle tick and yields to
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
- Areas that outlive the session on the web (IndexedDB).
- Detail on flat land: two thirds of the land and more stay plain (see "Areas of any size").
- Export crops across the antimeridian (an existing export limitation: such a crop maps to the
  full width). Regions across it work on the map and export as their two sides.
