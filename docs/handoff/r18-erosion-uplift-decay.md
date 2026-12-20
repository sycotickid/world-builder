# Handoff: R18 erosion calibration and long-run uplift decay

Branch `feature/r18-erosion-uplift-decay`, PR #8, base `master`. The owner approved merging it to
master first (before R23); the orchestrator merges it through the API once CI passes.

## Status
Rebased onto master (664b78e, engine 0.14.1). Engine **0.16.0** (same output as the research
build 0.15.18), goldens re-blessed, SPEC v0.4.9. Results, ledger, deviations from the design and
the decisions for the merge: `docs/research/r18-erosion-calibration-uplift-decay.md` §9.

## Label fix
The first version of the notes called the ledger's largest flux (≈ 8 km³/yr) "collisional
thickening". R23's split ledger shows it is mostly flat-slab far-field shortening (5–9 km³/yr)
and continental arcs (≈ 3 km³/yr); continent–continent collision adds only 0.1–0.2 km³/yr. The
research note, the research README, the SPEC changelog and the open-PR review guide now say so.
No code label used the word.

## Decisions taken for the merge (see §9)
- Burial kept (compaction and cementation of cover below 1 km; mass-conserving).
- Two-cell margin strip kept as the stand-in for margin support until R20/R21.
- Erosion strength stays at K = 7.25 /Myr (+30 %); the denudation deficit is a resolution effect.

## Commits
1. `diag(R18)` continental mass ledger (no output change).
2. `feat(R18)` no inland crust regrowth, deep-cover burial, physical erosion units, K +30 %,
   idle belts 70 Myr.
3. docs (this note, research results).
4. merge preparation: engine 0.16.0, label fix, decisions.

## How to reproduce the numbers
```sh
CARGO_BUILD_JOBS=2 cargo build -p terraforge-worldcore --release --example longrun --example preview --example scorecard
target/release/examples/longrun /tmp/lr terraforge 3000 250        # ledger + hypsometry every 250 Myr
PREVIEW_TERRAIN_ONLY=1 target/release/examples/preview /tmp/p kepler  # relief gate ([profile] line)
target/release/examples/scorecard terraforge,alpha,kepler,beta standard 2000 /tmp/s2000.md
```

## Left / open
- R23 rebases onto this after the merge (owner's order) and takes the next engine version.
- Recalibrate R13 (PR #2) `*_REF` constants after the existing PRs merge (owner's decision).
- R21 (rift history) and R20 (flexure) replace the margin strip.
- Denudation rates remain below Earth targets; Step 4 (m/n = 0.5) not attempted.
