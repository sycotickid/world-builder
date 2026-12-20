# Export and WASM audit

Scope: `crates/worldexport` (every module, its tests and example) and `crates/worldwasm`, plus the callers in
`crates/worldhost/src/export.rs` where a finding crosses into them. Base: `origin/master` at `6e11e49`.
Branch: `feature/export-wasm-audit`. Findings are numbered EXP-01 and up.

The review looked for correctness bugs, panics on bad input, determinism hazards, path and ZIP safety,
unbounded allocations and differences between the native and wasm builds.

World output did not change. The engine stays at its current version, the goldens and wasm parity are
untouched, and no export produces different bytes for a request that worked before. The fixes only turn
crashes, hangs, silent failures and impossible allocations into errors. The one exception is the owner's decision on EXP-13: a poster whose
crop bounds are not visible in its projection is now an error instead of a full-map poster.

Severity: **H** = data loss, a crash or a security hole in a normal flow; **M** = a visible malfunction
or a real performance or memory problem; **L** = minor or rare; **I** = information, no defect.

| ID | Sev | Where | Status |
|----|-----|-------|--------|
| EXP-01 | M | `worldexport/src/output.rs:211` `DiskFile::drop`, `request.rs:376` `run_export_to` | fixed |
| EXP-02 | L | `worldexport/src/tiff.rs:88` `TiffStream::new` | fixed |
| EXP-03 | L | `worldexport/src/raster.rs:211` `RasterSpec::validate` (crop finiteness) | fixed |
| EXP-04 | L | `worldexport/src/raster.rs:20`, `:314`, `svg.rs:604`, `tiles.rs:101` (size limits) | fixed |
| EXP-05 | L | `worldexport/src/tiles.rs:105` `tile_list` | fixed |
| EXP-06 | L | `worldexport/src/heightmap.rs:152` `encoding` (metres scale) | fixed |
| EXP-07 | L | `worldexport/src/svg.rs:368` `MapFrame::project` | fixed |
| EXP-08 | L | `worldexport/src/book.rs:385` `Proj::lon_in` | fixed |
| EXP-09 | L | `worldexport/src/tiles.rs` `write_tiles_dir` (removed) | fixed |
| EXP-10 | L | `worldwasm/src/lib.rs:110` `Job::send` | fixed |
| EXP-11 | L | `worldwasm/src/lib.rs:311` `rerun_from` | fixed |
| EXP-12 | L | `worldwasm/Cargo.toml` | fixed |
| EXP-13 | L | `worldexport/src/request.rs:558` (poster crop bounds) | fixed (owner decision) |
| EXP-14 | I | `worldexport/src/raster.rs:70` `DETAIL_MAX_LEVEL` | won't fix (owner decision) |
| EXP-15 | L | `worldexport/src/request.rs:355` `valid_name` | open |
| EXP-16 | L | `worldhost/src/export.rs:521` `check_memory_budget` | open |
| EXP-17 | L | `scripts/wasm-parity.mjs` | open |
| EXP-18 | I | `worldexport/src/geojson.rs` `Geometry::Polygon` | open |

## Fixed

**EXP-01 (M): a disk file that could not be moved into place was reported as written.** Disk exports
write to `{name}.part` and commit in `DiskFile::drop`. The commit does `fsync` and then a rename. If either
step failed, the drop deleted the `.part` file or printed to stderr, and the export still returned `Ok`
with the file in its list. The user was told the export succeeded, but the file was missing. If an older
file had the same name, the old file was left in place, which is worse. A drop cannot return an error, so
the first failed commit on the thread is now recorded and read with
`worldexport::output::take_commit_error()`. `run_export_to` clears the record before it runs and returns
the error afterwards. An error from the export itself still takes precedence. The host's own GeoJSON path
with extra layers (`worldhost/src/export.rs`, `write_collection`) checks it in the same way. Tests:
`output::tests::failed_commits_are_reported` and `tests/export.rs::run_export_fails_when_a_file_cannot_be_placed`.
Both block the rename by putting a non-empty directory at the target path.

**EXP-02 (L): `TiffStream::new` panicked on a zero height.** `clamp(1, height)` panics when `height` is 0
because the minimum is then larger than the maximum. `write_geotiff` validates first, but `TiffStream` is
public. It now returns `Error::Invalid` for a zero width or height.

**EXP-03 (L): crops with an infinite right or bottom edge passed validation.** `validate` checked
`x1 > x0`, `y1 > y0` and that `x0` and `y0` were finite, so `[0, 0, ∞, 1]` was accepted, and every pixel
then mapped to NaN coordinates. All four edges must now be finite.

**EXP-04 (L): no size limits for direct library callers.** `worldhost` clamps sizes before it builds a
request: raster sides at most 65 536, posters at most 20 000, cube faces at most 16 384, and 256 px tiles.
`worldexport` itself accepted any `u32`, and its `ExportRequest` is a public serde type. A request such as
`tileSize: 100000` allocated about 40 GB for one tile, and `render_image` and the poster raster computed
`width * height * 4` in `usize`, which wraps on wasm32. Changes:
- `RasterSpec::validate` rejects sides above `raster::MAX_SIDE` (65 536, the host's limit).
- The DEM tile `check` rejects tile sizes above `tiles::MAX_TILE_SIZE` (4096).
- Whole-image buffers use `raster::rgba_len`, which returns an error instead of overflowing.

Every size the app can request is still accepted. Test: `tests/export.rs::invalid_requests_are_rejected`.

**EXP-05 (L): the tile pyramid was listed in memory before anything was written.** `tile_list` built a
`Vec` of every `(z, x, y)`. At the allowed `max_zoom` of 12 that is 22.4 M entries, about 270 MB, allocated
before the first tile. It is now a lazy iterator, and `tile_count` gives the progress total. The write
order and the bytes are unchanged; `dem_tiles_zip_round_trip` and `run_export_from_json_request` still
pass.

**EXP-06 (L): a metres height scale of 0, a negative or NaN scale, or a non-finite offset gave a silent
all-zero heightmap.** `encode` clamped every value to 0, and the sidecar JSON recorded `maxM` as
`null` or infinity. These scales are now rejected with `Error::Invalid`. The host always sends offset
11 000 and scale 2, so the app is not affected.

**EXP-07 (L): `MapFrame::project` divided by zero on an empty closed polyline.** It indexed
`l.points[i % n]` with `n = 0`. Empty lines are now skipped. They draw nothing, so the output does not
change.

**EXP-08 (L): `Proj::lon_in` (chronicle book maps) could loop forever.** It stepped a longitude by 360°
until it fell inside the box. With a non-finite box edge, or a longitude so large that subtracting 360
does not change it, the loop never ends. Values more than 10⁶° from the box are now returned unchanged,
and so are NaN and infinite values. Normal longitudes follow the same path as before. The test is
extended in `book::tests::projection_wraps_longitudes`.

**EXP-09 (L): `tiles::write_tiles_dir` bypassed atomic writes and cancellation.** It wrote with
`std::fs::write` directly, so it skipped the `.part`-and-rename path (HOST-10) and the cancel flag
(HOST-09). Nothing called it; every caller goes through `write_tiles_to` with an `Output`. It is removed.

**EXP-10 (L): progress events on the web could stop after a clock change.** `Job::send` rate-limits on
`Date.now()`, which is wall-clock time. If the clock stepped backwards, `now - last` stayed negative, so
it was always below 50 ms, and every event for the stage was dropped until the stage changed or the job
reached 100 %. A negative gap now counts as time having passed.

**EXP-11 (L): `rerun_from` built JSON by string formatting.** A stage name containing `"` or `\` gave a
confusing parse error. The name is now converted from a JSON string value, and the result for every
valid stage is the same.

**EXP-12 (L): unused dependency.** `worldwasm` listed `terraforge-worldexport` but never used it directly.
It still comes in through `worldhost`. The line is removed.

## Resolved by owner decision

**EXP-13: posters silently ignored crop bounds that were not visible.** For raster exports
(`RasterDef::spec`), crop bounds that are not visible in the projection are an error: "crop bounds are
not visible in this projection". The poster path in `run_export_to` mapped the same case to `None` and
rendered the full map, and the host passed the crop to posters for every projection (it filtered crops
only for raster kinds). So an orthographic poster cropped to the far side of the globe became a
full-disc poster without any warning.

Resolved by owner decision: the app stops sending such crops, and the engine rejects them as a safety net.
- **App and host.** `ProjectionDef::supports_crop` (equirectangular and Mercator) decides where a crop
  applies. The host's `crop` helper drops crops for other projections for posters and vector SVGs as well
  as rasters. In `@terraforge/engine-api`, `CROPPABLE_PROJECTIONS` and `projectionSupportsCrop` hold the
  same list for the UI; the worldhost test `engine_api_lists_the_projections_that_support_crops` fails if
  the two lists differ. In the Export panel the crop toggle is disabled for other projections, with a
  short explanation, and `buildRequest` leaves the crop out. The crop the user set stays in the draft
  and comes back when they switch to a projection that supports cropping; before, switching projection
  discarded it.
- **Engine.** Posters resolve crops through the same `projected_crop` as rasters, so poster crop bounds
  that are not visible are now `Error::Invalid` as well.

Tests: `tests/export.rs::crops_that_are_not_visible_are_rejected_for_posters_and_rasters` and
`only_cylindrical_projections_support_crops`; worldhost
`posters_keep_crops_only_for_projections_that_support_them`; UI `ExportPanel.test.tsx` (disabled control,
crop kept across projection switches) and `actions.test.ts` (crop sent only where it applies).

**EXP-14: detail-erosion exports differ between the web and the desktop by design.** `DETAIL_MAX_LEVEL`
is 1 on wasm32 (1 km) and 2 on native, and `DETAIL_CAP_BYTES` is 160 MB on wasm32 and 768 MB on native.
The same request at under about 1 km per pixel therefore gives different heights on the web than on the
desktop. The sidecar records the resolution used (`detailErosionKm`). According to
`StreamingDetail::passes`, the memory cap does not change the result unless the six-pass limit is
reached. There is no defect in the code. Won't fix by owner decision: the UI will not tell users about
the difference.

## Open (not fixed here)

**EXP-15 (L): `valid_name` accepts names that Windows cannot create.** Names with `<>"|?*` or control
characters, and the device names `COM0`, `LPT0`, `CONIN$` and `CONOUT$`, pass the check. On Windows the
export then fails with an OS error at its first file, which is safe but unclear. These names are legal on
Linux and macOS, so rejecting them everywhere would block exports that work there today. They could be
rejected on Windows only (`cfg(windows)`), or the OS error could be reworded. There is no path-traversal
risk: separators, `.`, `..` and `:` are already rejected, and every name inside a ZIP archive is generated.

**EXP-16 (L): the browser memory budget leaves out DEM tiles.** `check_memory_budget` counts 0 pixels for
`DemTiles`. Today the host always sends zoom 0–4 with 256 px tiles (341 tiles), so this is harmless. If
the UI ever exposes `maxZoom`, zoom 8 alone means 87 k tiles held in memory and then zipped. Count
`tile_count × tile_size²` against the budget.

**EXP-17 (L): wasm parity does not cover exports.** `pnpm test:wasm-parity` compares only the worldcore
golden stages. The export encoders run on wasm through `export_world` and on native through Tauri, and
nothing checks that their bytes match. By construction they should match: chunking is fixed,
parallelism keeps order, there are no timestamps, and the code uses `worldcore::math`. Detail-erosion
exports are the exception (EXP-14). A cheap check would export a small color map, a heightmap and a DEM
tile from a Draft world in Node and compare hashes with a native test.

**EXP-18 (I): degenerate polygons in GeoJSON.** `Geometry::Polygon` writes rings as given. A ring with
fewer than three points would produce an invalid RFC 7946 ring with fewer than four positions.
`band_polygons` did not produce such a ring in the tests, so this is noted only.

## Checked and fine

- **Determinism.** Row chunks are fixed at 64 rows. Every rayon use is an order-preserving
  `into_par_iter().map().collect()`. Ties in `quantize_weights` are broken by index. PNG, TIFF and ZIP
  carry no timestamps, and ZIP entries get `DateTime::default()` and mode 0644. There is no `HashMap`,
  `Instant` or `SystemTime` in either crate. The detail-pass result does not depend on cache history.
- **Paths and ZIP.** Export names are a single validated component. Tile paths inside a ZIP are built
  from numbers. `Output::path` splits only on `/`.
- **Text injection.** SVG text and attributes go through `esc`, and overlay ids are filtered to
  `[A-Za-z0-9-]`. PDF strings use escaped literals or UTF-16BE hex. CSV field names that would need
  quoting are rejected.
- **Cancellation.** Every streamed writer checks the flag on each write. The thread-local flag is only
  read on the export thread, which is the only thread that writes.
- **wasm surface.** Every entry point returns a `JsError` instead of panicking on bad JSON. The
  remaining `expect`s serialize fixed structs.
