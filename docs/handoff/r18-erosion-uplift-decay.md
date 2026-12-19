# Handoff: R18 erosion calibration and long-run uplift decay

Branch `feature/r18-erosion-uplift-decay` (based on `integration/master`, engine 0.14.1), PR base
`master` (integration-master merged as 9b21093). Research PR: **never merge**; the owner reviews.

## Status
Implemented and measured; PR open. Engine 0.15.18, goldens re-blessed, SPEC v0.4.9.
Results, ledger and deviations from the design: `docs/research/r18-erosion-calibration-uplift-decay.md` §9.

## Commits
1. `diag(R18)` continental mass ledger (no output change).
2. `feat(R18)` no inland crust regrowth, deep-cover burial, physical erosion units, K +30 %,
   idle belts 70 Myr.
3. docs (this note, research results).

## How to reproduce the numbers
```sh
CARGO_BUILD_JOBS=2 cargo build -p terraforge-worldcore --release --example longrun --example preview --example scorecard
target/release/examples/longrun /tmp/lr terraforge 3000 250        # ledger + hypsometry every 250 Myr
PREVIEW_TERRAIN_ONLY=1 target/release/examples/preview /tmp/p kepler  # relief gate ([profile] line)
target/release/examples/scorecard terraforge,alpha,kepler,beta standard 2000 /tmp/s2000.md
```

## Left / open
- Owner decisions listed in the PR (keep burial or not; the 2-cell margin strip; K beyond ±30 %).
- Recalibrate R13 (PR #2) `*_REF` constants if this merges (erosion supply changed).
- R21 (stacked on this branch per next-batch.md) replaces the margin strip with rift history.
- Denudation rates remain below Earth targets; Step 4 (m/n = 0.5) not attempted.
