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

## Recalibrating

```sh
cargo test -p terraforge-worldcore --release --lib calibration -- --ignored --nocapture
```

Copy the `mean` of columns 0–6 into `RIDGE_REF`, `ARC_REF`, `PLUME_REF`, `RIFT_REF`, `OROGEN_REF`, `EROSION_REF` and `W_LAND_REF`; column 7 is the resulting CO₂. `carbon_curves` reproduces the PR's curves.
