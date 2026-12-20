# Review guide: open research PRs (2026-12-19)

This guide is for the owner's review of the ten open research PRs. Every number is quoted from the PR body or from the handoff note on the PR's branch. File lists come from `git diff --stat origin/master...origin/<branch>`. For a stacked PR the list is taken against its parent branch.

Master is at `8ddfe33`: engine **0.14.1**, SPEC **v0.4.8**. The R7 baseline at 400 Myr, Standard, on terraforge / alpha / kepler / beta is aggregate **0.851 / 0.919 / 0.824 / 0.894** (mean 0.872), with 0 hard failures.

Two more research PRs are in progress and not opened yet:

- **R23**, collisional thickening: `feature/r23-collisional-thickening`.
- **R24**, ocean-floor (ridge) production: `feature/r24-ridge-production`.

They are listed under the follow-ups that R18 (D12) and R10 (D23) propose, and they feed into the merge order below.

None of these PRs should be merged until you have reviewed it.

## 1. Summary table

| PR | Item | Base / stack | Engine | SPEC entry | What it changes |
|---|---|---|---|---|---|
| [#2](https://github.com/sycotickid/world-builder/pull/2) | R13 carbon cycle + R17 secular cooling | master (merge-base 33d5c77, 1 commit) | 0.15.13 | v0.4.9 | `co2Evolution: tectonic` solves CO₂ to steady state every 10 Myr: outgassing from ridges, arcs, plumes, rifts and orogens is balanced against Maher–Chamberlain weathering, seafloor weathering and organic burial. The finished climate uses the CO₂ reached at that time. R17 adds `planetAgeGyr` and `secularCooling` (off / sluggish / conventional). **Default output is bit-identical.** |
| [#3](https://github.com/sycotickid/world-builder/pull/3) | R12 climate biases + R15 Budyko/Fu | master (merge-base **3d4ddd0**, before the continent fix; 5 commits incl. WIP) | 0.15.12 | v0.4.6 | Marine-inversion cap (fog deserts), mountain barriers to eddy mixing, a shared slantwise-ascent budget, Fu runoff (ω 2.6), new Earth-harness diagnostics. |
| [#4](https://github.com/sycotickid/world-builder/pull/4) | R14 rivers-first detail | master (merge-base 0972cbf, 1 commit) | 0.15.14 | v0.4.7 | Trunk rivers (≥ 5×10⁴ km², ≈ 635 m³/s) become fixed channels in the detail cascade, with a sine-generated meander, braid and floodplain planform. **World output is unchanged**; detail patches and river tiles change. |
| [#5](https://github.com/sycotickid/world-builder/pull/5) | R12b polar climate | stacked on #3 | 0.15.24 | v0.4.7 | Ice sheets must survive the interglacial optimum. Clausius–Clapeyron snowfall on raised ice; the albedo share scales with sheet size; overturning reaches polar-connected seas, with a +15 % diffusivity boost where there is no circumpolar channel; the fog-desert gate is limited to cold upwelling coasts. |
| [#6](https://github.com/sycotickid/world-builder/pull/6) | R8 + R16 ocean depth and shelf | master (33d5c77, 4 separable commits) | 0.15.8 | v0.4.9 | Scorecard ocean diagnostics (commit 1, no output change). GDH1 depth–age curve, water-loaded sediment lift (0.44), pelagic clay and ooze with a CCD, prograding shelf at a 130 m break, 60 km trench (commit 2). **Eustasy mode A**: ±300 m, 250 Myr re-anchor (commit 3). |
| [#8](https://github.com/sycotickid/world-builder/pull/8) | R18 erosion calibration | master (33d5c77, 5 commits) | 0.15.18 | v0.4.9 | Continental mass ledger (diagnostic). No inland crust regrowth (2-cell margin strip kept). Cover deeper than 1 km becomes crust with mass conserved (150 Myr e-fold). Erosion constants in physical units (K 7.25 /Myr, κ 74.7 m²/yr, K +30 %). |
| [#9](https://github.com/sycotickid/world-builder/pull/9) | R11 plume lifecycles | master (33d5c77, 1 commit) | 0.15.11 | v0.4.9 | Poisson plume births (1 per 18 Myr at heat 1), 70–350 Myr lives with phases, strength 0.2–4, generation-zone rings, drift, and a schedule independent of dt. New `LargeIgneousProvince` event and `lip` timeline marker. Scorecard group *Plumes & LIPs*. |
| [#11](https://github.com/sycotickid/world-builder/pull/11) | R9 dynamic topography | master (33d5c77, 1 commit) | 0.15.9 | v0.4.9 (header says v0.4.8) | Mean-zero mantle swells capped at ±1 km; lithosphere filter (ocean 1.0 … craton 0.25); hotspot swell 900·strength^⅓ m; blanketing 800 → 450 m; `MantleField` hook for R19. |
| [#12](https://github.com/sycotickid/world-builder/pull/12) | R10 plate speeds and seafloor age | master (33d5c77, 2 commits) | 0.15.10 | v0.4.9 | Kinematics diagnostics (commit 1). √age slab pull, slab gain 4.5 → 5.5 cm/yr, RMS speed cap by continental and craton fraction inside the old 11 cm/yr bound, triangular initial ocean ages on 0–180 Myr. SPEC §6.2 step 7 corrected. |
| [#13](https://github.com/sycotickid/world-builder/pull/13) | R12c seasonal mixed layer | stacked on #5 | 0.15.25 | v0.4.8 | Seasonal mixed-layer depth (20 m to 200–450 m), a two-layer column with heat-conserving entrainment, latent heat of seasonal sea ice. Recalibrates `OLR_A` 225.5 → 228.5 and the quick model's `ANNUAL_ALBEDO_OFFSET` 2 → 6.5 K. |

### 1.1 Headline results

| PR | Headline (from the PR body) |
|---|---|
| #2 | Over 4 seeds × 55 samples at `co2Ppm` 280, recalibrated REFs: CO₂ median / mean **293 / 305 ppm**, T 12.6 / 12.9 °C. Curve seeds range ≈ 150–420 ppm. Conventional cooling gives one 1740 ppm spike (curve-a, 300 Myr). Goldens: all 50 stage hashes identical. Scorecard rows identical to baseline. Cost: ≈ 110 ms per solve, ≈ 6.6 s per 600 Myr, tectonic mode only. |
| #3 | Earth: zonal RMSE P land 215 → **183 mm**; Namib / Atacama coast 508 / 458 → **81 / 153 mm** (obs ≈ 100 / 30); Fu runoff 296 mm, ratio 0.42 (obs ≈ 0.35). Köppen C 9.6 → 8.3 %, B 28.5 → 31.6 %. Procedural BW +2–4 points on every seed. Relief all met. |
| #4 | Thalweg within 1 cell of the trunk axis at 1 km: 30 → 85 % (site 0) and 16 → 97 % (site 1). λ/W p50 11.4 (target 10–14), bend radius / W p50 2.7 (2–3). Level-0 mean-constraint error 61 → 87 m and 24 → 59 m. |
| #5 | Earth: zonal RMSE T land 1.95 → **1.67 K**; Greenland ice 91 → 75 %; ice elsewhere 1.15 → 0.23 %; Köppen D 23.6 → 24.6. Seeds: terraforge E 27.9 → **15.1 %**, beta polar ice N 62 → 7 %. |
| #6 | At 400 Myr: mean ocean depth 4907 / 4856 / 4753 / 4796 → (commit 2) 4768 / 4649 / 4625 / 4635 → (head, mode A) 4991 / 4937 / 4911 / 4736 m (Earth 3689). Aggregate at head 0.843 / 0.915 / 0.861 / 0.887 (mean ≈ 0.877). At 2000 Myr (terraforge): depth 5263 → 5081 m, mean land 968 → 809 m, shelf 2.81 % (pass). Measured: the history sea level sits ≈ 1030 m above the ridge datum, and that offset, not the depth–age curve, keeps the ocean ≈ 1 km too deep. |
| #8 | Long-run (1000–3000 Myr) continental cover 1662–2262 → **964–1083 m**. Sea-level offset 1000–3000 Myr mean 818–1346 → 604–792 m. 400 Myr aggregate 0.835 / 0.905 / 0.850 / 0.894 (mean ≈ 0.871). 2000 Myr terraforge 0.775 → 0.869. Finding: tectonic thickening (≈ 8 km³/yr) is the dominant flux, not regrowth. R23's split shows it is mostly flat-slab far-field shortening (5–9 km³/yr) and arcs (≈ 3), not collisions (0.1–0.2). |
| #9 | LIPs 4.25–7.5 per 100 Myr (Earth ≈ 5); 163–183 LIPs per 3 Gyr (before: 3–5 in total). Active plumes median 7–10 over 1000–3000 Myr. 400 Myr aggregate mean 0.872 → **0.835**, argued to be realization noise (controls ±0.05–0.09 per seed; untuned seeds 0.845 → 0.855). R13's plume source mean 0.219 → **0.514**. |
| #11 | 2000 Myr terraforge: aggregate 0.772 → **0.862**, fails 3 → 1, mean land 968 → 723 m (Earth 790), W₁ land 200 → 69 m. At 400 Myr: aggregate 0.831 / 0.923 / 0.769 / 0.876 (mean ≈ 0.850); `elev_coast_500_m` −100 to −219 m. Ocean 15–73 m **deeper**. |
| #12 | 400 Myr aggregate mean 0.857 → **0.867** (baseline re-run with the new diagnostics). Median plate speed mean 4.91 → 3.87 cm/yr (Earth 4). Mean seafloor age 37–44 Myr (Earth 64.2). Production 7–8 km²/yr (Earth 3). 2000 Myr aggregate 0.757 / 0.852 → 0.840 / 0.856. |
| #13 | Earth: Köppen C 8.8 → **11.8 %** (target ≥ 11, met); E 17.0 → 15.1 % (target ≤ 15); zonal RMSE T all 1.66 → **1.26 K**, but land 1.67 → 1.97 K; global mean T 14.23 °C (obs 14.2). Atacama 169 → 259 mm. |

### 1.2 Gate misses and unchecked gates

| PR | Gate misses / not run |
|---|---|
| #2 | None. All checks pass on a567ad2; the relief gate equals integration-master. |
| #3 | **Stale base** (3d4ddd0, 19 commits behind): needs a rebase, re-bless and seed / relief QA after the continent fix and audit fixes. `pnpm test:ui` not run (absent on that base). `stage_bench` not measured. Not fixed: C5 (SE China 391, SE USA 399, E Australia 353 mm against 1500 / 1300 / 1000) and India (615 mm against 1124). The branch carries WIP commits, so squash at merge. |
| #4 | Based on 0972cbf (11 commits behind); needs a rebase. `cargo fmt --check` flagged six untouched master files at the time; master has since been formatted. |
| #5 | Earth targets missed: E 17.0 % (≤ 15) and C 8.8 % (≥ 11). Stale base (with #3). `pnpm test:ui` not run. |
| #6 | At head: relief coast 0–100 km misses on alpha (231 m) and beta (357 m); final peaks terraforge 5961 m and alpha 5925 m are below 6 km. At commit 2: beta synth peak 9556 m and terraforge final 5520 m. `w1_ocean_m` still fails on every seed (1047–1303 m). |
| #8 | None on the relief gate (kepler coast at 254 m, close to the edge). Denudation stays below Earth targets (land 20–26, craton 1–1.5, active 70–121 m/Myr). |
| #9 | terraforge `dryland_pct` warn → FAIL. 2000 Myr terraforge 0.775 → 0.689 (fails 3 → 8, all climate-configuration metrics). New metrics warn on beta (active plumes 4, volume span 1.28) and alpha (PGZ share 0.57). |
| #11 | Final peaks terraforge 5689 m and alpha 5965 m are below 6 km. kepler `koppen_l1` 48.8 → 61.7 → FAIL. `elev_coast_500_m` warns on all four seeds. |
| #12 | kepler synth peak **9221 m** (gate 6–9 km; baseline 8337 m). terraforge final coast 208 m (< 250 m; it was 240 m before). |
| #13 | E 15.1 % (≤ 15, 0.1 over). Stale base (stack). `pnpm test:ui` and the R7 scorecard not run (both absent on that base). |

### 1.3 Files touched

Every PR also touches `crates/worldcore/src/lib.rs`, `packages/engine-api/src/config.ts` (ENGINE_VERSION), `crates/worldcore/tests/golden/hashes.txt`, `docs/SPEC.md` and its own `docs/handoff/*.md`. Those shared files are left out below.

| PR | Diffstat | Other files |
|---|---|---|
| #2 | 16 files, +747 / −34 | `apps/ui/.../setup/sections.tsx`, `climate/mod.rs`, `config.rs`, `history.rs`, `landforms/layered.rs`, `tectonics/{carbon.rs (new), secular.rs (new), init.rs, mod.rs, sim.rs}`, `world.rs` |
| #3 | 19 files, +649 / −146 | `Cargo.toml`, `examples/{climate_preview,preview}.rs`, `climate/moisture.rs`, `hydro/water.rs`, `tests/earth_climate.rs`, `docs/earth-validation.md`. Formatting and clippy-only hunks in `landforms/{magma,tests}.rs`, `tectonics/{surface,volcanism}.rs`, `worldexport/src/pdf.rs`, `worldhost/{examples/budget_bench.rs, src/patchcache.rs}`; master already carries these. |
| #4 | 15 files, +2267 / −28 | `detail/{mod.rs, solver.rs, trunks.rs (new)}`, `detail_rivers.rs`, `examples/{river_stats,river_tiles}.rs`, `worldhost/src/detail.rs`, `docs/design/detail-erosion.md`, plus the same `Cargo.toml` / `pdf.rs` clippy allowance that master already has |
| #5 | 16 files, +756 / −135 (against #3) | `climate/{ebm,icesheet,mod,moisture,ocean,quick}.rs`, `examples/climate_preview.rs`, `tests/earth_climate.rs`, `docs/earth-validation.md`, `docs/research/{README.md, r12b-polar-climate.md}` |
| #6 | 10 files, +666 / −80 | `scorecard.rs` (+264), `tectonics/sim.rs` (+17/−7), `tectonics/surface.rs` (+239/−24), `terrain.rs`, `docs/scorecard.md` |
| #8 | 15 files, +666 / −73 | `examples/longrun.rs`, `history.rs`, `scorecard.rs` (+81), `tectonics/{init.rs, ledger.rs (new), mod.rs, sim.rs (+66/−14), strata.rs, surface.rs (+124/−11)}`, `docs/research/r18-…md` |
| #9 | 14 files, +703 / −123 | `apps/ui/.../TimelinePanel.tsx`, `history.rs`, `scorecard.rs` (+80), `tectonics/{init.rs, sim.rs (+8/−2), volcanism.rs}`, `packages/engine-api/src/index.ts`, `docs/scorecard.md`, `docs/research/r11-…md` |
| #11 | 7 files, +318 / −72 | `tectonics/surface.rs` (+143/−27), `docs/research/r09-…md` |
| #12 | 12 files, +623 / −52 | `history.rs`, `scorecard.rs`, `scorecard/kinematics.rs` (new), `tectonics/{init.rs (+39), sim.rs (+112/−4)}`, `tests/plate_kinematics.rs` (new), `docs/scorecard.md` |
| #13 | 12 files, +558 / −92 (against #5) | `climate/{atmosphere,ebm,mod,quick}.rs`, `docs/earth-validation.md`, `docs/research/{README.md, r12c-…md}` |

## 2. Owner decisions

Decisions D1–D27 are numbered across all PRs. The "Recommendation" column gives the PR's own recommendation, or what it shipped when it gives none. D28–D30 are cross-cutting, and the recommendations for them are this guide's.

| # | PR | Decision | Recommendation |
|---|---|---|---|
| D1 | #2 | None requested explicitly. Accept the known simplifications (no snowball state, no faint young Sun, uniform 3 K per doubling within a solve)? | Accept; snowball and the faint young Sun are listed as later research items (C2, S4). |
| D2 | #3 | Accept partial delivery: C5 (subtropical east coasts) and the India deficit are not fixed. | Accept, with a follow-up for a zonally asymmetric subtropical-high belt. |
| D3 | #3 | Accept Köppen C 9.6 → 8.3 % and B 28.5 → 31.6 % on Earth, and BW +2–4 points on every seed (fog deserts on cold coasts). | Presented as intended physics; #5 and #13 recover C (8.8 → 11.8 %). |
| D4 | #4 | Accept level-0 mean-constraint error growth (61 → 87 m, 24 → 59 m) and the cosmetic knots at z8. | Accept; low-pass relief still matches (relief / target ≈ 1.0–1.07). |
| D5 | #5 | kepler keeps D < 5 % because its glaciated 1.2 km polar plateau survives the optimum "like a northern Antarctica". | The PR considers it physically justified. |
| D6 | #5 | Accept the visible ice loss on familiar seeds (beta N 62 → 7 %, terraforge S 78 → 21 %, alpha S 76 → 48 %), global T +0.3 K, and Greenland 75 % (obs ≈ 80). | Accept (implicit). |
| D7 | #6 | Eustasy mode: **A** (shipped, commit 3), **drop commit 3** (old ±80 m / 60 Myr), or **B** (conserved water; the finished map uses the history's level). | No firm pick. Commit 2 alone is best at 400 Myr (depth −134 m on average; W₁ fail → warn on 3 seeds). A is best at 2000 Myr. R10's triangular initial ages "would remove most of the transient", so decide after #12 lands. |
| D8 | #6 | Continental crust fraction 0.35 → 0.40. | **Not recommended**: it deepened the ocean by +360 m. |
| D9 | #8 | Keep burial (step 2)? | Keep: cover halves to ≈ 1 km and the offset drops 140–550 m, at the cost of +50–150 m of land on some seeds. |
| D10 | #8 | The 2-cell margin strip (deviates from the note). | Keep as a stopgap until R21 (rift history). |
| D11 | #8 | K beyond the note's ±30 %. | No: ×2 broke alpha's coastal gate. |
| D12 | #8 | The ≈ 8 km³/yr thickening flux (first labeled collisional; mostly flat-slab far-field shortening) as a follow-up item. | Yes; it is now **R23**, in progress. |
| D13 | #9 | Cadence 18 Myr (shipped) or the note's 22 / 20 Myr. | 18 Myr (7–15 active plumes). 20 Myr gives a median of ≈ 6–8. |
| D14 | #9 | Mantle-heat scaling: flux ∝ √heat, births ∝ heat, so total ∝ heat^1.5 (was heat²). | Shipped as described. |
| D15 | #9 | Show a `lip` marker for every head (≈ 20 per 400 Myr, ≈ 150 per 3 Gyr) or hide them like microplates. | Shown (shipped). |
| D16 | #9 | The *Plumes & LIPs* group weighted 0.5 per metric in the aggregate, or moved to the shared scorecard-diagnostics PR. | Shipped in the aggregate. |
| D17 | #11 | Accept the 400 Myr interior drop for the 2000 Myr gain? Alternatives: blanketing ≈ 600 m, or a steeper inland `margin_target` (R16's table, conflicts with #6). | Accept and let R18 / R21 recalibrate. |
| D18 | #11 | Final peaks of 5.7–6.0 km on two seeds. | Single-cell maxima, chaotic. |
| D19 | #11 | Continental expression factors 0.25–0.5 (generous next to Molnar et al.'s ≲ 100 m): keep, or lower after R18? | Revisit after R18 lands. |
| D20 | #12 | Keep the 11 cm/yr angular outer bound, or drop it to allow 20 cm/yr oceanic plates. | **Keep**: dropping it fails the relief gate on 3 of 4 seeds. |
| D21 | #12 | kepler synth peak 9.22 km (> 9 km gate). | Accept as chaotic, or retune (owner's call). |
| D22 | #12 | Should the 3–6 cm/yr median-speed band apply to long histories (median ≈ 2.2–2.6 cm/yr at 2000 Myr), or should the slab gain be retuned against 2000 Myr runs? | Open. |
| D23 | #12 | Schedule a ridge-production follow-up (production ≈ 2.5× Earth). | Yes; it is now **R24**, in progress. |
| D24 | #13 | Accept land ≈ 1 K too cold (land RMSE 1.67 → 1.97 K) for the better ocean and Köppen scores. | Accept; a land-only calibration term is a possible follow-up. |
| D25 | #13 | Wetter fog deserts (Atacama 169 → 259 mm). | Follow-up: seasonal upwelling in the summer layer. |
| D26 | #13 | terraforge's northern ice sheet grows (polar ice N 56 → 89 %). | Accept (implicit). |
| D27 | #13 | Greenland is on a cliff: 62 % with `OLR_A` 0.5 W/m² lower, 73 % now. | Flagged; no change proposed. |
| D28 | all | **ENGINE_VERSION numbering at merge.** The branches carry R-number tags (0.15.8 … 0.15.25) that are not in merge order. | This guide: renumber at merge so versions only increase. The first research merge sets **0.16.0** and each later merge takes the next patch (0.16.1, …), which avoids every 0.15.x tag still on open branches. |
| D29 | all | **SPEC changelog numbering.** | This guide: give each merge the next number after master (master is v0.4.8, so v0.4.9, v0.4.10, …), and fix the status header on #11 (it says v0.4.8). |
| D30 | #6 | Merge #6's commit 1 (scorecard ocean diagnostics, no output change) ahead of the rest? | This guide: optional. It would give the other ocean-affecting PRs (R9, R18, R23, R24) the same depth-budget metrics. Only with your approval. |

## 3. File overlap and conflict matrix

The four shared files (`lib.rs`, `config.ts`, `hashes.txt`, `SPEC.md`) conflict on every pair. Those conflicts are trivial: renumber ENGINE and SPEC, then re-bless. The cells below list the other files that overlap. Line counts are the PR's own (+/−). **Bold** marks overlaps likely to need hand resolution.

| | #2 R13 | #3 R12 | #4 R14 | #5 R12b | #6 R8 | #8 R18 | #9 R11 | #11 R9 | #12 R10 | #13 R12c |
|---|---|---|---|---|---|---|---|---|---|---|
| **#2** | – | | | climate/mod.rs (1 line) | sim.rs | **sim.rs**, history.rs, init.rs, tectonics/mod.rs | sim.rs, history.rs, init.rs | | **sim.rs**, history.rs, init.rs | climate/mod.rs |
| **#3** | | – | Cargo.toml, pdf.rs (both already on master) | stacked | surface.rs (fmt only) | surface.rs (fmt only) | volcanism.rs (fmt only) | surface.rs (fmt only) | | earth-validation.md |
| **#4** | | | – | | | | | | | |
| **#5** | | | | – | | | | | | stacked: ebm.rs, quick.rs, climate/mod.rs, earth-validation.md, research/README.md |
| **#6** | | | | | – | **surface.rs** (+239 vs +124), **scorecard.rs** (+264 vs +81), sim.rs | **scorecard.rs**, sim.rs, docs/scorecard.md | **surface.rs** (+239 vs +143) | **scorecard.rs**, sim.rs, docs/scorecard.md | |
| **#8** | | | | | | – | scorecard.rs, history.rs, init.rs, sim.rs | **surface.rs** (+124 vs +143) | **sim.rs** (+66 vs +112), scorecard.rs, history.rs, init.rs | |
| **#9** | | | | | | | – | | scorecard.rs, history.rs, init.rs, sim.rs, docs/scorecard.md | |
| **#11** | | | | | | | | – | | |
| **#12** | | | | | | | | | – | |

What the matrix shows:

- **`tectonics/surface.rs`** is the hot spot. #6 (+239), #11 (+143) and #8 (+124) all edit it. Whichever of them merges second or third needs a careful rebase, plus a re-run of the relief gate and scorecard. The #3 hunks there are formatting only and resolve to master's version.
- **`tectonics/sim.rs`**: #12 (+112) and #8 (+66) carry the bulk. #2 replaces the old carbon block (+12/−21) and adds struct fields. #6 and #9 make small edits.
- **`scorecard.rs` and `docs/scorecard.md`**: each of #6, #8, #9 and #12 adds a metric group. The additions are mostly additive, but they meet in the report table, the aggregate weights and the `HistoryTrace` struct.
- **`history.rs`**: #2, #8, #9 and #12 each add a `Frame` or trace field (CO₂ / temperature, `Budget`, plumes, `plate_w`). These are additive.
- **#4 (R14)** overlaps nothing beyond the shared files and the clippy allowance master already has.
- The **climate stack** (#3 → #5 → #13) overlaps the tectonic PRs only through #3's formatting hunks and #2's one-line `climate/mod.rs` edit.

## 4. Cross-PR interactions

### 4.1 R13's `*_REF` constants (PR #2)

R13's references are 4-seed means of history quantities on the 0.14.1 world. Each of the following PRs moves at least one of them:

| Changed by | Constant(s) affected | Size known? |
|---|---|---|
| #9 R11 | `PLUME_REF` | Measured: **0.219 → 0.514**, about +13 % mean outgassing, with LIP pulses up to 15–23× the old reference (capped at 8×). R11 recommends `PLUME_REF ≈ 0.51`, set by whichever PR merges second. |
| #12 R10, R24 | `RIDGE_REF` (young floor per Myr) and seafloor weathering (10 % of the sink) | R10 says "recalibrate after this lands". R24 changes ridge production directly. |
| #8 R18 | `EROSION_REF`, `W_LAND_REF` (weathering supply comes from denudation) | R18 says recalibrate. |
| #6 R8 (mode A) | Land area during highstands, hence weathering; the PR also notes carbonate statistics | The history land fraction is ≈ 21 % for ≈ 200 Myr under mode A. |
| R23 | `OROGEN_REF` (metamorphic decarbonation in rising orogens), denudation | Not measured yet. |
| #5 R12b, #13 R12c | R13 takes temperature and runoff from `climate::quick`. #5 adds the overturning term to the quick EBM, and #13 changes `ANNUAL_ALBEDO_OFFSET` 2 → 6.5 K and `OLR_A`, which moves the quick-climate mean (quick 12.13 → 13.03 °C, full 14.83 → 14.24 °C). | Affects `W_LAND_REF` and the temperature curve. |

The hook also runs the other way. If #2 merges before #9, R11's handoff asks for `secular::vigour(t)` to multiply plume-birth acceptance (one line in `plumes()`). If #9 merges first, add that line in #2's recalibration commit.

Since #2 leaves default output bit-identical, recalibrating it is cheap: run `cargo test -p terraforge-worldcore --release --lib calibration -- --ignored --nocapture` and copy the printed means into the constants. This guide therefore recommends merging #2 **last**, after one recalibration on the final base, rather than recalibrating it after every merge.

### 4.2 Ocean depth and long-run hypsometry

Four PRs, plus R23 and R24, move the same quantities.

- **The ≈ 1 km sea-level offset is the common root.** R8 measured the history sea level ≈ 1030 m above the ridge datum. That puts ridge crests ≈ 3.6 km deep instead of 2.6 km, and it accounts for the ≈ 1 km excess ocean depth. R8 attributes the offset to rising continental columns. R9 confirms that swells are not the cause. R18 finds that tectonic thickening (≈ 8 km³/yr) dominates at 250–400 Myr; R23 shows it is mostly flat-slab far-field shortening, not collision. **R23 is the PR aimed at that flux.**
- **Signs differ:**
  - R9 makes the finished ocean 15–73 m deeper (mean-zero swell);
  - R8 commit 2 makes it shallower (−134 m on average), but mode A deepens it again at 400 Myr;
  - R18 lowers the long-run offset 140–550 m;
  - R10 leaves depth at ≈ 4.9 km;
  - R24 should raise mean seafloor age (now 37–44 Myr against 64) and with it GDH1 depth.

  R8 states that its targets are reachable only together with R18 and R9.
- **Long-run land height is lowered by several PRs separately.** Mean land at 2000 Myr on terraforge (baseline 968 m, Earth 790 m):

  | PR | Mean land (m) |
  |---|---|
  | R18 | 639 |
  | R11 | 701 |
  | R9 | 723 |
  | R8 head | 809 |

  The effects are not additive, but **together they could overshoot below Earth**. Re-measure 2000 Myr hypsometry after each of these merges.
- **400 Myr interiors** are already below ETOPO, and R9 lowers `elev_coast_500_m` by a further 100–219 m. R8 misses the coast band on two seeds at head, and R10 and R18 sit close to band edges. The relief gate has to be re-run after every tectonic merge. Single-seed swings of ±60 m in the coast band are typical (R18 saw them across 28 variants).
- **`margin_target`** is R16's table (in #6). R9's D17 alternative would edit it, and R18's 2-cell strip relaxes toward it. R21 is meant to replace the strip.
- **R10 → R8:** R10's triangular initial ages (mean 60 Myr) should remove most of the mode-A transient, in which seafloor ages fall from the initial ≈ 87 Myr mean to ≈ 35–50 Myr and raise sea level by ≈ 240 m. Decide D7 on a base that already includes R10.
- **R11 → R9:** R9's hotspot swell is 900·strength^⅓ m, capped at 1.5 km, but R9 was measured with the old plume strengths. R11 widens strength to 0.2–4, and strength-4 plumes give ≈ 1.43 km. Re-measure R9's dynamic-topography statistics after R11.
- **R19 hooks:** R9 exposes `MantleField::swell(p)`, and R11's `pgz_centres` should become R19's degree-2 upwellings.

### 4.3 Climate stack

- #3, #5 and #13 branch from 3d4ddd0, before the continent fix (0.14.0) and the audit fixes (0.14.1). The **procedural seed QA in all three PR bodies was measured on old terrain** and must be re-run after rebasing. The Earth harness uses fixed Earth topography, so its numbers should carry over, apart from the effects of the 0.14.1 audit fixes on PET and the shelf constants.
- The R7 scorecard climate metrics (Köppen L1, desert, dryland) are what failed in R9 (kepler Köppen L1) and R11 (terraforge dryland, and 2000 Myr). Those runs used master's climate. Once the climate stack lands, the scorecard baseline shifts.

### 4.4 Version collisions

- **SPEC changelog.** Master is at v0.4.8 (audit fixes).
  - #3 (v0.4.6), #4 (v0.4.7), #5 (v0.4.7) and #13 (v0.4.8) reuse numbers master already has.
  - #2, #6, #8, #9, #11 and #12 all claim **v0.4.9**.
  - #11's status header says v0.4.8 while its changelog entry says v0.4.9.
  - Renumber at each merge (D29).
- **ENGINE_VERSION.** The tags are unique but follow R-numbers, not merge order (0.15.8 … 0.15.25). The version is a string used in the patch-cache key, saved configs, exports and the TopBar. Renumber at each merge so it only increases (D28).

## 5. Recommended merge order

| Step | PR | Why here |
|---|---|---|
| 1 | **#4 R14** | Independent: no overlap beyond the shared files, and world output is unchanged (only the golden header changes). The first merge sets the new version scheme without disturbing any other PR's numbers. |
| 2 | **#12 R10** | Adds the kinematics diagnostics that later PRs use. Its triangular initial ages change the base that D7 (eustasy) should be judged on. It is the largest `sim.rs` change, so landing it early lets the smaller `sim.rs` edits rebase onto it. |
| 3 | **#9 R11** | Small `sim.rs` footprint, and it owns `volcanism.rs`. It changes plume strengths, which R9 reads, and sets the plume term R13 will be calibrated on. |
| 4 | **#8 R18** | Mass ledger and erosion units. It lowers the long-run sea-level offset that R8 and R9 depend on. R9's D19 waits on it. |
| (4a) | *R23 (when opened)* | Follows R18 (D12). It targets the collisional-thickening flux behind the ≈ 1 km offset, so it ideally lands before R8 decides eustasy. |
| 5 | **#11 R9** | Only `surface.rs`. Rebase it onto R18's `surface.rs` changes, then re-measure the interior drop (D17) with R18 in place. |
| (5a) | *R24 (when opened)* | Follows R10 (D23). It sets ridge production and seafloor age, which feed GDH1 depth and R13's `RIDGE_REF`. |
| 6 | **#6 R8 + R16** | Largest `surface.rs` and `scorecard.rs` diff, so merging it last of the ocean group means one hard rebase. Re-run the three eustasy variants (commit 2 only / A / B) on the combined base, then decide D7. Optionally take commit 1 early (D30). |
| 7 | **#3 R12** | Climate stack. Squash its WIP commits. After rebasing onto master, re-run seed QA, the Earth harness, `pnpm test:ui` and the R7 scorecard. |
| 8 | **#5 R12b** | Retarget its base to master after #3 merges (`gh api -X PATCH repos/sycotickid/world-builder/pulls/5 -f base=master`), then rebase. |
| 9 | **#13 R12c** | Retarget the same way after #5 merges. Re-run `stage_bench` on a quiet machine if possible. |
| 10 | **#2 R13 + R17** | Last, because every PR above moves at least one `*_REF` or the quick climate R13 reads. Recalibrate once on the final base: `PLUME_REF` should land near 0.51, and R17's `vigour(t)` gets wired into R11's plume births. Then check that the CO₂ band holds. Default output stays bit-identical, so it carries no risk to the other PRs. |

**Alternative.** The climate stack (steps 7–9) has no real file conflict with steps 2–6, so it can be moved ahead of them if climate review finishes first. It needs a fresh rebase and seed QA either way. Keep #2 last in any order, or merge it first and do one recalibration commit after the rest land. Either way, one recalibration suffices.

### 5.1 After every merge

For the next PR in line:

1. Rebase onto `origin/master` and resolve conflicts. The shared files follow D28 and D29. For `surface.rs`, `sim.rs` and `scorecard.rs`, keep both sides' logic and re-check constants that both sides touched.
2. Bump ENGINE_VERSION in `crates/worldcore/src/lib.rs` **and** `packages/engine-api/src/config.ts` to the next number (D28). Re-bless with `TERRAFORGE_BLESS=1 cargo test -p terraforge-worldcore --release --test golden`. Renumber the SPEC changelog entry (D29).
3. Run the required checks again: `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace --release` (includes `tests/determinism.rs`, `continent_shape`, goldens), `pnpm typecheck`, `pnpm test:ui`, `pnpm test:wasm-parity`.
4. Re-run the relief gate (`PREVIEW_TERRAIN_ONLY=1` first `[profile]` line and `[final]`, seeds terraforge / alpha / kepler / beta) and the R7 scorecard (400 Myr on 4 seeds). For #6, #8, #9, #11 and #12, also run 2000 Myr on terraforge. Update the PR body tables against the **new** master baseline.

Extra steps by PR:

| After merging | Also do |
|---|---|
| #12 R10 | Re-measure #6's eustasy variants (D7). |
| #9 R11 | Re-measure #11's swell statistics (hotspot strength range). |
| #8 R18 | Re-measure #11's interior drop (D17, D19). Re-check the 2000 Myr mean land of the remaining PRs for overshoot below 790 m. |
| #11 R9 / #6 R8 | Re-check `mean_ocean_depth_m`, `w1_ocean_m`, `shelf_pct` and the sea-level offset across the ocean group. |
| Climate stack | Run the Earth harness (`earth_climate --ignored`) and `climate_preview` [qa] on each step. Retarget the next stacked PR to master. |
| Last (#2) | Run `calibration -- --ignored`, copy the means into the `*_REF` constants, re-run `carbon_curves -- --ignored`, and add R17's `vigour(t)` to R11's plume acceptance. |
