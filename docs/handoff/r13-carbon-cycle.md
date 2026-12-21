# R13 carbon cycle + R17 secular cooling (PR #2)

**Status:** rebased onto master 1b9fbd1 (engine 0.16.4) and released as engine 0.16.5 in the merge train (merging as is per owner).

- Default output is unchanged (`co2Evolution` defaults to `fixed`): the goldens differ only in the header line.
- Outgassing sources on the merged tectonics: ridge production is the young (< 20 Myr) ocean floor area, which since R24 only grows where plates move apart (transform and convergent gaps are filled from neighboring floor); arcs, plumes, flood basalts and rifts read the volcanism eruption flux per source; orogen decarbonation reads `upl` on orogen crust. No new arc term from R25 exists on master yet.
- The `*_REF` constants are still the 0.14.1 calibration. Per owner decision they are recalibrated only after all open research PRs have merged.

## Baseline for the later recalibration (engine 0.16.5, master world)

`calibration` test: default config, `co2Evolution: tectonic`, `co2Ppm` 280, 600 Myr, samples every 10 Myr after 50 Myr (55 per seed).

| seed | median CO₂ | mean | range | T range (°C) |
|---|---|---|---|---|
| terraforge | 247 | 248 | 179–324 | 8.9–13.2 |
| alpha | 252 | 286 | 179–555 | 9.8–16.6 |
| kepler | 359 | 423 | 185–863 | 10.6–19.7 |
| beta | 244 | 246 | 138–387 | 8.2–14.1 |
| all 4 | 261 | 301 | 138–863 | |

Raw source means on this world vs the current `*_REF`: ridge 0.00780 (REF 0.01331; R24's gap accounting brought it near Earth's ≈ 0.0067), arc 1.118 (1.078), plume 0.239 (0.219), rift 0.0267 (0.01237), orogen 0.00598 (0.00815), erosion 20.0 m/Myr (17.98), land weathering at 280 ppm 0.00662 (0.00635).

## After R27 (engine 0.16.6, trench rollback and back-arc basins)

Same `calibration` test on master + R27. Tectonic-mode CO₂ changes: the all-seed median moves 261 → 288 ppm and the mean 301 → 351, mostly kepler (median 359 → 498, peak 863 → 1236 ppm). R27's back-arc rifting adds rift crust, so the rift source rises (raw mean 0.0267 → 0.0642, 5× `RIFT_REF`); the arc source falls (1.118 → 0.916) and ridge production slightly (0.00780 → 0.00696).

| seed | median CO₂ | mean | range | T range (°C) |
|---|---|---|---|---|
| terraforge | 282 | 274 | 183–361 | 8.9–13.4 |
| alpha | 284 | 295 | 198–431 | 10.2–14.5 |
| kepler | 498 | 582 | 195–1236 | 10.6–20.3 |
| beta | 243 | 251 | 144–364 | 8.2–13.3 |
| all 4 | 288 | 351 | 144–1236 | |

Raw source means: ridge 0.00696, arc 0.916, plume 0.228, rift 0.0642, orogen 0.00661, erosion 21.5 m/Myr, land weathering at 280 ppm 0.00727.

## Recalibrating

```sh
cargo test -p terraforge-worldcore --release --lib calibration -- --ignored --nocapture
```

Copy the `mean` of columns 0–6 into `RIDGE_REF`, `ARC_REF`, `PLUME_REF`, `RIFT_REF`, `OROGEN_REF`, `EROSION_REF` and `W_LAND_REF`; column 7 is the resulting CO₂. `carbon_curves` reproduces the PR's curves.
