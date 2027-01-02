# Natural desert edges (handoff)

Status: drawing (engine 0.16.28-biome1, PR #49) and climate (0.16.28-biome2, this branch). The drawing part leaves
the climate, biome, Köppen and NPP fields unchanged.

- Cause: the satellite color followed the biome class, so deserts ended within one cell. Now it follows
  aridity, temperature, rock, sand and rivers (`crates/worldcore/src/biome/landscape.rs`, SPEC §6.9).
- Share of the satellite color change inside one 60 km step at desert edges (Blue Marble 0.14), on seeds not
  used for tuning: basalt 0.34 → 0.17, tethys 0.40 → 0.16, juniper 0.27 → 0.27 (small deserts, 77 profiles).
- Not fixed here: deserts still lie in straight east–west belts, because the climate gives too little rain
  to subtropical east coasts. On Earth's topography latitude explains 52 % of the variance in log aridity
  (observed 29 %).
- If master moves first: take the next version in `crates/worldcore/src/lib.rs` and
  `packages/engine-api/src/config.ts`, renumber the SPEC changelog entry, re-bless the goldens.

## Climate branch (0.16.28-biome2), not ready to merge

Moisture constants calibrated against observed monthly rain on Earth's topography; see SPEC §6.6 item 5 and
`docs/earth-validation.md`. Two things are open:

- `hydro::tests::finished_worlds_have_no_running_water_on_their_ice` fails: on seed serac two of the ten
  largest meltwater outlets lie below sea level at the finest level, and the test allows one.
- On the default world terraforge land rain falls from 715 to 541 mm and desert grows from 18 to 43 % of the
  land. Seven other worlds change by −10 to +3 %.

Tried and dropped, because the scores stayed the same once the moisture was calibrated: a stationary-wave
pressure response (Gill, Rodwell & Hoskins), jets that vary with longitude, a stronger inversion cap over
cold seas, and ascent from the vorticity balance. Weaker pressure belts (7.7 instead of 10 hPa) raised the
rain scores but slowed the ocean currents below the limit of `winds_and_currents_are_plausible`.
