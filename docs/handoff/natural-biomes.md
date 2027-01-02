# Natural desert edges (handoff)

Status: engine 0.16.28-biome2 on master 0.16.28, drawing only. Climate, biome, Köppen and NPP fields are
unchanged. The goldens gain two entries per seed (satellite tiles, biome and Köppen tiles), which the WASM
parity check compares too; the older entries stay the same.

- Colors: `crates/worldcore/src/biome/landscape.rs` (plants, soil, rock, sand) and `riparian.rs` (green river
  banks along the course of the trunk rivers), SPEC §6.9. They follow aridity, temperature and geology, and no
  class boundary. The rates and colors are measured in Blue Marble by aridity and rock type.
- Shores and ice margins: a sea or ice corner takes the mean of the land beside it (`stand_in`).
- Speed: `NearbyLand` keeps the values of the last mesh triangle from pixel to pixel.
- One rule for the class at a point, `biome::prevailing_class`: maps, inspector and splat export.
- Measured results: docs/scorecard.md, "Desert edges in the satellite view".

Known limits
- Deserts still lie in straight east–west belts; that is the climate, which has its own branch.
- Where the aridity of neighboring cells differs strongly, as on some wet coasts of dry land, the color still
  changes within one or two cells, along a straight band.
- Trunk rivers bend only once per cell, so a belt can run straight for a cell or two.
- Hyper-arid ground is darker than the goal of 145 on two of four held-out seeds, and the edge contrast is
  below 85 on one. The brightness depends on the rock: Lichen, the darkest (136), has a
  fifth of basalt there, and Earth about 1 %.

If master moves first: take the next version in `crates/worldcore/src/lib.rs` and
`packages/engine-api/src/config.ts`, renumber the SPEC changelog entry, re-bless the goldens.
