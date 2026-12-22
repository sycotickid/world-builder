# Handoff: high-detail regions (`feature/region-detail`)

Owner request: "an option to generate a high detail terrain for just that area" when zoomed into a
~100 km region, so deep zoom and exports of small areas are not interpolated from 250 m.

## Status

Implemented, PR open against `master` (not merged; the owner reviews it). Design and measurements:
`docs/design/region-detail.md`; SPEC §7.4 ("High-detail regions"), §8 and the changelog entry
`v0.4.17-region-detail`.

- 62.5 m cascade level (`detail_view::REGION_LEVEL = 3`) solved only inside user-picked boxes;
  levels 0–2 unchanged (no ENGINE bump: world output, goldens and default exports are unchanged).
- Host: `DetailService::{plan_region, generate_region, remove_region, known_patches}`, region
  jobs in the detail queue (parked while tile jobs run), pinned patches, progress in
  `detailStatus().regions`. EngineAPI `detailRegionPlan/Generate/Remove` on Tauri and wasm.
- Tiles z ≥ 11 blend the region level into the 250 m level (continuous at the edge); detail
  exports ≤ 87.5 m/px use it where generated.
- UI: Layers → Relief & view (current view or drawn rectangle, estimate, progress, cancel,
  remove), map outlines, export dialog row.
- Web fix found on the way: detail status polls (every second) counted as waiting calls and
  restarted every wasm patch solve longer than ~0.85 s; polls are now `quiet` calls.

## Owner decisions (defaults chosen)

- Finest resolution 62.5 m (alternative 31.25 m: same cost per patch, 4× per area).
- Limits: 200 km desktop / 100 km web per side; 640 / 192 MB for all regions' 62.5 m patches;
  8 regions; regions are session state (not saved in the project).

## Left

- Alluvial fans / debris-flow channels at the region level (deposition at mountain fronts).
- River vector tiles from the region level (they use 250 m).
- Saving regions with the project; IndexedDB patch cache on the web.
