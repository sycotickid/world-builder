# Handoff: mountains as rugged as Earth's (`feature/ridge-texture-strength`)

## Status

PR #46, engine 0.16.29, SPEC v0.4.41 (§7.4), goldens blessed. Merged with 0.16.27 (true km) and 0.16.28 (no lakes on ice)
on `feature/ridge-texture-strength`.

- **Texture** (`terrain::ridge_texture`): one amplitude, 1,500 m at full weight, set from Earth's relief at each height. It takes
  the place of the hills on high ground, and has fewer octaves the farther apart the cells.
- **Relief inside cells** (`World::detail_at`): interpolated between cells, with 350 m more on high ground.
- **Detail erosion** (`World::erodible_relief`, `render::detail_gate`): high ground counts as 700 m of relief, so level plateaus
  get valleys. Rendering, river lines, region planning and satellite shading all use it.

All figures: `docs/scorecard.md`, "Mountain relief against Earth".

## Known limits

- **Two sets of heights.** `terrain.rs` starts the texture at 700 m, in full above 3,200 m, on every planet. `world.rs`
  (`high_ground_m`) scales the same two heights with the height of the highest plateau, as it does the soft ceiling. They agree
  only at 1 g: on a planet with weak gravity, ground gets the full texture lower down than it gets the extra relief inside cells and
  full erosion. The test `ground_is_as_rugged_at_any_gravity_and_planet_size` holds the texture to the fixed heights.
- Other gravities and sizes were compared on two seeds only. At radius 0.5 the highest points fall by 864 ± 300 m there,
  but rise at two of three places of a third seed, so the drop is not general. 0.3 g stays
  very steep (steps over 300 m about ten times as common as on default worlds).
- The 1–2 km band at Standard is 28 % below Earth; the limit was 25 %.
- Steps over 300 m at close zoom are about seven times as common as on Earth, as before the change.
- Ridges have no direction: each cell stretches the noise by its own vector.
- **Cliffs beside lakes.** Detail erosion can cut the ground beside a lake far below its water (`sample_inputs` in
  `detail/mod.rs` holds the lake at its level, but nothing holds up the shore). Example: marlinspike, 15.763° S, 7.417° W, lake at 3,365 m,
  1,867 m down in one pixel. Shore pixels over 100 m below the lake go from 2.9 to 7.7 % with this change, over 300 m from
  0.9 to 2.0 %, with about half as many lakes above 2 km. PR #48 removes them: over 100 m 0.5 %, over
  300 m none, and no cliff is left at marlinspike.

## Closed

- Steep steps do not become more common on ice-free ground with the river heads of 0.16.28. One place went from 39 to 95 steps over
  500 m per 100,000. An independent review of 15 ice-free places in four worlds found 38.8 → 36.5 (−2.4 ± 2.2), more at 5 and fewer
  at 10. It did not reproduce the 39 → 95 exactly. Single places move either way, probably because rivers take other routes
  (likely, not proven).
