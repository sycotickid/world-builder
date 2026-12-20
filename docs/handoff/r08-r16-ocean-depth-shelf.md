# Handoff: R8 + R16 ocean depth, eustasy, shelf break

> **Folded into R24 (PR #16, `feature/r24-ridge-production`, engine 0.16.2).** The diagnostics
> and the GDH1/sediment/shelf commit land there; eustasy mode A (commit 3 below) is dropped and
> the 0.40 crust fraction stays rejected. The margin profile is now stretched toward the coast.
> See `docs/handoff/r24-ridge-production.md`. PR #6 is superseded and left open for the owner.

Branch `feature/r08-r16-ocean-depth-shelf`, based on `feature/integration-master` (engine 0.14.1).
Design note: `docs/research/r08-r16-eustasy-ocean-depth-shelf.md`. Research PR: **never merge**;
the owner reviews.

## Status: done, PR open (engine 0.15.8)

Commits:
1. `scorecard:` diagnostics only (ocean depth budget, seafloor age, ocean sediment, passive/active
   shelf width, history eustatic range). No output change.
2. `R8+R16:` GDH1 depth–age, `sediment_lift` (0.44 water-loaded on oceanic crust), pelagic clay and
   ooze, prograding shelf to the 130 m break, 60 km Phase F trench. Goldens blessed, SPEC v0.4.9.
3. `R8 eustasy mode A (owner decision)`: free ±300 m hydro-isostatic anomaly, 250 Myr re-anchor.
   Goldens re-blessed. Drop this commit (and re-bless) to keep the old ±80 m / 60 Myr eustasy.

Not done, by measurement (see `docs/scorecard.md`, Results R8 + R16):
- `margin_target` table unchanged: raising hops 1–2 lowered shelf share and land hypsometry on both
  test seeds.
- No continental-crust-fraction commit: 0.35 → 0.40 made the ocean deeper (history sea level rose
  ≈ 230 m; depth over oceanic crust +360 m on terraforge and beta), so it does not help the targets.

## Findings for the owner
- Commit 2 alone improves mean ocean depth on all 4 seeds (−134 m on average), W₁ ocean moves from
  fail to warn on 3 seeds, and shelf share rises on all 4. Mode A undoes that at 400 Myr (a
  highstand driven by the initial seafloor-age transient: init mean age ≈ 87 Myr falls to ≈ 35–50 Myr,
  which raises sea level ≈ 240 m and floods continents for ≈ 200 Myr), but helps at 2000 Myr.
- The dominant depth term is the history sea level standing ≈ 1 km above the ridge datum (ridges
  3.6 km deep instead of 2.6 km), because the area-pinned sea level follows continental columns that
  grow over time. R18 and R9 own the causes.

## Commands
```sh
cargo run -p terraforge-worldcore --release --example scorecard -- terraforge,alpha,kepler,beta standard 400 out.md
cargo run -p terraforge-worldcore --release --example scorecard -- terraforge standard 2000 long.md
cargo run -p terraforge-worldcore --release --example preview -- /tmp/prev terraforge standard
```
