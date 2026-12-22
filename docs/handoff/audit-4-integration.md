# Integration audit 4 (handoff)

Status: PR open against master, not merged. Engine 0.16.13 on master 0.16.12; default output unchanged
(only the golden header moves).

- Findings and evidence: `docs/audit/audit-4-integration.md`. INT4-01 … INT4-04 are fixed here.
- INT4-05 … INT4-08 (substep-dependent collision rates, spill composition, back-arc floor cover, lost
  flood lava) are written and tested on `feature/audit-4-substep-rates` (engine tag `0.16.13-audit4b`, based on this branch),
  which fails `continent_shape` on its single seed (terraforge core_frac 0.696 < 0.70). Land them with or
  after the owner's R9 multi-seed change to that test; rebase, take the next patch version, re-bless.
- If master moves before this PR merges: rebase, take the next patch version in
  `crates/worldcore/src/lib.rs` and `packages/engine-api/src/config.ts`, renumber the SPEC changelog
  entry, re-bless goldens.
- Owner items INT4-09 … INT4-16, chiefly the carbon `*_REF` recalibration (INT4-10) and whether newborn
  microplates should obey the speed caps at birth (INT4-09).
