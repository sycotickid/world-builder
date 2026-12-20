# Handoff: export and WASM audit

Branch: `feature/export-wasm-audit`, from `origin/master` `6e11e49`. Cycle: audit → fix. PR against
`master`, not merged (the owner merges after CI).

**Status: finished.** Findings and fixes are in `docs/audit/export-wasm-audit.md` (EXP-01…EXP-18).
EXP-01…EXP-12 are fixed with tests. No world or export output changed, so `ENGINE_VERSION` and the
goldens are untouched.

Left for the owner:
- EXP-13: should a poster with crop bounds that are not visible fail, or keep falling back to the full map?
- EXP-14: should the web UI say that detail-erosion exports stop at 1 km?

Open follow-ups: EXP-15 (Windows-only file name checks), EXP-16 (DEM tiles in the browser memory
budget), EXP-17 (wasm parity for export bytes), EXP-18 (degenerate GeoJSON rings).
