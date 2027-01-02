# Handoff: high-detail regions (`feature/region-detail`)

Owner request: "an option to generate a high detail terrain for just that area" when zoomed into a
~100 km region, so deep zoom and exports of small areas are not interpolated from 250 m.

## Status

PR #26 against `master`, rebased on 0.16.13, in review (two cold + warm cycles; the coordinator
merges). Design and measurements: `docs/design/region-detail.md`; SPEC §7.4 ("High-detail
regions"), §8 and changelog v0.4.23. No engine bump: world output, goldens and default exports
are unchanged.

- 62.5 m cascade level (`detail_view::REGION_LEVEL = 3`) solved only inside user-picked boxes.
- Host: `DetailService::{plan_region, generate_region, remove_region, known_patches}`, region
  jobs in the detail queue (parked while tile jobs run), pinned patches with their own budget,
  `ready` checked against the cache (re-queued if a patch is missing), `failed` with a reason,
  regions removed with their world. EngineAPI `detailRegionPlan/Generate/Remove` on Tauri and
  wasm; `ExportResult.detail` says what a detail export really contains.
- Tiles z ≥ 11 and detail exports ≤ 87.5 m/px chain the region levels finest first.
- UI: Layers → Relief & view (current view or drawn rectangle with mouse/pen/touch, estimate,
  progress, cancel, remove, *Export this area*), map outlines, export dialog row that explains
  every case where a file would not get the 62.5 m relief and offers the fix.
- Cold review 1: all 20 findings fixed or answered (see the PR); decisions in the
  coordinator's decision log.
- Warm review 1: N1–N9, re-queue safety, antimeridian exports and test gaps A–D fixed, each
  test checked by mutation (PR body). Batches solve without holding the cache lock; export
  reports count every pixel and only for files with relief; drawing works with mouse and touch
  in the built web app.
- Cold review 2: detail erosion changes only rugged land, and rendering, planning and the
  export report now share one gate (`render::detail_gate`). Plans state the share that
  benefits (refused under 1%, warned under 30%), reports count plain pixels separately
  (`km: null`). Exact box coverage at the edges; sizes on the world's own radius; worlds without
  regions are unloaded first and lost regions are reported; "Export just the high-detail area"
  for crops too wide for 62.5 m pixels; panel layout wraps at 320 px.
- Warm review 2: exported hillshade uses the crop's real pixel size (1× at 62.5 m) with a soft
  roll-off instead of the hard clamp under 1 km pixels, so region exports read like the map;
  full maps unchanged. The detail report is counted while rows render (no work after 100%,
  stops with Cancel). Plan and report share one measure, the mean detail-erosion weight;
  "only a small part is rugged" refusal under 1%. Dropped rows survive reopening and offer
  *Generate again*; in-flight batches never move a failed region back. Patch skipping removed
  (it skipped nothing at ~100 km sizes).

## Owner decisions (defaults chosen)

- Finest resolution 62.5 m (alternative 31.25 m: same cost per patch, 4× per area).
- Limits: 200 km desktop / 100 km web per side; 640 / 192 MB for all regions' patches; 8 regions;
  regions are session state (not saved in the project).
- Exports use only ready regions; `detailErosionKm` is the coarsest resolution among the
  file's detail-eroded pixels (null when none is).
- Low-relief land keeps its plain surface; real detail there is the next PR (design doc lists
  what a physically based approach needs).

## Left

- Alluvial fans / debris-flow channels at the region level.
- River vector tiles from the region level (they use 250 m).
- Saving regions with the project; IndexedDB patch cache on the web.
- Export crops across the antimeridian (existing export limitation): areas across it export as
  their two sides, and Export is off for such a crop.

## Update: areas of any size (`feature/region-size`, engine 0.16.29-region1, SPEC v0.4.43)

The 200 / 100 km limit and the "only a small part is rugged" refusal are gone: both made every
ordinary view fail at once. Areas that do not fit in memory are stored on disk with a record of
their own, and the resolution is chosen per area (4 km to 62.5 m). See "Areas of any size" in
`docs/design/region-detail.md`. `pnpm test:e2e` checks the flow in the web build.

Review round 1: every area has a record of its own (`areas` folder in the patch cache, never
evicted), desktop areas of any size survive a restart, tiles and areas take turns, and areas can
be paused or removed while they are planned. Failure cases have tests in
`crates/worldhost/src/detail/areas/stored_tests.rs`.

Level high ground counts as land that detail erosion changes, in plans, estimates and the search
for the nearest such land (`level_high_ground_is_planned_found_and_solved`).

Left: flat land gets no detail; settings with 16 or 17 digit fractions that Rust code sets itself get
another key after reopening (see the design doc); no export crop across the 180° meridian; web areas end with the
session.
