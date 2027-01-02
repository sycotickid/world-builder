# Moisture candidates A and B (experiment, not for merge)

Both repair the strict balance of converging and diverging air (one shared `CONVERGING_SHARE`), which the
calibration in the commit before broke. Neither meets the acceptance criteria.

| Earth | Master | A | B |
|---|---|---|---|
| Dryness explained by latitude | 0.518 | 0.438 | 0.474 |
| Zonal rain error, all / land (mm) | 291 / 162 | 243 / 136 | 263 / 156 |
| Congo / Amazon rain (mm) | 837 / 1190 | 760 / 1481 | 1036 / 1466 |
| Hot desert share (%) | 14.3 | 13.3 | 14.0 |
| Terraforge, tropics >800 km inland (mm) | 690 | about 400 | 742 |

## A

The state of `crates/worldcore/src/climate/moisture.rs` on this branch. The golden hashes are not re-recorded
and only the climate tests, the wind test, the meltwater test and the Earth harness were run.

## B

A with convective rain that rises exponentially with column humidity, in the form of Bretherton, Peters and
Back (2004). In `simulate`, `k_th` is `1 / DAY` before the cold-sea factor, and the rate becomes

```rust
let convective_mm_per_day = PICK * math::exp(11.4 * (r - 0.522));
let thermal = k.k_th * convective_mm_per_day / (r.max(0.02) * w_sat(26.0));
let rate = (k.k_dyn * (DYN_FLOOR + (1.0 - DYN_FLOOR) * h) + thermal) * k.lee;
```

Constants (`DIVC` is `CONVERGING_SHARE`; `STEPS` and `STEPS1` are the steps per month of the two passes used
while fitting):

```json
{
  "E_OCEAN": 2.006754386031513,
  "DIVC": 0.18922189356452318,
  "CONVERGENCE_RAIN": 1.0909405808852803,
  "DYN_FLOOR": 0.46704253996207074,
  "R_REF": 0.9478727300096472,
  "RECYCLE": 0.813319904347581,
  "FRONT_K": 1.3447397001051447,
  "SLANT_MAX": 0.5886303755596631,
  "EDDY_K0": 7917173.828626874,
  "EDDY_K1": 10508406.82201327,
  "TROPICAL_EDDY": 0.11058770066476631,
  "PICK": 1,
  "STEPS": 24,
  "STEPS1": 12,
  "CONVERGENCE_MOISTENS": 0.18922189356452318,
  "DIVERGENCE_DRIES": 0.18922189356452318
}
```
