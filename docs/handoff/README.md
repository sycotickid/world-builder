# Session handoff — 2026-12-19

The desktop session that was orchestrating work on Terracana World Builder paused here so work can continue
in another Claude Code session. Every in-flight task committed its work-in-progress (WIP) to a branch on
`origin` and wrote its own handoff note in `docs/handoff/<task>.md` **on that branch**. Read the note before
continuing a task.

## Standing instructions from the owner

- **Autonomy.** Keep working without stopping. Stop only for decisions only the owner can make, and never let
  a question block unrelated work. Use sub-agents for independent work, in parallel.
- **Three ongoing cycles.**
  1. **Audit → fix.** Review the app for bugs, inefficiencies and optimisations; sub-agents fix them. Fixes
     **may be merged into master** once checks pass.
  2. **Science research → feature PRs.** Research geology, tectonics, hydrology and planet formation for
     realism (notes are in `docs/research/`, ranked list R1–R22). Implement each worthwhile feature on **its
     own branch as a PR**. **Never merge these PRs; the owner reviews them.** The one exception is R7, PR #1,
     which the owner explicitly asked to have reviewed, fixed and merged.
  3. **Product review.** Review the app as CEO, marketing, customer analyst, PM and game producer. Write
     proposals, mock-ups and implementation steps in `docs/product/` only. Implementation not requested yet.
- **Realism north star.** Features should emerge from simulation, not be placed by rules.
  - Compact continents with vast oceans; inland relief.
  - Relief merge gate (`cargo run -p terraforge-worldcore --release --example preview` [profile], seeds
    terraforge, alpha, kepler, beta):
    - mean elevation 0–100 km from the coast 250–350 m;
    - land ≥ 2000 m at most 15 %;
    - peaks 6–9 km;
    - interior higher than the coast.
- **Long histories.** Over 1000 Myr, continents spaghettify; they must keep solid shapes over billions of
  years. This is the continent-fix task.
- **Civilisations are first-class and user-replaceable.** The owner will replace them with their own.
- **Privacy and safety.**
  - Never send the owner's email to external services.
  - The updater private key lives only on the owner's PC; never commit it.
  - Don't save test projects into the owner's real project library.
- **Commits.** End commit messages with `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`. End PR
  bodies with `🤖 Generated with [Claude Code](https://claude.com/claude-code)`.

## Engineering rules

- **Determinism.**
  - Use only `crate::math` for transcendental functions; clippy bans the std ones.
  - Use the counter-based RNG.
  - Use only order-preserving rayon, and never inside `OnceLock::get_or_init`.
  - Keep `std::time::Instant` out of non-test code unless it is `cfg(not(target_arch = "wasm32"))`.
- **Output changes.** Any change to generated output bumps `ENGINE_VERSION` in both
  `crates/worldcore/src/lib.rs` and `packages/engine-api/src/config.ts`, then re-blesses the goldens:
  `TERRAFORGE_BLESS=1 cargo test -p terraforge-worldcore --release --test golden`.
- **Checks before any merge.**
  - `cargo clippy --workspace --all-targets -- -D warnings`
  - `cargo test --workspace --release`
  - `pnpm typecheck`
  - `pnpm test:ui`
  - `pnpm test:wasm-parity`
- **Timing-flaky tests.** `epoch::tests::perf_standard` is timing-sensitive under load; rerun it alone.
- **Spec.** `docs/SPEC.md` is the spec (v0.4.6). Update its changelog with features.

## State of master at handoff

Merged and pushed:
- chronicle polish;
- UI audit fixes;
- every earlier merge: climate 0.13.1, volcanism, detail cascade and rivers, Ultra performance pass.

`ENGINE_VERSION` is 0.13.1.

## In-flight tasks (branch → what to do)

| Task | Branch | Cycle | Finish by |
|---|---|---|---|
| Continent coherence over Byrs (+ audit M5/L2/L4/H3) | `wip/continent-fix` | fix | ENGINE 0.14.0, re-bless, relief gate, **merge** |
| Host/export/CI audit fixes | `wip/host-audit-fixes` | audit | checks, **merge** |
| Engine (worldcore) audit fixes, C1/H1/H2/H4/M1–M11/lows | `wip/worldcore-audit-fixes` | audit | ENGINE 0.14.1, re-bless, relief gate after M1, **merge** |
| R7 Earth-likeness scorecard, review fixes | `feature/r7-earth-scorecard` (PR #1) | research | finish review fixes, checks, **merge (owner asked)** |
| R12 climate biases | `feature/r12-climate-biases` (draft PR #3) | research | finish (re-bless, gates, seed QA), mark ready, **do not merge** |
| R13 carbon cycle + R17 planet age | `feature/r13-carbon-cycle` (PR #2) | research | done; awaits owner review. Recalibrate `*_REF` after the continent fix merges |
| R14 rivers-first detail + meanders | `feature/r14-rivers-first-detail` (draft PR #4) | research | validate slope band, run new test + gates, finalise PR, **do not merge** |

**Version and order.** Merge the continent fix (0.14.0) and the worldcore fixes (0.14.1) in that order;
re-bless goldens after each, and reconcile `ENGINE_VERSION` if both are in flight. Feature PRs use unique
patch versions, 0.15.x; reconcile them when the owner merges.

## Queued next

- **Next research PRs, after the continent fix merges** (they touch tectonics), one branch and PR each, never
  merged:
  - R8 eustasy/GDH1 ocean depth together with R16 shelf break. Ocean depth and shelf share fail on every seed
    in the scorecard.
  - R9 dynamic topography.
  - R10 plate speeds.
  - R11 plume lifecycles.
  - R18 erosion calibration, including long-run relief and uplift decay; land gets too high after 1 Gyr.
  - R19 mantle convection.
  - R20 and R21.
  - Prioritise with the R7 scorecard; see `docs/research/`.
- **Next audit round** after the current fixes merge.
- **Known open issues:**
  - Polar climate bias: too much ice and Köppen E, too little D (R12).
  - Web detail worker blocking.
  - Kepler interior ranges.
  - Built in the spec but not yet in the app: wind/current, slope and watershed layers; Phase F stage
    previews.
  - Chronicle prose mixes in present tense; history-book pages are sometimes half-empty.

## Status of each WIP branch at pause (details in each branch's own handoff note)

- **continent-fix:** spaghetti causes found and fixed. Crust fatness rose from about 0.33 to 0.45–0.65 over 1–3 Gyr.
  - Still to do: re-run clippy, re-bless goldens, run full tests, typecheck and wasm-parity, and update the SPEC.
  - Remaining long-run hypsometry drift: sediment budget (R5) and orogen growth (R6).
  - Default-world coast means are off target (terraforge 376 m, alpha 214 m) and alpha's peaks reach 9.9 km. Fix before merging.
- **worldcore-audit-fixes:** most findings fixed, goldens blessed at 0.14.1, relief targets hold after M1.
  - Still to do: re-run clippy, run full tests (`-j 4`) including the new determinism.rs, and wasm-parity.
  - Squash, rebase on master, and re-bless after the continent fix merges.
- **host-audit-fixes:** done and verified before rebasing; tests need one re-run after the rebase.
  - CI's fmt step will fail until `cargo fmt --all` is applied on master; R7's branch already formats those files.
  - The owner must create a GitHub Environment named `release` holding the signing secrets.
  - It touches `timeline/actions.ts` and `LibraryPanel.tsx`; reconcile with the UI fixes already on master.
- **R7 (PR #1):** all review fixes are coded.
  - Still to do: run the gates, refresh the `docs/scorecard.md` tables and the PR body, then merge.
- **R12 (draft PR #3), R14 (draft PR #4):** finish as described in their notes; do not merge.

Local render images referenced in some notes, under the old scratchpad, were not pushed. Regenerate them if needed.
