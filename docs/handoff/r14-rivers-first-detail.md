# Handoff: R14 rivers-first detail tiles (branch `feature/r14-rivers-first-detail`)

**Status: rebased onto master f6af5d4 and released as engine 0.16.4 (SPEC v0.4.13); merging as is per owner (merge train).**

## What and why
Research-cycle feature R14 (`docs/research/README.md`, also hydrology.md HY-2 and
procgen-literature.md L6): coarse trunk rivers are laid down *first* as fixed channel paths in
the detail-erosion cascade, so carved valleys and drawn rivers coincide and trunks stay
continuous across patches; drawn trunks get a realistic planform (sine-generated meanders,
braids, floodplains). Render/export time only: world generation output and goldens unchanged.

## What is done (code)
- `crates/worldcore/src/detail/trunks.rs` (new): trunk network from `hydro.flow_to`
  (runoff-weighted area ≥ `TRUNK_AREA_M2` = 5e10 m² ≈ 635 m³/s), one cubic Bézier piece per
  (reach, upstream trunk donor), valley wander, reference profile (plain sampler every 2 km,
  breached), per-node W = 7.2 Q^0.5, λ = 11 W ±30 %, sinuosity from slope / Leopold–Wolman
  braiding threshold, braid intensity, floodplain half-width; phase tables (local wavelength)
  from hashed mouth phases; `axis`, `planform`, `polylines`, `near`, `rasterize` (patch
  claims, inflow at entries, boundary crossings, floodplain slope caps). Unit tests for Bessel
  / sinuosity / sine-generated length.
- `detail/solver.rs`: new kind `CHAN` + `PatchInput::chan_next`; CHAN cells always drain to
  their successor, heights integrated by the solver (u held within 0.25–4× u0 by the mean
  constraint — this last change was **not yet validated**, see below).
- `detail/mod.rs`: `DetailParams::rivers_first` (default true, part of patch-cache key),
  `Coarse::trunks: Arc<Trunks>`, in `solve_patch`: rasterize trunks, skip duplicate
  parent/coarse reaches near trunk crossings, set CHAN cells (validated acyclic by profile),
  exit roots no higher than profile and the rim around them, inflow injection, floodplain
  smax caps. New test `trunks_continuous_and_order_independent` (**not yet run**).
- `detail_rivers.rs`: `CoarseRivers::with_trunks`, trunk planform features drawn at detail
  zooms (independent of patch state), trunk-owned detail cells not drawn, tributaries snap to
  the drawn trunk, coarse polylines covered by trunks hidden, `vector_pixel_m`.
- `worldhost/src/detail.rs`: river tiles use `CoarseRivers::with_trunks`.
- `examples/river_stats.rs` (new): planform stats, Hack exponent, thalweg coincidence,
  before/after PNGs. `examples/river_tiles.rs` uses trunks.
- Docs: `docs/design/detail-erosion.md` new section "Rivers first …" (results table),
  `docs/SPEC.md` §7.4 bullet "Rivers first (trunks)".

## Numbers so far (terraforge, Standard; before → after), with u fixed at u0 for CHAN
- Network: 6 779 trunk nodes, 7 312 pieces, 393 500 km of axis; `Coarse::new` +0.4–0.6 s.
- Drawn planform: sinuosity p10 1.02 / p50 1.28 / p90 1.82 / p99 2.10; λ/W p10 9.3 / p50 11.4 /
  p90 14.1; bend radius/W p50 2.7; 8.5 % of trunk length braided.
- Thalweg within 1 cell of trunk axis: site 0 (1 km) 30 → 90 %, (250 m) 15 → 100 %;
  site 1 (1 km) 16 → 98 %, (250 m) 8 → 94 %.
- Hack exponent ≈ unchanged (0.49–0.54 → 0.49–0.53).
- Side effect: level-0 mean-constraint error roughly doubles (61 → 121 m at site 0) and
  spur_preview old-upland site 3 eroded land mean drops ~300 m (3618 → 3322 m): trunk floors
  held low. The u-band change (0.25–4× u0 for CHAN) was made to fix this; it needs re-running.
- River tiles: 60 ms/tile z8, 46 ms/tile z6 (before 73 / 65 ms, noisy busy machine).

## Finished (2026-12-19)
- CHAN u-band (0.25–4× u0) validated and kept: site 0 coincidence 85 % (1 km) / 100 % (250 m),
  site 1 97 % / 98 %; level-0 mean error 87 m (was 121 m with fixed u0, 61 m before R14);
  spur_preview site 3 eroded land mean 3 523 m (fixed u0 3 322, before 3 618). No spikes seen.
- `trunks_continuous_and_order_independent` passes: main-stem joints < 1 m; tributary joints
  allowed up to 0.25 W (measured worst 0.12 W: the tributary meets the main stem inside its
  channel with a different frame).
- ENGINE_VERSION 0.15.14 (R12 0.15.12, R13 0.15.13); goldens re-blessed (header only — world
  generation output unchanged, so the relief gate is unaffected). SPEC v0.4.7 changelog line.
- Squashed into one commit on top of master `0972cbf`; design-note results updated.
- Clippy 0.1.97: same `needless_range_loop = "allow"` (worldcore Cargo.toml) and pdf.rs
  zip/enumerate change as `wip/worldcore-audit-fixes`, so the branches merge cleanly.

## Open / for the owner
- Reconcile ENGINE_VERSION and SPEC version at merge time with other feature PRs.
- Cosmetic: small knots where braid threads meet confluences at z8; one coarse lake holds a
  trunk above the carved floor (site 0); small fans of parallel straight detail channels over
  filled flats (also present before R14).
- `cargo fmt --all -- --check` still flags files untouched by this branch (pre-existing on
  master); the branch's own files are formatted.

## Commands
```
cargo build -p terraforge-worldcore --release --examples
./target/release/examples/river_stats <out> terraforge 0 300   # and site 1; RIVER_DEBUG=1 prints misses
./target/release/examples/river_tiles <out>/z8 terraforge 8 3 0
./target/release/examples/river_tiles <out>/z6 terraforge 6 3 0
./target/release/examples/spur_preview <out>/spur terraforge 1 500
```
Before renders (pre-change binary) were in a local scratch dir and are not in the repo; to
reproduce "before", set `rivers_first = false` (river_stats does both automatically).

## Merge train (2026-12-21)
- Rebased onto master `f6af5d4` (engine 0.16.3); ENGINE_VERSION 0.16.4, SPEC v0.4.13. Goldens
  differ from master only in the engine header line (world output unchanged; no detail stages
  in the goldens).
- Re-running `river_stats` on the new world found trunks losing their area in patches (CHAN cells
  integrated into ridges up to 2 km high; site 0 at 25 % / 0 %). Fixed three causes: dead-end
  cells at the end of the upstream extension, trunks leaving lakes (`Piece::lake_in`), and
  trunk cells whose path predecessors stayed out of the channel. Numbers and details:
  `docs/design/detail-erosion.md`, "Re-check on engine 0.16.4".
- Open: site 0 at 250 m (wide floodplain, channel floor 3–20 m above it); the coincidence
  metric counts trunk axis samples over detail sea near mouths (sites 1 and 3).
