# R29: wide, thin continental margins (`feature/r29-thin-margins`)

Status: research PR (draft), engine tag `0.16.7-r29` on master 0.16.7 (5490528), goldens blessed
for the tag. Never merged by an agent; the owner reviews. Design note and measurements:
`docs/research/r29-thin-margins.md`.

## What
1. `scorecard:` diagnostics only (weight 0, no output change): geomorphic shelf to the break
   (`break_shelf_pct`) and the break's median depth (`shelf_break_m`), both also computed for
   ETOPO1 on the mesh; passive-margin crust thickness and surface by distance inboard of the
   ocean crust (`margin_thick_*`, `margin_elev_*`); width of passive-margin crust thinner than
   30 and 20 km; the ridge datum (`ridge_depth_m`, median depth of floor younger than 5 Myr).
2. `tectonics/sim.rs`:
   - `margin_target(hops, craton, rifted)`: rifted (passive) margins carry stretched crust,
     `RIFTED_MARGIN_KM` = 12 / 24 / 31 km over the outer three Draft cells (hyperextended domain
     and necking zone); active margins (a trench within an arc's reach) keep 22 / 28 / 31.5 km;
   - `ruptured(ct, thick)`: only `Rift` crust thinner than 18 km becomes ocean floor; stretched
     stable crust stays continental however thin;
   - `init` uses the rifted profile for the starting continents.
3. SPEC §6.2 (crust evolution) and changelog entry `0.16.7-r29`.

## Results
See the research note §5 (8 seeds, 400 and 2000 Myr) and the PR body. In short: passive margins
now have a hyperextended zone (≈ 50 km of crust thinner than 20 km; was none) and 18–19 km crust
within 100 km of the ocean (was 25 km); mean ocean depth falls 120–180 m; the ridge datum rises
≈ 170–220 m; the aggregate is unchanged on average; two seeds (delta, omega) lose sea and stand
too high; passive shelves narrow.

## Checks (branch head)
fmt and workspace clippy pass; `cargo test --workspace --release --no-fail-fast` 244 passed,
1 failed (`tests/continent_shape.rs`: terraforge core share 0.698 < 0.70 at 3 Gyr; master 0.712;
8-seed shape statistics unchanged; owner decision), 10 ignored; `pnpm typecheck`, `pnpm test:ui`
(49) and `pnpm test:wasm-parity` (50/50, 0.16.7-r29) pass. Draft PR #25.

## Owner decisions
1. Stretching strength: A 12 / 24 / 31 km (this branch) or B 16 / 26 / 31 km; numbers in the
   research note §7.3 and the PR body.
2. The continent-shape test floor (note §7.4).

## Left / open
- The remaining depth gap is the land-to-ridge offset (mean land + ridge depth ≈ 4.3 km against
  Earth's 3.4 km), not the margins: margins only move it between ocean depth and land height.
- R21 McKenzie thermal subsidence (β and rift age per cell) would let young margins stand shallow
  and sink over ≈ 100 Myr; submerged continental crust and sediment are still air-loaded.
- Shelves are narrower on thin margins: sediment must fill more accommodation.

## Commands
```
cargo run -p terraforge-worldcore --release --example scorecard -- terraforge,alpha,kepler,beta,gamma,delta,omega,zeta standard 400 out.md
cargo run -p terraforge-worldcore --release --example scorecard -- terraforge,alpha,kepler,beta,gamma,delta,omega,zeta standard 2000 out.md
PREVIEW_TERRAIN_ONLY=1 cargo run -p terraforge-worldcore --release --example preview -- out/<seed> <seed> standard
cargo run -p terraforge-worldcore --release --example ridge_diag -- omega 400 50
```
