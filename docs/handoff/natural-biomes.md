# Natural desert edges (handoff)

Status: engine 0.16.28-biome1 on master 0.16.28, drawing only. Climate, biome, Köppen and NPP fields are
unchanged, and only the golden header moves.

- Cause: the satellite color followed the biome class, so deserts ended within one cell. Now it follows
  aridity, temperature, rock, sand and rivers (`crates/worldcore/src/biome/landscape.rs`, SPEC §6.9).
- Share of the satellite color change inside one 60 km step at desert edges (Blue Marble 0.14), on seeds not
  used for tuning: basalt 0.34 → 0.17, tethys 0.40 → 0.16, juniper 0.27 → 0.27 (small deserts, 77 profiles).
- Not fixed here: deserts still lie in straight east–west belts, because the climate gives too little rain
  to subtropical east coasts. On Earth's topography latitude explains 52 % of the variance in log aridity
  (observed 29 %).
- If master moves first: take the next version in `crates/worldcore/src/lib.rs` and
  `packages/engine-api/src/config.ts`, renumber the SPEC changelog entry, re-bless the goldens.
