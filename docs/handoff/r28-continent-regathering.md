# Handoff: R28 re-gathering of dispersed continents (`feature/r28-continent-regathering`)

Owner-approved follow-up 3 of 4 to R24. Research PR: **do not merge**; the owner reviews it.

## Status
- Done: a slab record (degree 0–2 moments of the subduction flux, 300 Myr sinking time,
  well mixed at the start of the timeline) drives a large-scale mantle flow toward the
  downwellings. Each plate takes the flow as a basal traction in its force balance (keels
  couple 2.5×). The random drive and R24's dispersal flow are unchanged.
- Engine tag `0.16.7-r28` in `crates/worldcore/src/lib.rs` and `packages/engine-api/src/config.ts`.
  Goldens are blessed for it, and the SPEC changelog entry is headed with the tag. The release
  number is assigned at merge.
- Research note: `docs/research/r28-continent-regathering.md` (references, variants, before/after
  on 0.16.7, open items).
- Results (8 seeds × 3 Gyr): assemblies 1.00 → 1.42 per Gyr per seed, share assembled
  0.120 → 0.180, mean tenure 120 → 128 Myr, spacing 544 → 652 Myr. Median plate speed 2.87 →
  3.16 cm/yr, mean seafloor age 62 → 65 Myr, flat slabs 10.0 → 10.1 %.
- R7 means: 0.841 → 0.881 at 400 Myr, 0.846 → 0.825 at 2000 Myr, no hard failures.
- Relief gate: only alpha misses, on coast (236 m, low). The 8-seed mean coast is 294 → 292 m.

## Owner decisions open
- Flow strength: 10 cm/yr (chosen; starting supercontinents break up within 100–350 Myr,
  share 0.18) or 12 cm/yr (Earth's cadence, 1.75 per Gyr and share 0.32, but starting
  supercontinents last up to 440–990 Myr).

## Next
- Rebase onto master as other PRs merge, re-tag `<master>-r28`, re-bless and rerun the checks.
- Re-measure the cadence after R25 (interior-ocean subduction initiation, PR #21) lands.
