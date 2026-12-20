# Open research PRs: what a user would see

Numbers come from the PR bodies and [the review guide](../../research/open-prs-review-guide.md). "Saved worlds" says whether merging the PR changes projects saved today (see [25](../proposals/25-engine-upgrades-and-saved-worlds.md)).

## By area

### Relief and rivers

| PR | On screen | Saved worlds |
|---|---|---|
| **#4 R14** rivers-first detail | At detail zoom, big rivers meander, braid and sit in their valleys (thalweg on the trunk axis 16–30 % → 85–97 %). The most visible improvement in the batch at close range. | Unchanged; only detail and river tiles change |
| **#17 R23** crust budget | Long runs: land no longer creeps too high (mean 929 → 704 m). At 400 Myr: less high ground (≥ 2 km 9.3 → 5.8 % on terraforge), finished peaks 4.8–6.3 km. Mountains look less dramatic. | Changed |
| **#8 R18** erosion calibration | Long runs: thinner sediment blankets, fewer plateaus. Little visible at 400 Myr. | Changed |
| **#11 R9** dynamic topography | Long-run interiors drop toward Earth; at 400 Myr coastal lowlands sit 100–220 m lower. One seed's climate zones shift (kepler Köppen fails). | Changed |
| **#12 R10** plate speeds | Plates move a little slower in the history playback. Otherwise hard to see. | Changed |
| **#9 R11** plume lifecycles | About 20 new ▲ "large igneous province" markers per 400 Myr on the timeline; more varied hotspot chains. Without filters ([09](../proposals/09-timeline-clarity.md)) the timeline gets busier. | Changed |

### Climate

| PR | On screen | Saved worlds |
|---|---|---|
| **#3 R12** climate biases | Fog deserts on cold west coasts (Atacama- and Namib-like); drier subtropics; runoff closer to Earth. Biome and Köppen maps visibly change on every seed. | Changed |
| **#5 R12b** polar climate | Far less runaway polar ice (terraforge ice class 27.9 → 15.1 %; beta northern ice 62 → 7 %). Familiar seeds lose ice caps. | Changed |
| **#13 R12c** seasonal mixed layer | More temperate climate (Earth Köppen C 8.8 → 11.8 %); land about 1 K too cold; terraforge's northern ice grows back (56 → 89 %). | Changed |
| **#2 R13 + R17** carbon cycle, planet age | Nothing by default (bit-identical). Opt-in: tectonic CO₂, "Planet age", "Secular cooling" in Setup. The CO₂ and temperature history it computes is not shown anywhere ([28](../proposals/28-planet-vital-signs.md)). | Unchanged by default |

### Oceans

| PR | On screen | Saved worlds |
|---|---|---|
| **#6 R8 + R16** ocean depth, shelf | Proper continental shelves (130 m break) and pelagic sediment; deep ocean still about 1 km too deep. Eustasy mode A floods and drains continents over history by up to ±300 m, visible in playback. | Changed |
| **#16 R24** ridge production | Older seafloor (mean age 39 → 49–57 Myr), so the "Crust age" layer shows wider old basins; oceans 200–450 m deeper; land ≥ 2 km falls 1–3 points on four seeds. | Changed |

## What it adds up to

- **Better:** rivers at close range, deserts and ice where a reader expects them, shelves around continents, long runs that stay Earth-shaped.
- **Worse or riskier:** less dramatic mountains (R23, R24, R9 together); familiar seeds lose ice or change climate; a busier timeline; the R7 aggregate falls on several PRs (R11 0.872 → 0.835, R23 → 0.821, R24 → about 0.82) even as targeted metrics improve, which would confuse a World health card that shows one number.
- **Invisible without UI work:** CO₂, temperature and sea-level histories (#2, #6) need [28](../proposals/28-planet-vital-signs.md); seafloor age and shelves need [29](../proposals/29-ocean-view.md) and legends ([03](../proposals/03-map-legend.md)).

## User-facing priority order

| Rank | PR(s) | Why |
|---|---|---|
| 1 | **#4** | Visible, independent, safe for saved worlds. First in the review guide's merge order too. |
| 2 | **#3 → #5 → #13** (one release) | The biome map is the most-viewed layer, and these fix errors a reader spots: missing coastal deserts, too much polar ice. Needs a rebase and fresh seed QA; the guide allows it ahead of the tectonic group. |
| 3 | **#2** | Default unchanged; worth it once vital signs ([28](../proposals/28-planet-vital-signs.md)) and presets ([30](../proposals/30-deep-time-presets.md)) make it legible. Keep it last in merge order for the single recalibration. |
| 4 | **#6, #16, #12** | Oceans look right only together; ship with an ocean view (29). |
| 5 | **#17, #8, #11** | Matter most to long-run users (the owner's 1–3 Gyr worlds). Gate on decision 4 (realism vs. drama). |
| 6 | **#9** | Mostly timeline markers; merge with LIP markers hidden by default until timeline filters exist. |

Engineering order for ranks 4–6 should follow the review guide (#12, #9, #8, R23, #11, R24, #6) because of the `surface.rs`/`sim.rs` overlaps; the user-facing point is to **release them together** as "Oceans and deep time", with one note and one version-check prompt, rather than as seven bumps.
