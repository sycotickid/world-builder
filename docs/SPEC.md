# Terracana World Builder: Technical Specification

**Status:** Draft v0.4.35, 2026-12-28 (private project)
**Scope:** Terracana World Builder is a procedural planet generator, delivered **first as a Windows desktop app (Tauri v2)** and later as a browser build from the same codebase. It simulates tectonics, climate, hydrology, erosion and population spread, keeps a replayable plate history, and lets the user explore, label and export the result.

### Changelog
- **v0.4.35:** trenches that consume only the plate that sinks (engine 0.16.22-r25b, research R25 follow-up). Default worlds change (new golden hashes). *Fault:* where two ocean floors overlapped, the older one was always consumed, whichever way the trench between the plates sank, so both plates were eaten along one trench and their outlines frayed. Now the plate that sinks is consumed. *Where trenches start:* old floor founders beneath its weakest neighbor, not the first one in mesh order, and a long time step starts as many trenches as short ones (each step used to start at most one on plate boundaries and one inside plates). A trench that has just reversed does not turn back for 10 Myr, while the old slab hangs. *Calibrated again:* starts are four times as frequent, and a plate splits only where at least 0.4 % of the globe of floor older than 150 Myr would sink. These values are tuned, not sourced. With them 572 km of new trench appears per Myr (403 before), counting both trenches that a start opens and those that appear where plates begin to converge, and 266 km of running trench turns (80 before). Earth opened about 1,060 in the Cenozoic; by a search summary of a conference abstract (unchecked) that includes trenches that flipped or jumped. Measured on 32 seeds not used for tuning this change, over 2 Gyr, before → after: plate outlines (compactness; Earth 0.33) 0.223 → 0.258, coasts with a trench (Earth 21–32 %) 47.8 → 43.8 %, mean seafloor age (Earth 64) 59.5 → 62.9 Myr, oldest (99th percentile, Earth ≈ 180) unchanged at 222 Myr, volcanic arcs 0.51 → 0.70 % of the globe, share of land above 2 km (Earth ≈ 10.7) 9.4 → 7.7 %. *Known limits:* floor hidden beneath another plate can surface again after a trench turns, on 3.0 % of the globe per Gyr (0.4 before; all floor that comes back falls from 54 to 25 %); less high ground until mountain building follows the trench's own rate (planned next); the seven largest plates still hold 64 % of the globe (Earth 64–94 %).
- **v0.4.34:** overflowing lakes cover level ground on the way to their outlet (engine 0.16.22). Default worlds are unchanged (same golden hashes). In a closed basin the way from a full lake to its outlet can run exactly level with the water for one or more cells, for example where a river cut a glacial dam down to the water below it. Such cells stayed dry, so the lake ended before its outlet, rivers reached the level ground without entering the lake, and the lake's evaporation was taken from the river further on. The lake now wears these cells down by 1 cm and covers them (§6.8b). Found on warm planets without an ocean.
- **v0.4.33:** continents gather again after a supercontinent breaks up (engine 0.16.21, research R28). Default worlds change (new golden hashes). While continents are dispersed, an imposed one-sided overturn of the mantle grows over 100 Myr to 5 cm/yr, drags the plates to one side, and dies down under a supercontinent (Gurnis 1988; Zhong et al. 2007). Its strength is tuned, and it is what gathers the continents; the slabs only choose its direction (a random or opposite direction gathers them as well). A supercontinent must now also be closely gathered, not only connected. Colliding continents press on each other for 70 Myr before their plates weld, at any step length, against a resistance taken from India and Tibet (Copley et al. 2010); the resistance scales with mantle heat, and the 70 Myr shrink in a hotter mantle and on a smaller planet. Crust shortening no longer counts mantle heat twice, so worlds with a mantle heat other than 1 also change by that. Crust is resampled every 10 Myr (at least, when the step does not divide it) instead of every 5 steps, so slow plates also move at steps shorter than the default; default worlds do not change by that. A new measure of gathering does not count continents strung together by narrow necks; the older figures for assemblies in this changelog did count them. With the owner's approval the test `continent_shape` now uses it for its supercontinent part, and its limit on the time spent assembled goes from 45 to 30 %; its other limits stay. The old measure asked only for one connected landmass with 75 % of the continental crust, so loosely joined continents counted as assembled: 2.42 assemblies per Gyr (limit 2.19) and 48.5 % of the time on terraforge. The new one also asks for broad joins and closely gathered crust: 1.21 per Gyr and 15.3 %. On 24 seeds used for nothing before, over 2 Gyr, against 0.16.19: worlds with a gathering that follows an earlier one 1 → 21 of 24, time gathered 0 → 17 %, 1.55 new gatherings per Gyr, core share 0.731 → 0.798, 99th-percentile seafloor age 237 → 220 Myr, median plate speed 3.19 → 3.72 cm/yr, plates 24.1 → 20.9. Between 400 and 2,000 Myr land covers 26.6 % of the globe instead of 24.5 % (+2.0 ± 0.2 points) and stands 102 ± 15 m higher. In finished worlds at 2 Gyr shelf seas fall from 4.5 to 3.3 % of the globe (Earth 4.7 %), because compact continents have 25 % less coast, and rain falls by 58 ± 24 mm (5 %); volcanic arcs cover 0.55 % instead of 0.74 % during the history, and at 400 Myr land above 2 km covers 2.2 % instead of 1.4 % (Earth 3.1 %). Away from the defaults, at mantle heat 1.4–2 land above 2 km covers a fifth more than before R28 (4.5 % of the globe instead of 3.8 % at 1.4 and 1.5) and at 0.3 and 0.5 Earth radii land keeps its share; hot mantles and small planets gather their continents more often (1.9 per Gyr at heat 2, 2.6 at 0.5 Earth radii), planets of 2 Earth radii rarely. On planets of 1.5 and 2 Earth radii land above 2 km covers 2.8 % instead of 1.9 % and 1.8 % instead of 1.0 % of the globe (Earth 3.1 %), and at 2 radii plates move at 4.9 instead of 3.0 cm/yr; at 0.5 radii it covers 5.5 % instead of 2.8 % on a second set of worlds, because the continents gather. At 10 Myr steps land above 2 km covers 0.6 ± 0.2 points more than at 2 Myr steps (0.2 ± 0.2 before R28). Two results are older than the 70 Myr cap on the collision clock: the tallest ground and the thickest sediment do not grow, at 2, 5 or 10 Myr steps; and at ocean 0.2–0.3 sea and temperature stay the same on average within about 2 points and 1 °C, but single worlds differ by up to 25 °C, and one of ten at 0.2 froze over (−55 °C). With the cap, 12 other worlds at each were warmer than before R28 by 8 ± 3 °C at 0.2 and 4 ± 3 °C at 0.3. On 32 other seeds a reviewer found 31 worlds gathering again, for 18.8 ± 1.4 % of the time. On 64 other seeds with the engine before 0.16.19 57 worlds gathered again, for 14 % of the time. Against 0.16.20, 3 Standard worlds at 400 Myr have 14 alluvial fans instead of 13 and 16 meander belts instead of 6; the sea covers 76.1 % of the globe instead of 77.3 %.
- **v0.4.32:** river deposits and filled pits that fit the ground beside them (engine 0.16.20). Default worlds change (new golden hashes). *Walls of sediment:* two rules remove the steep steps in river beds. A river lays nothing down where an ice sheet covers it today, because it can never cut sediment there. Sediment above a cut dam, or on a river that has found a lower way, is cut down to the slope on which the river carries its load on. The 15,000 years of deposition were also one single step, which piled up to 60 m on the first cell of a level reach and little on the next. They are now 15 steps of 1,000 years. That removes no further step, but without it rivers would have to cut 7 to 13 times as much of their sediment again, and cut sediment leaves the model. *Fills:* ground beside a shallow hollow older than the stage was filled to the spill level of the hollow, up to 3.8 m above the hollow it drains into. It is now filled just above its way out. On 34 Draft and 5 Standard worlds, river steps of 30 m or more that the stage added go from 7 to 0 and from 7 to 0. Rivers lay 30 and 36 % less sediment on land (54 % less on three other Standard worlds); what they no longer lay down goes on, 89 % of it to the sea on the 5 Standard worlds. *Fans and meander belts* were also found from sediment that rivers had cut away again. They now count what still lies there: alluvial fans fall from 141 to 64 and meander belts from 27 to 14 on the 5 Standard worlds (111 and 22 before with the new count). Lakes, river count and land area stay within 0.2 % (§6.8b).
- **v0.4.31:** sediment finds its place in the sea (engine 0.16.19). Default worlds change (new golden hashes). After 400 Myr their statistics are the same (12 pairs), but they drift apart with time: after 2,000 Myr land covers 24.3 % of the planet instead of 26.0 % (−1.7 ± 0.4 points on 28 pairs), stands 61 ± 24 m lower on average, has 0.5 ± 0.2 points less ground above 2 km, shelves cover 0.8 ± 0.2 points more, and volcanic arcs cover 0.78 % instead of 0.91 % (−0.13 ± 0.05). *Heaps:* load that found no room on its way over the shelf was dropped on one cell, however high that got: 2 % of the marine load in default worlds, where half of these drops ended above sea level (up to 1.2 km), and 30–84 % at ocean 0.5–0.2, where they grew to 13–73 km. It now runs on downhill, ponds in the lowest floor and spills over into the next low (§6.8b, `tectonics/seabed.rs`). No sea fills higher than a coastal plain, about 22 m above sea level. *Exposed ocean floor:* rivers took rock from ocean floor above the sea without thinning it, so the same floor shed sediment without end (19 % of all eroded material at ocean 0.5; none in default worlds). It now wears down to 1 km of crust. *Sea level:* the level was solved before the step's sediment settled and stored next to the ground after it, so a small sea lost its water in the stored state (worlds of ocean 0.2–0.3 with 5–10 Myr steps finished with up to 100 % land at −60 to −160 °C). It is now solved again at the end of the step, and once more after the erosion that finishes a world. *Breakup:* crust thinner than 18 km turned into ocean floor even where erosion had thinned it high above the sea, so at 20–30 m/s² with ocean 0.3 continents shrank to 1–17 % of the planet in 400 Myr. Now crust breaks up at that thickness only if it is a rift or lies below the sea, and those continents keep 35 %. Over 400 Myr on four new seeds the highest ground at ocean 0.2–0.6 is 9–12 km (was 9–73 km), at 20 and 30 m/s² with ocean 0.3 it is 9–11 km (was 51–155 km), and at 3 m/s² it is 14–20 km. The thickest sediment in default worlds is 12–15 km within 400 Myr, 13–19 km within 1,000 Myr and 14–21 km within 2,000 Myr (before: 13–16, 14–22 and 16–24 km); on a planet of 0.3 Earth radii it reached 19 km. *Known limits:* (1) Small seas spread and become shallow as sediment fills them, because the water keeps its volume: after 400 Myr ocean 0.2 covers 40–52 % of the planet at a mean depth of about 70 m, 0.3 covers 47–52 % (200 m), 0.5 covers 56–60 % (800 m). Longer steps leave more sea in the finished world: at ocean 0.2–0.3 finished worlds have 53–64 % land with 2 Myr steps and 40–52 % with 10 Myr steps. (2) At 0.05 the sea spreads to 23–34 % of the planet and is only a few meters deep. A finished world keeps the area of its sea, not the depth, when it adds relief: such a sea ends up at 21–29 % and about 200 m deep. The rule is older, but it adds far more water to small seas than before, probably because they are now wide and shallow. With 2 Myr steps a finished world holds this many times the water it was given (before in brackets): 1.02–1.03 by default (1.01–1.03), 1.09–1.14 at ocean 0.5 (1.05), 1.27–1.30 for Arid (1.20–1.21), 1.60–1.63 at 0.3 (1.06–1.16), 2.3–2.6 at 0.2 (1.04–1.19) and 21–30 at 0.05 (0–2.2). With 5–10 Myr steps it is 3.0–3.3 at 0.2. (3) Land above a small sea stands too high under strong gravity: 35 km of crust stands at the same height at every gravity, though at 2 g that load is only about 17.5 km of rock, which should stand about 2 km lower above the ocean floor. Erosion therefore keeps thinning it. At ocean 0.3 after 400 Myr, crust under 18 km covers 2–4 % of the continents at 9.8 m/s² (median 17 km thick, 1.6–1.7 km high), 12–15 % at 20 m/s² (11–12 km, 1.9–2.0 km) and 21–22 % at 30 m/s² (5–7 km, 1.9–2.0 km), where 5–6 % of the continents are worn to the last 1 km. Such thin plateaus also cover 3–5 % of the planet at 1.6 Earth radii with ocean 0.35, down to 1.0 km thick, which the random preset can reach. (4) Ocean floor worn above the sea never regrows: at ocean 0.5 and less 30–51 % of the planet is ocean crust thinner than 6.9 km, down to 1.3 km. (5) Worlds with less ocean stay cold (−6 to −22 °C at 0.5, −13 to −36 °C at 0.2), so the Arid preset is mostly frozen instead of a desert world (−26 to −50 °C). The heaps were only part of the cause: the energy balance is solved for air at sea level, which lies 1.3–1.7 km below the mean surface there (0.15–0.3 km in default worlds), so the whole air column is taken to stand too low. A trial that measures it from the mean surface, made before the sea level fix, gave 8–13 °C at ocean 0.2–0.6, but cooled default worlds by 0.3–1.0 °C, so it is a separate change.
- **v0.4.30:** settings at the ends of their ranges (engine 0.16.18). Worlds with the default radius and gravity and an ocean are unchanged (same golden hashes). *Small and low-gravity planets:* crust and sediment columns were counted by load (height × gravity), so their surface lift goes with 1/g, but erosion and deposits were added to them in plain metres. Below 0.44 g a metre of sediment on ocean crust raised the ground by more than a metre, and at 0.3 Earth radii the overshoot grew into terrain of 10¹⁷ m and more. Now only the crust is counted by load. Sediment, strata, volcanic piles, erosion, deposits and dissolution are true metres, in the simulation and in every report, and rock is converted where it enters or leaves the crust: eroded rock, buried cover, matured volcanic piles, plume and arc magma, underplating and subduction erosion (`tectonics/units.rs`). Cover turns to crust by pressure, so at a depth of 1 km / g. Hillslope diffusion takes several passes where cells are small and steps are long, as one pass would overshoot. *No ocean* (`oceanFraction: 0`): the sea level of a planet without water was 0/0 and the next step panicked; it now lies below the lowest ground, so nothing erodes by rivers or waves during the history. The finished world is one closed depression. Lows that water reaches hold endorheic lakes; it used to drain to a lowest cell without a lake. A frozen one has no lakes, as all its water is ice (§6.7). *Known limit, planned as the next change:* sediment that finds no room along its path through the sea is dropped on one cell, however high that gets. At default gravity this builds heaps during the history whenever the ocean is smaller than about 0.6 of the surface (ocean 0.5: 16–21 km, 0.3: 18–74 km, 0.2: 37–127 km), as before this change. **At high gravity with a smaller ocean the heaps are up to 11 times taller than before, worst at ocean 0.3**, because the unit error partly hid them: at 20 m/s² and ocean 0.3 the highest ground during 200 Myr went from 15–21 to 75–123 km. With the default ocean (0.71) and continental crust, high gravity shows no heaps (highest ground 3.1–5.1 km); with little continental crust they can still grow (20 m/s², crust fraction 0.1: 6.4 to 14.5 km on one of two seeds). Worlds with less ocean are also cold (global mean ≈ 0 °C at 0.6, −11 to −26 °C at 0.5, −38 to −60 °C at 0.3, −64 °C and below from 0.2), as temperature falls with height above a sea that lies far below the land. At 0.05, the least the setup panel offers, the sea is buried almost completely (99 to 100 % land).
- **v0.4.29:** a notice before a project from another engine version is opened (§4.5). The version was saved but never compared, so such projects were silently rebuilt into other terrain. The spec used to promise a read-only view of the old world; a project does not store its terrain, so that is not possible and the promise is withdrawn. Chronicle renames and notes follow their worlds; they were lost from view when an engine added a setting, with or without a new version number. No change to generated worlds.
- **v0.4.28:** rivers and lakes that agree with the finished ground (engine 0.16.17). The landforms stage used to patch the flow graph it was given: moraines and outwash buried lake outlets while the lakes kept their old level, so rivers climbed by up to 290 m, and lake outflows were never updated. The finished surface is now routed again (§6.8b), dammed lakes rise to their new spill point, and rivers cut the glacial dams they had time for, with the same threshold at every quality. Outlet breaching in hydrology runs until it settles instead of stopping after three rounds (§6.7).
- **v0.4.27:** age-dependent subduction starts (engine 0.16.16, research R25). Ocean floor older than 100 Myr founders at weak zones (a plate boundary with floor at least 30 Myr younger, such a contrast inside a plate, or its own plate's continent) at a rate that follows the length of such sites and the cube of the floor's excess age, instead of one random try per 60 Myr. A site inside a plate is 50 times less likely to start than one on a plate boundary. Nearly all starts on boundaries reverse a running trench, so new trenches form almost only inside plates; there the plate splits along the new trench and everything behind it sinks as one plate, continents included. A trench sinks one way along its length, and a plate cut in two by another becomes two plates instead of moving on as one. A slab pulls in proportion to its length down to 660 km and its arc starts at 150 km of slab. Continental arcs add 60 km³/km/Myr at 5 cm/yr, rising with the square root of convergence above that and fading faster below it, and R27's retroarc shortening is 1.55 times stronger, which replaces about 30 % of the thickening taken out of the arcs. Measured on 32 seeds not used in tuning, over 3 Gyr, before → after: 99th-percentile seafloor age 343 → 238 Myr (Earth ≈ 180), mean age 61 → 54 Myr (Earth 64), assemblies per Gyr 0.73 → 0.71, share assembled 0.12 → 0.11, core share at 2 Gyr 0.728 → 0.712, plates 13 → 25, area of the seven largest plates 83 → 63 %, land 26.0 → 24.8 %, share of land above 2 km 14.1 → 10.1 %.
- **v0.4.26:** nested lows in closed basins (engine 0.16.15). A dry basin that keeps its water used to get one lake, grown from its deepest cell, and all its rivers were sent there by a search that ignored height, so water climbed inner ridges (by up to 720 m) and lows behind them were left as unreported hollows. Now every low of a closed basin gathers its own catchment and holds its own closed lake or playa; it spills over its lowest sill into the next low only when its inflow covers the evaporation of its full lake, and lows that fill to a shared sill merge (Fill–Spill–Merge, Barnes et al. 2021, with evaporation as the loss). A spilling low cuts its sill like any open lake, but not below the next lake. A closed lake reports and evaporates only the area its inflow can support, which may be less than one mesh cell (before, at least one whole cell, so closed lakes evaporated about a third more than they received). The river below an open lake starts with the lake's own outflow; it used to carry the water the lake had evaporated. After hydrology no water climbs more than 5 m, the depth below which a hollow holds no lake (plus 1 cm where a closed lake stands on level ground). In finished worlds rivers still climb by up to 290 m where the landforms stage raises the outlet cell of an existing lake and not the lake. On 16 seeds at 400 Myr: hollows deeper than 5 m without a lake 61.7 → 4.3 per world, lakes 289 → 312, lake share of land 2.22 → 2.05 %, water reaching the sea −0.07 %, mean closed-basin share unchanged (10.7 %), climate and scorecard nearly so. The closed-basin share can rise on single worlds (sorrel at 1500 Myr 13.2 → 14.9 %, ostrava 11.4 → 16.6 %; on ostrava the outlet channels of other lakes had cut the rims of two large closed basins, which now stay closed).
- **v0.4.25:** strong cratons that also form, and island arcs and plateaus fixed at convergent margins (engine 0.16.14, research R30). Distal shortening (far-field, flat-slab, retroarc) localizes in the mobile belts around a craton: craton crust takes a tenth of what a mobile belt (orogen or rift crust) takes (`CRATON_WEAKNESS`), about a third of the average for ordinary continental crust, whose noise-patchy share is zero on more than half of its cells. Neither distal shortening nor the distal reach of a collision re-types craton as orogen; arcs, sutures and collision overlap still rework cratons at their margins (Lenardic et al. 2003; Pearson et al. 2021). Re-typing had cut cratons from ≈ 33 % to ≈ 6 % of continental crust over 3 Gyr, so rifting lost the strong keels it is steered around. Ordinary continental crust ≥ 30 km thick with no tectonothermal event (not continental, on a plate boundary, in the convergent zone, or erupting) for 1400 Myr becomes craton (`CRATON_STABLE_MYR`, `CRATON_MIN_KM`; per-cell `stable_myr` carried with the crust). Thick oceanic crust the arc did not build joins the arc only in the forearc (`ACCRETION_HOPS` = 1 cell); before, R11's plume plateaus up to four cells behind any trench were re-typed, doubling the continental crust interact adds. Island-arc crust drowns only below 14 km (`ISLAND_ARC_KM`), not 18 km. Plateaus on the downgoing plate are subducted whole; docking them is a research item. New diagnostics: `SimState::step_observed` and `examples/compactness_trace` (per-stage attribution of the core share; `earth` puts ETOPO1 on the same mesh: core share 0.74–0.76, thin share 0.04–0.05). `tests/continent_shape.rs` now checks, over eight seeds, the mean core share above 0.70 with every world at least 0.65, the mean thin share below 0.042 with every world below 0.05, area drift below 0.02 on every world, and the supercontinent cadence (0.59–2.19 assemblies per Gyr per seed, Earth's 1.0–1.67 widened by two Poisson standard errors over 24 seed-Gyr; at most a fifth of spacings under 200 Myr; at least four spacings). Measured on 16 seeds × 3 Gyr against 0.16.13: mean core share at 2–3 Gyr 0.703 → 0.722, samples below 0.70 (1–3 Gyr) 104 → 23 of 320, thin share at 3 Gyr 0.042 → 0.040, craton share at 3 Gyr 5.7 → 15.1 %; interact's new continental cells 2562 → 1690 per seed per Gyr at 2–3 Gyr. Regressions: relief-gate coast terraforge / alpha / kepler / beta 269 / 212 / 180 / 267 → 194 / 234 / 226 / 301 m (2 → 3 misses); R7 aggregate (4 seeds) 0.897 → 0.867 at 400 Myr (2 → 4 fails), 0.833 → 0.870 at 2000 Myr (4 → 2); one of 20 worlds (theta) ends below the per-world shape bounds at 3 Gyr. Craton formation cannot act before 1400 Myr, so the 400 Myr changes come from the island-arc, plateau and craton-strength fixes. Known limits: histories still depend on the step length (island-arc conversions more than one cell behind the trench grow with longer steps); every clock starts at zero, so about a third of the new craton appears just after 1400 Myr; island arcs mature only at fast convergence (in a two-plate test, from ≈ 6 cm/yr).
- **v0.4.24:** 2D maps. "Globe | 2D map", with an equirectangular map (new, default) and a square Mercator map; both show the whole world once and revolve without end (§7.1, §7.4, `docs/design/2d-maps.md`). Export crops that end at 180° are right (they came out almost planet-wide), a full-width crop is the whole world, and a view across 180° exports as its two sides instead of being cut. No change to generated worlds.
- **v0.4.23:** high-detail regions: a 62.5 m detail-erosion level solved only inside areas the user picks (current view, drawn rectangle, or the export crop), with an estimate before generating, progress and cancel, an outline on the map, deep tiles (z ≥ 11) and fine detail-erosion exports that use it, a continuous cross-fade at the area's edge, and "Export this area" (crop, detail erosion and 62.5 m pixels preset; an area across the antimeridian exports as its two sides; exports with relief in the file report the resolutions it really contains, counted over every pixel) (§7.4, §8, `docs/design/region-detail.md`). Region patches have their own memory budget and are never evicted while the area exists. World generation output, goldens and default exports are unchanged.
- **v0.4.22:** integration audit 4 (engine 0.16.13). The volcanic activity threshold is a rate (5 m/Myr, 10 m in a 2 Myr step) instead of 10 m per step, and the smoothed uplift rate keeps 60 % per 2 Myr instead of per step, so histories with a non-default `stepMyr` erupt and uplift like default ones; default output is unchanged (same golden hashes). The unused fixed-depth ocean heat capacity left over from R12c is removed. §6.2 now describes R27's trench kinematics, and the plate boosts are those of rifting and new plates. Findings and owner items, including fixes held back because they change output: `docs/audit/audit-4-integration.md`.
- **v0.4.21:** seasonal ocean mixed layer (engine 0.16.12, research R12c). The ocean tile's mixed layer is 20 m deep in summer (40 m in the tropics, 50 m under circumpolar westerlies) and 200–450 m in winter; a deepening layer entrains the water it left behind in spring (heat-conserving two-layer column, reemergence); seasonal sea ice stores the latent heat of 1.5 m of ice; OLR `A` recalibrated 225.5 → 228.5 W/m² and the quick annual model's albedo offset 2 → 6.5 K. Measured on 4 seeds, Standard, before → after (terraforge / alpha / kepler / beta): surface temperature 15.8 / 16.8 / 17.0 / 13.7 → 15.2 / 15.7 / 16.0 / 15.0 °C, land 9.6 / 14.3 / 12.1 / 2.4 → 9.1 / 13.1 / 11.1 / 7.5 °C, poles (> 60°) −10.1 / −6.3 / −6.1 / −16.7 → −9.9 / −7.2 / −6.8 / −8.4 °C, equator–pole contrast 36.5 / 33.3 / 33.0 / 42.2 → 35.2 / 33.0 / 32.6 / 33.5 K; polar land ice N/S 47/37 / 0/16 / 39/1 / 94/53 → 49/22 / 0/26 / 41/1 / 0/58 % (beta's northern ice sheet no longer forms); annual-mean sea-ice area N+S 22 / 28 / 23 / 24 → 22 / 32 / 24 / 21 M km²; mean seasonal range land 18.9 / 16.3 / 17.9 / 19.5 → 19.5 / 17.1 / 18.9 / 20.3 K, ocean 8.4 / 8.5 / 8.1 / 8.2 → 8.8 / 8.1 / 8.6 / 8.7 K; land precipitation 746 / 1187 / 837 / 953 → 758 / 1132 / 829 / 951 mm; Köppen C 14.7 / 17.5 / 10.4 / 12.0 → 19.4 / 19.3 / 13.1 / 16.3 % and E 22.6 / 13.3 / 20.0 / 34.5 → 18.8 / 9.7 / 16.2 / 18.8 % of land. History and terrain are unchanged. Earth harness: global mean 15.05 → 14.23 °C (obs 14.2), zonal T RMSE all / land 1.66 / 1.67 → 1.26 / 1.97 K, Köppen C 8.8 → 11.8 % and E 17.0 → 15.1 %, Greenland 75 → 73 % iced, Namib / Atacama 99 / 169 → 139 / 259 mm. Details: `docs/research/r12c-seasonal-mixed-layer.md`, `docs/earth-validation.md`.
- **v0.4.20:** eruption-clock fix (engine 0.16.11, audit of R11). Lava and debris shed off an overfull edifice onto its flanks now restart the flank's eruption clock (≥ 10 m in a step, the same activity threshold as a direct eruption). Before, a flank built only by spill from an active plume shield kept the age of a parcel that never erupted, so it read as extinct beside the active vent: it looked weathered in the terrain, could start to mature into the crust, fell out of the active-shield and arc landforms and broke the age progression of plume tracks. Draft check (`volcanism-test`, 160 Myr): mean eruption age of oceanic plume-track parcels within 300 km of an active plume 0.69 → 0.57 Myr, beyond 1000 km 17.5 Myr unchanged.
- **v0.4.19:** polar climate (engine 0.16.10, research R12b). With ice-age cycles, glacial ice sheets must survive the interglacial optimum (+1 K × polar amplification) before today's accumulation areas are added; snowfall on a raised sheet follows Clausius–Clapeyron (7 %/K); the ice-albedo cooling scales with sheet size (fetch for small caps, katabatic outflow for large sheets); the ocean overturning reaches polar-connected subpolar seas, the halocline cap judges the sea at the temperature the inflow sets, and hemispheres without a circumpolar channel get 15 % more extratropical EBM diffusivity (also in the quick 1D EBM); the fog-desert cap's subsidence term counts only over water colder than the zonal mean. Measured on 4 seeds, Standard, before → after (terraforge / alpha / kepler / beta): surface temperature 12.1 / 14.3 / 14.0 / 12.1 → 15.9 / 16.2 / 17.1 / 13.7 °C, land 1.9 / 13.8 / 5.0 / −0.7 → 9.6 / 17.3 / 12.2 / 2.5 °C, poles (> 60°) −22.0 / −9.2 / −16.4 / −22.6 → −10.1 / −6.4 / −6.0 / −16.6 °C, equator–pole contrast 47.3 / 34.5 / 42.5 / 47.9 → 36.4 / 32.8 / 33.0 / 42.2 K; polar land ice N/S 100/100 / 74/98 / 100/100 / 100/100 → 47/37 / 0/17 / 39/1 / 94/50 %; annual-mean sea-ice area N+S 38 / 44 / 38 / 34 → 22 / 37 / 23 / 24 M km²; land precipitation 659 / 909 / 757 / 902 → 747 / 1007 / 836 / 952 mm; Köppen E 35.6 / 17.4 / 35.4 / 38.5 → 22.6 / 8.3 / 20.0 / 34.4 % and D 3.9 / 6.7 / 3.7 / 8.0 → 14.0 / 13.6 / 16.6 / 11.4 % of land. History and terrain are unchanged. Earth harness: zonal T RMSE all / land 1.74 / 1.95 → 1.66 / 1.67 K, Köppen E 18.1 → 17.0 %, Greenland 91 → 75 % iced, ice elsewhere 1.15 → 0.23 % of land, Norwegian Sea Jan −16.5 → −8.9 °C, Namib / Atacama 81 / 153 → 99 / 169 mm. Details: `docs/research/r12b-polar-climate.md`, `docs/earth-validation.md`.
- **v0.4.18:** climate bias fixes (R12): a marine-inversion cap on onshore rain over cold, subsiding coasts (fog deserts), mountain barriers to eddy moisture mixing, and a shared slantwise-ascent budget for fronts and warm advection; runoff anchored to the Budyko/Fu curve (R15); Earth validation now also reports the land runoff ratio (engine 0.16.9, research R12 + R15). Measured on 4 seeds, Standard, before → after: land precipitation falls 12–17 % (terraforge / alpha / kepler / beta 785 / 1032 / 913 / 1087 → 659 / 909 / 757 / 902 mm), Köppen B rises 0.4–5.0 points and C falls 0.5–4.6, surface and land temperature fall 0.06–0.19 K and the equator–pole contrast moves by less than 0.1 K. The history and synthesized terrain are unchanged; the final hydrology pass cuts less where Fu runoff is lower (final highest point 5.2 / 7.3 / 6.1 / 6.8 → 6.4 / 8.0 / 6.4 / 6.9 km on the 0.16.7 base). R7 aggregate (4 seeds, 0.16.7 base) 0.841 → 0.850 at 400 Myr and 0.846 → 0.853 at 2000 Myr, no hard failures. Earth harness: zonal P RMSE all / land 335 / 215 → 328 / 183 mm, Namib / Atacama 508 / 458 → 81 / 153 mm, land runoff ratio 0.42. Details: `docs/earth-validation.md`.
- **v0.4.17:** plume lifecycles (engine 0.16.8, research R11). Plumes are born throughout the history by a Poisson process keyed by birth index (one per ≈ 18 Myr at mantle heat 1, thinned in proportion to mantle heat and, with secular cooling on, to the vigour at the birth time), so the schedule is independent of the time step. Each lives 70–350 Myr (log-uniform), waxes, pulses and wanes, has a buoyancy strength spanning 20× (0.2–4), drifts slowly (0.2–1.5 cm/yr) and arrives with a flood-basalt head whose volume scales with strength^1.5 (≈ 2 × 10⁵ – 2 × 10⁷ km³). 70 % of births rise in generation-zone rings around two antipodal lower-mantle provinces. The `hotspot_count` initial plumes are mid-life at the start and die off. Plume heads record a *Large igneous province* event and timeline marker. The scorecard gains a *Plumes & LIPs* group. The tectonic carbon cycle's plume source reads these tails and heads, so its outgassing follows plume births and deaths.
- **v0.4.16:** plate speed limits and slab pull by slab age (engine 0.16.7, research R10). Slab pull weights each subducting boundary by √(age / 80 Myr), saturating at 80 Myr, instead of linearly from 0.5 (slab negative buoyancy ∝ lithosphere thickness ∝ √age), with the slab gain raised from 4.5 to 5.5 cm/yr; it combines with R26's trench resistance and R27's rollback suction unchanged. Each plate's RMS surface speed is capped by its continental fraction (20 cm/yr oceanic, 10 cm/yr above half continental, × 0.8 for plates more than a quarter craton, all × `mantleHeat`) within the existing 11 cm/yr angular bound. R10's triangular initial ocean ages are already in place since R24. §6.2 step 7 describes the driving forces and the emergent aging. Measured with `examples/ridge_diag` on 4 seeds at 500–2000 Myr, before → after: median plate RMS speed 2.58 → 3.06 cm/yr (Earth 4), ocean-floor production 3.10 → 3.25 km²/yr (Earth ≈ 3), mean seafloor age 70.2 → 63.8 Myr (Earth 64), 99th percentile 393 → 369 Myr (Earth ≈ 180), flat-slab share 8.9 → 10.1 % (Earth ≈ 10 %). Relief-gate coast (0–100 km) terraforge / alpha / kepler / beta 208 / 275 / 217 / 311 → 253 / 372 / 216 / 302 m; peaks up to 9.7 km (alpha). R7 aggregate (4 seeds) 0.802 → 0.841 at 400 Myr and 0.823 → 0.846 at 2000 Myr, no hard failures.
- **v0.4.15:** trench rollback and back-arc basins (engine 0.16.6, research R27). Trenches move as Lallemand et al. (2008) found for neutral subduction zones, at half the subducting plate's trench-normal speed minus a rollback of 2.3 cm/yr for slabs 50 Myr and older (less for younger, ∝ √age). Half of the overriding plate's departure from that motion deforms it: shortening drives R23's retroarc shortening and flat slabs (instead of the overriding plate's absolute speed), and extension beyond 0.5 cm/yr stretches continental and arc crust 4–6 cells behind the trench into rift crust (ocean floor once thinner than 18 km) and spreads new floor behind intra-oceanic arcs, on as much area as opened. Trench suction needs a rolling-back slab, and a shortening margin pushes back on its plate. Measured on 8 seeds, Standard, before → after (measured on the pre-R13 base): 69 % of trench length retreats (Earth 62–78 %), mean trench velocity −1.0 cm/yr; about 25 active back-arc basins (7 longer than ≈ 500 km) over 1.5 M km²; flat-slab share 6.2 → 8.6 % (Earth ≈ 10 %); 8-seed mean coast 261 → 256 m, no peak above 8.4 km; R7 aggregate 0.833 → 0.819 at 400 Myr and 0.805 → 0.827 at 2000 Myr, no hard failures; supercontinents 0.88 → 1.12 assemblies per Gyr; scorecard p99 seafloor age 310 → 382 Myr at 2000 Myr. Details: `docs/research/r27-trench-rollback.md`.
- **v0.4.14:** steady-state **tectonic carbon cycle** (`co2Evolution: tectonic`): CO₂ is solved every 10 Myr where outgassing from the simulated ridges, arcs, plumes, rifts and rising orogens balances kinetic- and supply-limited silicate weathering (Maher & Chamberlain 2014) plus seafloor weathering and organic burial; the timeline shows the CO₂ and temperature curves and the finished climate uses the CO₂ reached at that time. Optional **planet age and secular cooling** (`tectonics.planetAgeGyr`, `tectonics.secularCooling`) scale tectonic vigour and mantle degassing with age (§6.2 steps 9–9b). Default output unchanged (engine 0.16.5, research R13 + R17). The `*_REF` source and weathering references were calibrated on the 0.14.1 world (means over terraforge, alpha, kepler, beta); per owner decision they are recalibrated on the current world once the open research PRs have merged. Ridge production is the young-floor area, which since R24 counts only floor created where plates move apart.
- **v0.4.13:** rivers-first detail tiles (R14): coarse trunk rivers (≥ ≈ 635 m³/s) are laid down first as fixed channel paths in the detail-erosion cascade, so carved valleys and drawn rivers coincide and trunks stay continuous across patches and levels; drawn trunks get a sine-generated meander planform with braids and floodplains (§7.4). World generation output is unchanged; detail patches and river tiles change (engine 0.16.4, research R14).
- **v0.4.12:** plate driving forces after a supercontinent breakup (engine 0.16.3, research R26). Each plate's drag now includes resistance at its trenches (plate bending and the slab's coupling to the upper mantle) equal to the basal drag of a 400 km strip per unit trench length, so slab-attached oceanic plates no longer speed up as they shrink (Forsyth & Uyeda 1975; Conrad & Hager 1999). Ridge push becomes a body force over the cooling lithosphere, growing with the age of the floor up to 80 Myr, so young basins barely push (Turcotte & Schubert 2014). Measured on 4 seeds, Standard, before → after (measured on the pre-R23 base): production 3.4–4.1 → 3.0–3.7 km²/yr at 400 Myr and 3.8–4.3 → 3.2–3.6 at 2000 Myr (Earth 3.0); mean seafloor age 39–47 → 49–60 and 42–46 → 54–63 Myr; median plate speed 3.9–6.1 → 3.0–3.9 and 3.6–4.5 → 2.8–3.3 cm/yr. Kepler's land at 400 Myr goes from 15.8 to 24.7 %, which clears its hard failure (largest eustatic anomaly 805 → 316 m). The aggregate goes 0.826 → 0.807 at 400 Myr and 0.893 → 0.845 at 2000 Myr: relief is lower at the slower convergence, and the relief-gate coast band now misses low on all four seeds (8-seed mean coast 271 → 229 m). Supercontinent cadence: 0.92 assemblies per Gyr (was 1.08), share assembled 0.12 (was 0.18). Details: `docs/research/r26-post-breakup-ridges.md`.
- **v0.4.11:** ocean floor, sea level and the supercontinent cycle (engine 0.16.2, research R24 + R8 + R16, with two owner decisions). **Ocean depth and shelves (R8 + R16):** Oceanic floor follows the GDH1 depth–age curve (old floor flattens near 5.65 km), carries pelagic clay and carbonate ooze, and sediment on oceanic crust lifts the floor by the water-loaded factor 0.44. Marine deposition progrades the shelf at the 130 m shelf break after filling to wave base; Phase F trenches narrow to ≈ 60 km. The scorecard reports the ocean depth budget (ocean on continental crust, depth over oceanic and continental crust), seafloor age, ocean sediment, passive and active shelf widths and the history's eustatic range. Eustasy mode A and a 0.40 continental crust fraction are not adopted. Passive-margin crust is stretched toward the continent's edge (22 / 28 / 31.5 km over the outer three cells), so continental slopes stand on thinned crust and the area-pinned sea level cuts the continents lower (ridge datum ≈ 2.8–3.0 km below sea level instead of 3.2–3.5). **Ocean-floor production follows the plate motions (R24):** Crust that fills a gap keeps ageing until the next resample makes it part of the reference; it used to restart at age 0 every step, so up to 10 Myr of ridge crust entered the record at 2 Myr. A gap along a transform or convergent boundary (the plates around it are not moving apart) is a cell-scale rounding hole paired with an overlap nearby, and the neighbouring ocean floor now fills it instead of new crust. Production on the four default seeds falls from 7.2–8.3 to 3.3–3.8 km²/yr (Earth ≈ 3) at 400 and 2000 Myr, matching the net opening of the plate pairs; mean seafloor age rises from ≈ 39 to 49–57 Myr (400 Myr) and 54–66 Myr (2000 Myr). Supercontinents now cycle at an Earth-like cadence (8 seeds over 3 Gyr: mean tenure 363 → 210 Myr, spacing 587 → 750 Myr, share of time assembled 0.33 → 0.22; Earth ≈ 100–250 Myr, ≈ 600 Myr, ≈ 0.25–0.4): a continental rift opens about an Euler pole beyond the continent's end (zipper) and avoids cuts that would close behind it, plates still spreading apart along more of their boundary than they collide on do not weld, breakup sets the halves' mantle drives apart, a docking terrane keeps a rift's drift, the rifting clock follows the larger continent, and continental plates shed ocean floor once it is as large as the largest oceanic plates. The continent-shape test checks the cycle (share assembled, spacing, tenure) and the fatness of dispersed continents. **Sea level follows the ocean's water volume (owner decision):** `oceanFraction` is now the ocean share at the start: the water volume is what fills the starting basins to it, and from then on ridges, sediment and collisions move sea level, so the share drifts with the tectonics (8 seeds at 2000 Myr: 21–30 % land, six of eight within 2 points of the setting; eustatic swings ≈ 110–460 m). The starting ocean floor is in steady state (Parsons' triangular age–area distribution, oldest 180 Myr), so the basins do not shoal and flood the continents as the history begins; the detailed terrain and timeline frames keep the history's sea level. Routes compared in `docs/research/r24-ridge-production.md` §8: water volume moves mean land (1070 → 963 m at 2000 Myr), land ≥ 1 km (43 → 34 %) and ocean on continental crust (7.6 → 10.5 %) toward Earth; ocean depth (4.1 → 4.4 km) still needs wide continental margins. Initial supercontinents break up sooner (alpha 1050 → 250 Myr, beta 360 → 280, kepler 300 → 330): a collision restarts the rifting clock from when the continents first met, halves of a failed rift keep the clock they had, crust near a rift's Euler pole counts against a cut, the upwelling under a supercontinent pushes all its plates outward when it rifts, and the rifting rate grows while a continent stays whole (thermal insulation). Supercontinent cadence over 3 Gyr (8 seeds): mean tenure 159 Myr, spacing 825 Myr, share assembled 0.15. **The subduction girdle pulls supercontinents apart (owner decision;Collins 2003; Gurnis 1988; Zhong et al. 2007; Yoshida 2013). Each landmass has a girdle share: the part of its coast that trenches pull outward in balanced, opposing directions. Rollback extension raises the rifting rate by up to 2×, the mantle warming under a landmass is split into insulation (35 %) and the girdle's return flow (65 %), plates of a supercontinent rift on its assembly clock, and cuts favor old sutures under girdle tension. The one-off push at a supercontinent rift becomes a continuous degree-1 dispersal flow away from an upwelling that warms under the supercontinent and cools after it disperses, so fragments keep drifting apart. Supercontinent cadence over 3 Gyr (8 seeds), without → with the girdle pull: initial breakups alpha / kepler / beta / gamma / zeta 250 / 330 / 280 / 180 / 120 → 110 / 240 / 200 / 180 / 120 Myr, assemblies 0.96 → 1.08 per Gyr, mean tenure 159 → 165 Myr (max 650 → 740), share assembled 0.15 → 0.18 (Earth 0.25–0.4). Details and the variants tried: `docs/research/r24-ridge-production.md` §10. R7 scorecard (4 seeds): aggregate 0.841 → 0.826 at 400 Myr and 0.835 → 0.893 at 2000 Myr; kepler's high stand after its initial breakup reaches 805 m (15.8 % land at 400 Myr, a hard failure; follow-up on post-breakup ridge production).
- **v0.4.10:** continental crust budget (engine 0.16.1, research item R23). **Crust returns to the mantle:** subduction erosion grinds the forearc of ocean–continent margins down to the stretched-margin profile (≈ 30 km³ per km of trench per Myr at 5 cm/yr, Scholl & von Huene 2009), and arc and orogen roots deeper than 52 km turn to eclogite and founder (e-folding 65 Myr). **Flat slabs** need a buoyant slab (floor younger than ≈ 16 Myr, or a plateau or hotspot track at the trench) and an overriding plate driven toward the trench over the mantle; they underlie ≈ 11 % of ocean–continent margins (was ≈ 50 %; Earth ≈ 10 %, Gutscher et al. 2000). **Retroarc shortening:** an overriding plate advancing on the trench (up to full strength at 3 cm/yr) thickens its crust 3–7 cells behind the arc (Andean fold-thrust belts and the Altiplano; Lallemand et al. 2005, Oncken et al. 2006), while a retreating one does not. **Lower-crustal flow:** half of an active belt's lower-crustal relaxation now flows sideways into thinner crust of the same plate (Clark & Royden 2000), so belts widen into plateaus instead of losing that crust. Over 1–3 Gyr (8 seeds) mean continental crust 38.8 → 37.5 km, mean land 960 → 790 m (Earth 790 m), land ≥ 1 km 28 → 23 % (Earth 25.5 %), and the crust volume is in steady state.
- **v0.4.9:** erosion calibration and long-run uplift decay (engine 0.16.0, research R18). Stable continental crust inland of the 2-cell margin strip only thins toward the margin profile; crust that erosion thinned is no longer regrown, so eroded rock leaves the continents instead of coming back while its sediment stays. Continental cover deeper than 1 km compacts into crust of the same mass (e-folding 150 Myr, ρ ≈ 2500 kg/m³), so old sediment stops lifting the surface like loose fill (mean continental cover ≈ 2 km → ≈ 1 km over 1–3 Gyr). Fluvial erodibility and hillslope diffusivity are stored in physical units (K = 7.25 /Myr for E = K·k·√A·S², κ ≈ 75 m²/yr) and converted with the history mesh spacing, so erosion no longer depends on planet radius; fluvial erodibility is 30 % above the old value. Idle belts collapse over ≈ 70 Myr (was 80). A continental mass ledger (rock eroded, sediment to land and sea, relaxation regrowth, burial, denudation rates) is kept per history frame and reported by the scorecard and `examples/longrun`; it shows that the largest continental crust flux is tectonic thickening at ocean–continent margins (≈ 8 km³/yr, mostly flat-slab far-field shortening and arcs; continental collisions add only ≈ 0.1–0.2 km³/yr), removed again by belt relaxation.
- **v0.4.8:** engine audit fixes (engine 0.14.1). Re-running from a stage now equals a fresh generation (stage-input snapshots, §6 rerun contract). The final hydrology pass after the climate re-pass is routing only (§6.7.6), not a second erosion run. Planet inputs are sanitized (gravity 0.5–50 m/s², density 1–15 g/cm³, no NaN). One shared Thornthwaite PET with the planet's obliquity, exact solar declination and a hot-climate cap; tilt outside 0–90° folds to its obliquity. One shelf-break depth (130 m) and wave base (80 m). Coastal-flat smoothing is resolution-independent. Population runs are capped at 200 kyr with at most about 64 snapshots. Golden hashes are FNV-1a 64; new determinism tests cover a 200 Myr timeline, fork and resume, thread-count independence and rerun equivalence.
- **v0.4.7:** continents stay compact over billions of years (engine 0.14.0). A continent drifting away no longer leaves a copy of its trailing edge in every gap (only a continent torn between two plates leaves rift crust); a surplus of continental area drowns the narrowest crust first (strips, spits, relic arc and orogen ribbons) instead of eroding broad coasts evenly; rifting cuts the plate's largest continental block, rejects cuts that leave a strip and resists crossing cratons, except that supercontinents usually tear anyway; ocean rifts never slice a continent. Orogens and arcs with no convergence nearby collapse over ≈ 80 Myr, and crust thicker than 65 km spreads under its own weight (≈ 20 Myr), so plateaus stall near 70 km and long timelines keep their hypsometry. Plate ids are reused; checkpoints drop the event log and are thinned past 64. Crust "fatness" over 1–3 Gyr rose from ≈ 0.33 to 0.45–0.70.
- **v0.4.6:** chronicle polish: generated names are never numbered (blended letter chains, look-alike rejection); era and chapter events are summarised as prose with a few notable events, the full log moving to an *Annals* appendix per civilization; causes read as prose; the geological backdrop is told in three short prose sections; the era heat map uses an equalised (rank) scale per snapshot. Default output unchanged.
- **v0.4.5:** the **Chronicle**: a docked right-hand panel with an era ribbon, in-world historian prose (deterministic templates), a geological backdrop linked to the plate timeline, era snapshots on the map (paleo-coastline, ice, settlements, ruins, routes, population heat map), fly-to, era-by-era migration animation, renames and notes stored in the project, replaceable civilizations (own name lists, descriptions, merges), its own `chronicleDetail` setting, and Markdown / JSON / PDF history-book exports (§6.10.1, §7.5, §8). Default output unchanged.
- **v0.4.4:** climate refinement: an ocean heat-transport model with real SST anomalies (warm boundary currents, cold upwelling), cold-air outbreaks, Bowen-ratio desert heating, high-plateau winter domes and a moisture rework (warm advection, trade inversion, land convection) that moves rain from the tropical oceans to land (engine 0.13.1).
- **v0.4.3:** simulated volcanism. Arcs, mantle plumes (with plume-head flood basalts) and rifts build volcanic piles on the crust parcels during the history; calderas, volcanic arcs, shield volcanoes, island and seamount chains, traps and oceanic plateaus are detected from them instead of placed (engine 0.12.0).
- **v0.4.2:** emergent stratigraphy: the plate history records shale, sand/sandstone, limestone, evaporite and flood basalt by deposition environment; mesas, buttes and karst now emerge from scarp retreat and carbonate dissolution instead of placement (engine 0.10.1).
- **v0.4.1:** coastal lowlands from wave planation and graded alluvial plains, low forearcs, 80 km crust cap and cold-based summit ice (engine 0.9.0).
- **v0.4:** renamed **Terracana World Builder** (matches the Terracana brand icon). Updater publishes through GitHub Releases; Windows code signing is wired but disabled until a certificate is supplied. Realism pass from user review: irregular force-driven plate motion, compact continents with wide ocean basins, inland relief, clumped population, and a sparse niche-landforms stage (§6.8a).
- **v0.3:** named Terraforge (private). Windows-only for v1, web later. Historical eras added as an optional population feature that scales with the detail tier (§6.10.1).
- **v0.2**
  - Desktop-first (Tauri).
  - Variable planet radius.
  - User-placed continental plate seeds; atmosphere composition inputs; human spawn points.
  - Population detail tiers (Low to Extreme).
  - Goal steering replaced by **history replay and branching**.
  - Licensing resolved.
- **v0.1:** initial draft.

---

## 1. Goals and non-goals

### Goals
1. **Physically motivated, believable output.** Continents, mountain belts, rain shadows, river networks, deserts and settlement patterns should come out of simulated processes. Hand-tuned noise alone should not be what creates them.
2. **Fully deterministic.** The same `(engineVersion, config, seed)` produces bit-identical worlds on every supported machine: Windows x64 in v1, then the browser build. The core is written so macOS and Linux can be added later without output drift.
3. **User-defined starting conditions.** The user places the continental plates, sets the planet and atmosphere parameters, and optionally chooses humanity's spawn points.
4. **History you can navigate.** Plate history is recorded as it runs. The user can scrub to any moment, **finish a full world at that time**, **continue** the simulation, or **fork** it with changed parameters.
5. **Local-first.** No server compute and no account. A "Standard" world should build in about 60 s or less on a mid-range 2024 laptop.
6. **Explorable.** Globe and flat map, smooth zoom from planet scale to roughly 1 km/px, layer toggles, inspection, labeling.
7. **Exportable.** Heightmaps (16-bit/float), color maps, elevation-step maps, vector layers and game-engine-ready assets, from finished worlds and from any history frame.

### Non-goals (v1)
- Real geophysical accuracy (no mantle convection CFD, no GCM).
- Individual-person simulation, politics or written history. Population is a density field. At the Extreme tier it adds coarse migrating **groups** (bands), not individuals.
- Multiplayer or cloud accounts. Sharing means sharing a recipe string or a `.world` file.
- Caves, overhangs or volumetric terrain. Terrain is a heightfield.
- Automatic "reach Pangea" goal solving. The user finds the moment they want in the history instead, with the help of timeline markers (§6.3).

---

## 2. Architecture

### 2.1 Overview

```
┌────────────────────────────────────────────────────────────────────────┐
│  apps/ui  (React + TypeScript + Vite), the same UI for desktop and web │
│  ├─ Setup: planet, atmosphere, plate-seed placement, spawn points      │
│  ├─ Build progress (live stage previews, cancel)                       │
│  ├─ Timeline (history scrubber, branch graph, frame markers)           │
│  ├─ Explorer (MapLibre GL v5: globe + flat, terrain, labels)           │
│  └─ Export dialog                                                      │
│              │  EngineAPI (TypeScript interface)                       │
│      ┌───────┴─────────────────────┐                                   │
│  NativeEngine (desktop, v1)    WasmEngine (web, later)                 │
├──────┼─────────────────────────────┼───────────────────────────────────┤
│  apps/desktop (Tauri v2, Rust)  │  crates/worldwasm + WasmEngine (web) │
│  ├─ IPC commands + Channels     │  ├─ module Web Worker, JSON RPC      │
│  ├─ `world` URI-scheme tiles    │  ├─ `world://` via addProtocol       │
│  ├─ Project store (disk, mmap)  │  └─ IndexedDB library                │
│  └─ Native dialogs, updater     │                                      │
├─────────────────────────────────┴──────────────────────────────────────┤
│  crates/worldcore  (pure Rust; builds native + wasm32)                 │
│  rng · noise · sphere mesh · tectonics · history/checkpoints           │
│  isostasy · terrain · insolation · atmosphere · climate · ocean        │
│  hydrology · erosion · biomes · population · raster · vector · encode  │
└────────────────────────────────────────────────────────────────────────┘
```

`worldcore` has **no dependency on Tauri, the browser or I/O**. It takes buffers in and returns buffers out, so both hosts wrap the same deterministic core.

### 2.2 Technology decisions

| Concern | Choice | Rationale |
|---|---|---|
| Desktop shell | **Tauri v2, Windows x64 only in v1** | Small binaries and a native Rust backend: the core runs natively with real threads and large RAM, so there are no WASM memory limits. The webview is WebView2 (Chromium), so there is a single rendering engine to target. macOS and Linux are deferred. |
| Simulation core | **Rust** (`worldcore`), native on desktop and `wasm32` for web later | One codebase, and the native build is roughly 1.5–3× faster than WASM. |
| Parallelism | `rayon` with deterministic chunking | Order-preserving only, so results are identical with any thread count. The web build currently runs single-threaded (rayon falls back to the calling thread); a `wasm-bindgen-rayon` threaded build is optional future work. Both hosts share `crates/worldhost` (EngineAPI logic, tiles, exports, project store). |
| Math determinism | **`libm` crate for all transcendental functions** | `std` `f64::sin` etc. call the **platform** libm, which differs between Windows, macOS and Linux. A Clippy `disallowed_methods` lint bans them in `worldcore`. |
| GPU | WebGL2 in the webview, **for rendering only** | GPU float results vary by vendor, so authoritative simulation never runs on the GPU. |
| Map rendering | **MapLibre GL JS v5** | Provides globe and mercator projections (the equirectangular map is drawn through the latter, `docs/design/2d-maps.md`), raster-dem terrain and hillshade, collision-aware symbol labels, and vector overlays. |
| Tile delivery (desktop) | Tauri **async custom URI scheme** `world` | MapLibre fetches tiles as URLs, and Rust generates them on demand. On Windows the URL form is `http://world.localhost/...`. The engine builds URLs through `tileUrl()`, so other platforms can be added later. |
| IPC | Tauri commands (control), `tauri::ipc::Channel` (progress and preview streaming), `tauri::ipc::Response` (raw binary) | Avoids JSON-encoding large arrays. |
| UI | React 19, Zustand, Radix UI primitives, Tailwind | Mainstream and fast to iterate on. |
| Storage (desktop) | Project directory on disk, binary field chunks (memory-mapped via `memmap2`), JSON manifests | Handles multi-GB High/Ultra projects. |
| Archive / share | `.world` = ZIP (`zip` crate natively, `fflate` on web) | Portable. |
| Encoders | `png` crate (16-bit), `tiff` crate (float32 GeoTIFF), custom RAW/R16/R32 | Native and streamed. |
| File dialogs, updates | `tauri-plugin-dialog`, `tauri-plugin-fs`, `tauri-plugin-updater` | Standard. |
| Testing | `cargo test` + `proptest`, Vitest, Playwright (UI against a mocked engine), cross-platform golden-hash CI | Enforces determinism. |
| Web build (later) | Static hosting with COOP/COEP headers for SharedArrayBuffer | The same UI against `WasmEngine`. |

---

## 3. World representation

The planet is a sphere throughout. No flat-map shortcuts are taken in the simulation, which avoids seams and polar singularities.

### 3.1 Planet scale

- **Radius:** user-adjustable from **0.3 to 2.0 Earth radii** (R⊕), default **1.0 R⊕** (6,371 km).
- **Gravity:** derived by default from radius and bulk density (`g = (4/3)·π·G·ρ·R`, ρ default 5.51 g/cm³), with a manual override.
- **Scaling rules.** The engine works in physical units, so the radius changes these things automatically:

| Quantity | Scaling |
|---|---|
| Mesh cell spacing | ∝ R. Cell count is fixed per quality preset, so a bigger planet means coarser cells. Quality presets warn when spacing exceeds about 80 km. |
| Max sustainable relief | ∝ 1/g (crustal strength limit). Mountains on low-gravity worlds are taller. Simulated crust thickness is counted by load (km at the default gravity), so the same crust stands 1/g as high; a true metre of rock is `g / g_default` metres of it. Sediment, volcanic piles, erosion and deposits are true metres. |
| Isostatic and ocean-depth profiles | Use g |
| Coriolis parameter | Depends on rotation, not radius. Circulation-cell count uses the thermal Rossby number, which includes R. |
| Plate speeds | Physical (cm/yr), so smaller planets reorganize faster in angular terms |
| Default plate count | ∝ surface area, user-overridable |

### 3.2 Two-tier spatial model

**Tier A: simulation mesh (global, unstructured).**
- Points come from a **Fibonacci lattice** on the unit sphere with seeded jitter, followed by 1–2 Lloyd relaxation passes.
- The **spherical Delaunay triangulation** is computed as the 3D convex hull of the points (quickhull). Its dual is the **spherical Voronoi** diagram, and each Voronoi cell is a simulation cell.
- Adjacency is stored as CSR, with cell areas, edge lengths and tangent-plane edge normals precomputed (scaled by R).

| Preset | Cells | Spacing at 1 R⊕ | Notes |
|---|---|---|---|
| Draft | 40,962 | ~110 km | Iteration, < 10 s |
| Standard | 163,842 | ~55 km | Default |
| High | 655,362 | ~28 km | |
| Ultra | 2,621,442 | ~14 km | Desktop only, ≥ 16 GB RAM recommended |

**Tier B: raster detail (on demand, deterministic).**
- A **cube-sphere** raster (6 faces × N², with N = 1024–8192 on desktop) is baked from Tier A by barycentric interpolation plus procedural amplification (§6.4).
- Zoom levels past the baked resolution are synthesized **per tile** as a pure function `f(seed, TierA, TierB, tileId)`. Tiles have no stored state.

### 3.3 Field storage (struct of arrays)

| Field | Type | Notes |
|---|---|---|
| `pos` | f32×3 | Unit-sphere position |
| `plateId` | u16 | |
| `crustType` | u8 | Oceanic / continental / orogen / volcanic arc / rift / craton |
| `crustThickness` | f32 | km |
| `crustAge` | f32 | Myr |
| `elevation` | f32 | m relative to sea level |
| `bedrock`, `sediment` | f32 | m |
| `tempMonthly` | f32×12 | °C |
| `precipMonthly` | f32×12 | mm |
| `windMonthly` | f32×2×12 | m/s, tangent plane |
| `oceanCurrent` | f32×2 | |
| `flowTo` | u32 | |
| `discharge` | f32 | m³/s |
| `lakeId` | u32 | |
| `biome`, `koppen` | u8 | |
| `npp` | f32 | gC/m²/yr |
| `population` | f32 | people/km² |
| `regionId` / `cultureId` | u16 | |

**Memory:**
- Standard: about 45 MB in core fields.
- High: about 180 MB.
- Ultra: about 720 MB, memory-mapped from disk so it does not all sit in RAM.
- Monthly fields stay at Tier A only.

---

## 4. Determinism contract

1. **Seeds.** The user seed is hashed with SplitMix64 into a root key. Stage, branch and fork keys are derived as `hash(parentKey, label, index)`.
2. **Counter-based RNG.** Random values are pure functions `rand(key, cellId, step, channel)`, built on a PCG-style or Squirrel5-style integer hash, so results do not depend on thread scheduling.
3. **Floating point.**
   - IEEE f32/f64 basic operations only. These are deterministic on x86-64 (SSE2), aarch64 and wasm32.
   - **No platform libm.** Transcendental functions come only from the `libm` crate, enforced by Clippy `disallowed_methods`.
   - No `mul_add` and no `-C target-cpu=native` (no auto-FMA). The release profile is pinned.
   - Parallel reductions use a fixed tree order: fixed chunk sizes, never dependent on the thread count.
4. **Ordering.** No `HashMap` iteration in simulation logic (use `BTreeMap` or sorted vectors). Priority-queue ties are broken by cell id.
5. **Versioning.** Any output-changing algorithm change bumps `engineVersion`, and projects record it. A project stores no terrain (§6.3, "Saving and reopening"), so a project from another version can only be rebuilt, not shown as it was. Before opening one, from the library, a file or a recipe, the UI asks `projectVersion` / `recipeVersion` (`worldhost::version`) and, unless the versions are equal, names both and offers **Open and rebuild** or **Cancel**. It says that terrain, coastlines, rivers, lakes, climate and settlements may differ, that annotations are not moved to fit (left out for recipes, which carry none), and suggests keeping a copy (the browser build offers a download, as its library is not a folder). Nothing is written until the user saves, which replaces the project and records the running version. Chronicle renames and notes are stored per finished world under a fingerprint of its config's JSON (§6.10.1), which changes when a version adds or removes a setting. Reading a file therefore moves them to the running engine's fingerprint, whatever version the file names (a setting may be added without a new version), but only where the config as written in the file reproduces the old one exactly. Notes that fit no listed config (for example of a patched re-run that is no longer in the file) are not guessed at: they stay in the project under their old key, and the notice says for how many worlds; a project of the same version opens without the notice, and a message says it instead. Leaving the Library panel while a file is being read drops the request. A file without a version, with a damaged one (not text, over 1000 characters, or with characters outside printable ASCII), or with one that cannot be ordered, gets the same notice. For a newer version the notice advises updating the app (reloading the page in the browser build), because settings this version does not know are ignored and would be lost on saving; a newer file that cannot be read at all is refused with that advice.
6. **Verification.** CI generates reference worlds (Draft preset, about 10 seeds, including history checkpoints and a resumed branch) on **Windows x64**. The core-only tests also run on a Linux x64 runner. They are cheap, and they catch platform-libm leaks early, before macOS/Linux or wasm32 (M11) are officially supported. A 64-bit FNV-1a fingerprint per stage (`hashing.rs`; it detects drift, it is not a security hash) is compared against golden hashes, and the golden file's `# engine x.y.z` header must equal `ENGINE_VERSION`. Further tests (`tests/determinism.rs`): a 200 Myr Draft timeline, resume from a checkpoint equals a continuous run, forks are deterministic and leave the parent untouched, the pipeline gives identical output on 1 and N rayon threads, and `run_from` on a finished world equals a fresh generation for every stage.

---

## 5. Configuration model

```jsonc
{
  "engineVersion": "0.2.0",
  "seed": "aurora-7",
  "quality": "standard",                    // draft | standard | high | ultra

  "planet": {
    "radiusEarths": 1.0,                    // 0.3 – 2.0
    "densityGcm3": 5.51,
    "gravityOverride": null,                // m/s²; null = derived
    "axialTiltDeg": 23.4,
    "rotationPeriodHours": 24,
    "orbitalEccentricity": 0.0167,
    "perihelionLongitudeDeg": 283,
    "solarConstant": 1361,                  // W/m² at mean orbital distance
    "oceanFraction": 0.71                   // ocean share at the start; sets the water volume; 0 = no ocean
  },

  "atmosphere": {
    "surfacePressureBar": 1.0,              // 0.1 – 5
    "co2Ppm": 280,
    "ch4Ppb": 700,
    "o2Fraction": 0.21,                     // affects habitability & wildfire-driven biomes
    "aerosolOpticalDepth": 0.1,
    "co2Evolution": "fixed"                 // fixed | tectonic (steady-state carbon cycle, §6.2 step 9; co2Ppm = start value and Earth-like balance level)
  },

  "tectonics": {
    "continentalSeeds": [                   // user-placed; empty = procedural
      { "lat": 12.0, "lon": -40.0, "size": 1.0, "cratonAgeMyr": 2500,
        "drift": { "bearingDeg": 70, "cmPerYr": 3 } },   // drift optional; null = random
      { "lat": -35.0, "lon": 95.0, "size": 0.6, "cratonAgeMyr": 1800, "drift": null }
    ],
    "oceanicPlateCount": "auto",            // or integer; fills around continental plates
    "continentalCrustFraction": 0.35,
    "mantleHeat": 1.0,
    "hotspotCount": 8,
    "planetAgeGyr": 4.5,                    // planet age at the end of the timeline (used by secularCooling)
    "secularCooling": "off"                 // off | sluggish (Korenaga) | conventional (§6.2 step 9b)
  },

  "timeline": {
    "durationMyr": 400,
    "stepMyr": 2,
    "frameIntervalMyr": 5,                  // scrub frames (lightweight)
    "checkpointIntervalMyr": 25             // exact resumable state
  },

  "climate": { "iceAgeCycles": true, "variability": 0.5 },

  "hydrology": { "erosionStrength": 1.0, "riverThresholdM3s": 50, "lakeEvaporationFactor": 1.0 },

  "landforms": { "maxLabelled": 30, "perKindCap": null }, // map labels 10–150; optional per-kind limit (§6.8b)

  "population": {
    "detail": "medium",                     // off | low | medium | high | extreme
    "eras": true,                           // historical eras (§6.10.1)
    "chronicleDetail": "high",              // optional: low | medium | high | extreme; omitted = same as `detail` (§6.10.1)
    "spawns": "auto",                       // auto | [ { lat, lon, startKyrBP, initialSize } ]
    "simYears": 20000,
    "techMobility": 0.5
  }
}
```

**Config UX rule:** every parameter has a sensible default, a tooltip that explains its physical meaning, and a "Randomize" option. The setup UI shows a few high-level controls, and an "Advanced" drawer exposes the rest.

---

## 6. Generation pipeline

The pipeline has two phases:
- **Phase H (history):** the tectonic simulation, which produces a timeline.
- **Phase F (finish):** the per-snapshot stages that turn a single moment of that timeline into a complete world.

```
 PHASE H ─────────────────────────────────────────────────────────────
  Seed & planet ─► Mesh ─► Plate init (user seeds) ─► Tectonic sim
                                                     │ frames / checkpoints / metrics
                                                     ▼
                                       Timeline (branch tree)
                                                     │  user picks time t
 PHASE F (at time t) ─────────────────────────────────┼──────────────────
                     Isostasy & sea level ◄──────────┘
                           ▼
                     Terrain synthesis
                           ▼
              Insolation ─► Atmosphere ─► Climate (T, P, wind, jets, currents)
                           ▼
                     Hydrology & erosion  ⇄ climate (1 re-pass)
                           ▼
                     Recent epoch (ice ages, floods, desertification)
                           ▼
                     Biomes, Köppen, soils, NPP
                           ▼
                     Population (tiered), settlements, routes, regions, names
                           ▼
                     Bake: rasters, vectors, labels  ──►  Finished World
```

Phase F stages are cached by `hash(config subset, upstream hashes)`. Changing a climate parameter therefore re-runs only climate and the stages after it.

**Rerun contract.** `pipeline::run_from(stage)` on a finished world gives exactly what a fresh generation with the same config gives. Hydrology erodes and breaches the surface in place and landforms sculpts it, so the world keeps two stage-input snapshots (shared by clones, not saved): the terrain-synthesis elevation and the post-hydrology (elevation, hydrology) pair. A rerun from Climate or Hydrology restores the terrain surface (Hydrology starts at Climate, since the first climate pass feeds the first hydrology pass); a rerun from Epoch or Landforms restores the post-hydrology pair. A cancelled landforms stage restores that pair too. Hosts sanitize every config they receive (`WorldConfig::sanitized`: non-finite values fall back to defaults, unsafe ranges are clamped; valid configs are unchanged).

### 6.1 Mesh
- Fibonacci lattice → jitter → Lloyd relaxation → convex hull → Voronoi dual → CSR adjacency.
- A cube-face bucket grid serves as the spatial index for point location.

### 6.2 Plate initialization and tectonic simulation

**Initialization from user seeds**
1. **Continental plates.** Each `continentalSeeds[i]` becomes a plate seed.
   - Its continental crust is a domain-warped Worley blob centered on the seed, with area ∝ `size`. The blobs are normalized so their total matches `continentalCrustFraction`.
   - The craton core (oldest and thickest crust, low relief, stable) is placed at the center.
   - The plate grows by **weighted random flood fill** (priority = distance × noise) to about 1.5–3× the continent's area, so each continent sits inside a plate with **passive oceanic margins**.
2. **Oceanic plates.** The rest of the sphere is partitioned procedurally:
   - Seeds are placed by Poisson-disk sampling in uncovered regions (`oceanicPlateCount` or an automatic count by area), and the plates are grown by the same flood fill.
   - A few small microplates are seeded along long boundaries to make the plate map less uniform.
3. **Kinematics.** Each plate gets an Euler pole and an angular speed.
   - A user `drift` (bearing and speed at the seed point) is converted into the Euler pole that produces it.
   - Otherwise the pole is random. Oceanic-dominated plates move faster (slab pull), and speeds scale with `mantleHeat`.
4. **No seeds placed:** the whole layout is procedural, like v0.1's random mode.

**Setup-screen helpers:** click on the globe to add, move or remove seeds. Drag a seed's handle to set its size and drift arrow. Buttons: "Randomize ocean plates", "Preview plates" (instant Draft partition).

**Per step** (default Δt = 2 Myr). This is a simplified version of **Cortial et al. 2019, "Procedural Tectonic Planets"**.
1. **Advect.** Rotate each plate's crust samples about its Euler pole (Rodrigues rotation), then resample onto the fixed mesh every 10 Myr (at the first step from then on) and whenever the plates change. Each resampling rounds the motion since the last to whole cells.
2. **Classify boundaries.** For each edge between plates, take the relative velocity along the edge normal: convergent, divergent or transform.
3. **Convergent boundaries**
   - *Oceanic–continental:* subduction, producing a trench and a volcanic arc 100–300 km inland.
   - *Oceanic–oceanic:* one plate subducts along the whole boundary (at first the one with the older floor, see *Trench direction* in step 7), producing an island arc.
   - *Arc growth:* a new arc starts once 150 km of slab is down and is mature at 400 km (≈ 3 and 8 Myr at 5 cm/yr). Continental arcs add ≈ 60 km³ per km of margin per Myr at 5 cm/yr, scaling with the square root of the convergence rate above that. Slower margins fade faster, to nothing at 1.5 cm/yr: the rate is 2, 19, 44, 61 and 86 at 2, 3, 4, 5 and 10 cm/yr, so margins slower than about 3.5 cm/yr fall below Earth's 30–90. Retroarc shortening is separate (see *Trench kinematics*).
   - *Continental–continental:* **collision orogeny**. Crust thickens toward plateaus while the continents keep converging against a nominal resistance of 2.75 cm/yr per unit boundary torque: India and Tibet resist with 5–6·10¹² N/m (Copley et al. 2010), 1.8 times a ridge push of 3·10¹² N/m. Only about 70 % of the cells along a front count as convergent, so about 1.3 ridge pushes take effect. The resistance scales with `mantleHeat`, like the other forces in units of speed. After 70 Myr of contact × radius in Earth radii / `mantleHeat` (70 Myr is a modeling choice; belts are reported to collapse 50–85 Myr after collision) the plates are sutured, and angular momentum is conserved: hotter mantles close the same distance sooner, and continents on smaller planets are narrower. Shortening thickens crust with the convergence rate alone, arc magma also with `mantleHeat`. The clock runs back while the continents do not press on each other, never runs past its end, passes on when one of the plates joins a third, and does not depend on the step length. Plates that still spread along more of their boundary than they collide on do not weld.
   - *Trench kinematics* (Lallemand et al. 2008): a trench moves at half the subducting plate's trench-normal speed minus a rollback of 2.3 cm/yr for slabs 50 Myr and older (less for younger, ∝ √age). Speeds are taken across the trench, whose direction is averaged over a disc of 4 cells, so slip along a trench neither shortens nor stretches. Half of the overriding plate's departure from that motion deforms it: shortening beyond 0.5 cm/yr thickens the crust behind the arc (3–7 cells inland) by the shortening rate times the crust thickness. A column takes shortening only until it is 65 km thick, where the weight of a plateau pushes the deformation to its edge (the Altiplano is 60–70 km thick; England & Houseman 1986, Molnar & Lyon-Caen 1988, abstracts and reviews only). The rest passes to thinner crust further inland within those 7 cells, and what none of them takes is not shortened. Shortening also drives, with young (< 16 Myr) or plateau-thick slabs under fast convergence, flat slabs that silence the arc and move shortening up to 8 cells inland; extension beyond 0.5 cm/yr stretches continental and arc crust 4–6 cells behind the trench into rift crust and renews ocean floor (age 0) behind intra-oceanic arcs on as much area as opened.
4. **Divergent boundaries.** New oceanic crust (age 0) forms at mid-ocean ridges. Continental divergence produces a rift valley and, if sustained, a new ocean basin. A gap left by advection gets thinning rift crust only where a continent is torn, with continental crust of another plate next door; a rounding hole inside one plate's continent keeps its crust; anything else becomes ocean floor, so a drifting continent leaves no trail. That floor is new (age 0) only where the plates around the gap move apart (the distance between the plates' local crust centroids, within two cells, grows); along a transform or convergent boundary the gap is a cell-scale rounding hole and a neighbouring oceanic cell's crust fills it. Gap crust keeps ageing step by step until the next resample.
   - *Area regulation:* continental area is held near its initial fraction. A deficit accretes coastal cells; a surplus (arcs keep adding crust) drowns the narrowest crust first, weighted by the continental share of the two-ring neighborhood (strips, spits and relic island arcs before broad coasts; orogens and arcs only as strips). Cratons and active boundaries never drown.
5. **Rifting events.** The chance of splitting a plate grows with plate area, continental share and time since assembly. The split runs along a noise-perturbed great-circle path through weak zones such as old sutures.
   - *Subduction girdle:* each connected landmass has a girdle share (0–1): the part of its coast within 400 km of a trench (counted in mesh hops) whose outward pulls balance. Slab rollback pulls the margin in front of a trench toward it; pulls on opposite coasts cancel in the landmass's motion and stretch it instead, so a supercontinent ringed by subduction scores near 1 and one trench along one coast near 0 (Collins 2003; Yoshida 2013). Assembled supercontinents reach 0.5–0.8 within ≈ 100 Myr.
   - *Rifting clock (mantle warming):* after a 20–100 Myr incubation and a 60 Myr ramp, the rifting rate keeps growing while the continent stays whole, as the mantle under it warms: by its base rate every 100 Myr × (0.35 + 0.65 × girdle), insulation being 35 % of the warming and the girdle's return flow the rest (Coltice et al. 2007; Zhong et al. 2007; Heron & Lowman 2011). Rollback extension multiplies the rate by 1 + girdle. Plates holding part of a supercontinent (≥ 65 % of the continental crust) use its assembly time if it is older than their own clock, so rift halves stay on the warmed mantle. A continental collision restarts the clock from when the two continents first met, so continents that touched from the start (an initial supercontinent) keep theirs. Halves of a rift whose continents collide again within 50 Myr of the rift (a failed rift) get the clock they had before it.
   - *Breakup geometry:* crust on a two-armed rift's crossing within 20° of its Euler pole or the pole's antipode pivots instead of parting (the halves stay joined there and weld back), so it counts against a cut like crust that would close. Under girdle tension weak belts (orogens, arcs, rifts, thick crust) weigh up to twice as much in the cut's score, so supercontinents reopen along old sutures.
   - *One-sided overturn* (Gurnis 1988; McNamara & Zhong 2005; Zhong et al. 2007). Every trench adds the floor that sinks there (convergence × length × √slab age) to a record at its place in the mantle, which fades over 300 Myr / `mantleHeat`. While no supercontinent stands, a flow with one downwelling grows toward the side where more floor sank and away from the upwelling of the last supercontinent (weight 2 when fully warm). Under a supercontinent it dies down. Both take 100 Myr / `mantleHeat`. It runs at 5 cm/yr × `mantleHeat` × sin θ at angle θ from the downwelling. Each plate takes its torque, with continents gripped 2.5 times harder, divided by the same drag as its other forces. A supercontinent is a landmass with at least 65 % of the continental crust whose crust is also closely gathered: a clustering of at least 0.55, on a scale where one round continent scores 1, Pangaea 0.73–0.81 and today's Earth 0.52. The flow is imposed: nothing in the simulated slabs is strong enough to produce it (their one-sided part is 13 % of the total), and they only choose its direction. The speed and that limit are tuned; the two times, the weight and the 70 Myr of collision are modeling choices. The limits hold for 48 % of the time, the measure of a gathered supercontinent (`shape::gathering`) for 17 % (engine 0.16.19); plate reconstructions give 64–86 % and about 50 % for the last 410 Myr; over 1000 Myr the limits hold for 47–53 % (Merdith) or 81–82 % (Scotese). The clustering limit stays at 0.55 so that supercontinents do not come too often; the cost is that the continents are gathered for less time, and less closely, than Earth's. This replaces the gathering phase of the R19 design; its two-sided flow after assembly is not built.
   - *Dispersal flow:* the upwelling under a supercontinent warms toward 0.35 + 0.65 × girdle over 100 Myr and cools as slowly once it has dispersed, staying where the supercontinent last stood in the mantle. Every plate with continental crust (≥ 0.5 % of the sphere) moves away from it at 2 cm/yr × strength × sin θ, θ being the angle from the upwelling to the plate's continental centroid: a degree-1 cell, with rollback and the spreading upwelling pushing fragments outward and converging on the far side (Gurnis 1988; Collins 2003; Zhong et al. 2007; Murphy & Nance 2003). A plate carrying the whole landmass straddles the upwelling and is stretched instead; once it rifts its fragments keep drifting apart after they separate.
   - The cut is chosen among 24 candidates across the plate's largest continental block. Cuts that leave a strip on either side (more than 40 % of a half's cells on its coast or the rift) are rejected, crossing craton costs 4× its area, and a cut through more than 3 craton cells is refused unless the block is a supercontinent (≥ 6 % of the sphere), which tears anyway with probability 0.85. A three-armed rift whose arms cross more than 4 craton cells falls back to a single line. Other continental blocks on the plate stay whole, as does each continent in an oceanic split.
6. **Magmatism** (`tectonics::volcanism`). Each step records where magma erupts, how much and how silicic it is, on the crust parcels (advected with the plate):
   - *Arcs:* flux melting where the slab reaches ≈ 100 km depth, so the volcanic front sits 2–3 cells (≈ 150–350 km) behind the trench. Output ≈ 14 m/Myr cell mean at 5 cm/yr, scaled by convergence rate; slow margins barely erupt and a flat slab silences the arc. Silicic share 0.4–0.85 on continental crust (rising with crust thickness: ignimbrite flare-ups on thick crust), 0.12 for intra-oceanic arcs.
   - *Mantle plumes* (`volcanism::plumes`, a pure function of the mantle seed, the initial hotspot list and mantle heat, independent of the time step): plumes drift slowly in the mantle frame (0.2–1.5 cm/yr), so moving plates carry age-progressive tracks away from them. The `hotspot_count` plumes of the initial state are mid-life when the history starts and die off through it. New plumes are born by a Poisson process keyed by birth index, on average one per ≈ 18 Myr × (1 / mantle heat) (with secular cooling on, mantle heat × the vigour at the birth time; thinned from candidates, so a hotter mantle adds births without moving the others; Bryan & Ernst 2008: one large igneous province per ≈ 13–20 Myr), 70 % of them on generation-zone rings ≈ 28° from the centres of two antipodal lower-mantle provinces (Burke et al. 2008; Torsvik et al. 2010) and 30 % anywhere. A plume lives 70–350 Myr (log-uniform; hotspot tracks last ≈ 50–150 Myr and more), has a buoyancy strength of 0.2–4 (log-uniform, the ≈ 20× spread of Sleep 1990), ramps up over 5 Myr, pulses (two bumps of 0.5–2× over 5–15 Myr) and wanes over the last 40 % of its life, so steady state holds ≈ 7–14 active plumes. Each new plume arrives with a **plume head** that floods a disc of ≈ 1000 km × strength^0.375 radius with basalt for ≈ 4 Myr (axial rate 520 m/Myr × strength^0.75, volume ≈ 2 × 10⁵ – 2 × 10⁷ km³): continental traps, or an oceanic plateau where the head also thickens oceanic crust (up to ≈ 32 km); the head records a *Large igneous province* event. Plume tails (≈ 160 km melting radius, flux = strength × envelope × √mantle heat) erupt up to ≈ 800 m/Myr at the axis on oceanic lithosphere (≈ 0.01–0.03 km³/yr, with underplating to ≈ 10 km crust and a ≈ 30 km igneous root in the cell right above the plume, carried off with the plate) but only ≈ 12–25 % of that, and rhyolitic (silicic share 0.2–0.85 by crust thickness), through thick continental lithosphere. Only active plumes (envelope > 0.05) swell the surface.
   - *Continental rifts:* ≈ 8 m/Myr of bimodal volcanism on rift crust. Mid-ocean ridges make all oceanic crust and are not tracked as piles.
   - Per parcel: volcanic pile thickness (m) and its silicic part, recent eruption rate (≈ 4 Myr memory) and its silicic share, time since the last eruption, and the source that built most of the pile. Piles above ≈ 7 km (cell mean) spill onto the flanks. Eruption at ≥ 5 m/Myr over a step (10 m in a 2 Myr step) counts as activity, and so does a flank buried at that rate by lava and debris shed off an erupting edifice: its eruption clock restarts with the edifice's.
   - *Surface effect:* the pile is a load the surface stands on, minus its flexural deflection (85 % of the pile smoothed over a few hundred km): a narrow edifice stands nearly its full height in a moat; a broad plateau is compensated Airy-like. Erosion strips sediment, then the pile, then crust; basaltic piles erode slower (0.42) than tuff (≈ 0.85). Islands are bevelled by waves and subside with the ageing ocean floor (guyots). On continental crust an extinct pile (≥ 10 Myr) is absorbed into the crust column over ≈ 60 Myr (buried, intruded, its load relaxed to isostasy), so old plume tracks and traps become thickened crust rather than standing loads (an arc pile is already counted in the arc crust growth of step 3, so it relaxes without adding thickness again).
   - Exposed on `Geology` as `volcanic_m`, `volcanic_silicic`, `magma_flux`, `magma_silicic`, `eruption_age_myr`, `volcanic_source` (rock class: `Geology::volcanic_rock`).
7. **Plate driving forces and crust aging.** Each plate relaxes (≈ 8 Myr) toward the rotation its boundary forces give, divided by a drag that grows with area, continental area and trench length (the basal drag of a 400 km strip per unit trench length: plate bending and the slab's coupling to the upper mantle; Conrad & Hager 1999), plus a slowly wandering mantle drive, the dispersal flow above and the decaying boosts of rifting and new plates.
   - *Slab pull* dominates (Forsyth & Uyeda 1975). It acts along subducting boundaries, weighted by √(age / 80 Myr), saturating at 80 Myr: slab negative buoyancy grows with lithosphere thickness ∝ √age (Parsons & Sclater 1977), so a slab at the ridge pulls nothing. A new slab pulls in proportion to the length subducted since its trench started, up to 760 km (660 km depth); trenches active at the start pull fully, plates split off keep their parent's slabs, and a trench idle for 10 Myr loses its slab. Ridge push (a body force over the cooling lithosphere, growing with floor age up to 80 Myr), continental collision resistance and trench suction (only where the slab rolls back, Lallemand et al. 2008; a shortening margin pushes back on its plate) are smaller terms. The slab gain is 5.5 cm/yr × `mantleHeat` per unit boundary torque.
   - *Subduction initiation* (Stern 2004; Hall et al. 2003; Crameri et al. 2020). Ocean floor older than 100 Myr founders at weak zones: on a plate boundary or fracture zone where it meets floor at least 30 Myr younger, or next to its own plate's continent (a passive margin). Trenches start at 0.072 per Myr per 1000 km of boundary carrying floor 100 Myr past the threshold, × `mantleHeat`, with the cube of the excess age; sites inside a plate count 1/50 of that, since most starts of the last 100 Myr lay near existing subduction zones. The rate is calibrated, not sourced. A cell founders beneath its weakest neighbor: one across a plate boundary first, then the youngest floor, then its own plate's continent. Starts follow one another at random intervals within a step, each pair of plates at most once per step, so their number does not depend on the step length. A boundary whose trench already sinks that way is not a site, but one whose trench sinks the other way is: the start then reverses that trench along the whole ocean–ocean boundary, unless that trench itself started less than 10 Myr ago. Nearly all starts on plate boundaries are such reversals, so new trenches form almost only inside plates. On a plate boundary no plate is split. Inside a plate, the plate splits along the trench line, square to the weak zone's dip direction, and everything behind it becomes the sinking plate; each continent stays whole on the side that holds most of it, so a continent behind the trench is pulled along. A plate splits only where at least 0.4 % of the globe of floor older than 150 Myr would sink (calibrated). A push of 1.5 cm/yr starts the convergence and fades as the slab takes over.
   - *Trench direction.* Between two plates ocean floor sinks one way along the whole boundary: the way of the trench that started last, or of the older floor along most of the boundary where none has. Continental margins always override, so one boundary can hold trenches of both directions if one of them is confined to a continental margin (New Zealand). A continent on the sinking plate that reaches an ocean trench blocks it for 4 Myr (slabs break off or reverse 2.5–4.5 Myr after a collision on average, Gün et al. 2024, abstract only): nothing sinks there, the crust thickens and the plates resist as in a collision. Then the floor in front sinks beneath the continent, and the whole trench turns if continents hold more than half of it. Old floor turns a running trench only if the plate that would sink is on average the older one along the boundary. Where the floors of the two plates overlap, the plate that sinks is consumed, whatever the ages. When plates merge and leave floor sinking both ways along one boundary, the longer slab's direction stays. When another plate takes over the overriding side of a trench, the slab stays down.
   - *Severed plates.* When a plate has been cut into separate pieces, the largest keeps the plate, pieces of at least 1 % of the sphere become plates of their own (Nazca from Farallon) and smaller ones join the neighbor they share most boundary with. Checked with each resampling.
   - *Speed limits* (Zahirovic et al. 2015): each plate's RMS surface speed, |ω| · R · rms sin θ over its area (θ from its Euler pole, rms sin θ floored at 0.3), is capped at `mantleHeat` × 20 cm/yr for oceanic plates, falling smoothly to × 10 cm/yr above half continental (continental fraction 0.25 → 0.5), and × 0.8 more for plates more than a quarter craton. Every plate also keeps the earlier outer bound of `mantleHeat` × 11 cm/yr equatorial (angular) speed, so the RMS cap tightens continental plates but never loosens oceanic ones. The floor is 0.3 cm/yr.
   - *Aging:* oceanic crust ages one step per step. There is no fixed age limit: where two oceanic plates converge one side subducts (step 3), and new trenches start where floor older than 100 Myr meets a weak zone (*Subduction initiation* above), so the maximum and mean seafloor age emerge from plate speeds and ridge production. The initial ocean floor follows Earth's triangular age–area distribution dA/dt ∝ 1 − t/180 Myr (Parsons 1982; mean 60 Myr), laid out by ranking a smooth noise field so ages stay spatially coherent.
   - *Diagnostics:* the scorecard's Plate kinematics group (`docs/scorecard.md`) measures the mean and 99th-percentile seafloor age, the triangle fit, ridge production and plate RMS speeds over the history.
8. **Surface evolution** (every step, on the Draft mesh). Each parcel carries a surface height, a sediment thickness, an exhumation depth and recent uplift, all advected with its plate.
   - *Uplift:* Airy isostasy of the crust (§6.4), flexural foreland moats beside heavy ranges, and dynamic topography from about 20 slowly drifting mantle swells (up to ≈ 1.6 km, waxing and waning over 150–400 Myr) and sags (to ≈ −0.8 km), plus hotspot swells, plus **thermal blanketing**: mantle under deep, long-stationary continental interiors warms (≈ 70 Myr) and domes them broadly (insulation grows with distance from the sea up to ≈ 1600 km; the swell is convex in it, up to ≈ 800 m over supercontinent cores, the African superswell). Fast-moving continents leave their swell behind.
   - *Erosion:* implicit stream power (`n = 2`, closed-form per receiver) on a priority-flood drainage graph, with latitude- and distance-from-coast wetness and per-parcel erodibility (soft sediment to hard basement). Hillslope diffusion smooths short scales. Where one pass would move more than the whole difference to the neighbours (small planets with long steps) it is split into several. Erodibility (K = 7.25 /Myr in E = K·k·√A·S²) and diffusivity (κ ≈ 75 m²/yr) are physical constants converted with the mesh spacing, so they do not depend on planet radius. Eroded rock thins the crust, continental and oceanic (rivers and waves leave 1 km), so ranges rebound and wear down over 100+ Myr instead of vanishing; inland, eroded crust is not regrown. Continental cover deeper than 1 km compacts into crust of the same mass (ρ ≈ 2500 kg/m³, e-folding 150 Myr) and then lifts the surface like rock; the strata column loses its oldest units first.
   - *Sediment routing:* load fills closed basins to their spill level, a share settles on low-gradient plains but only up to the river's graded profile (≈ 0.2 m/km above its outlet), and the rest bypasses to the sea: it fills the inner shelf to wave base (80 m below sea level), progrades the shelf seaward at the shelf break (130 m), for up to 16 cells. What still finds no room runs on downhill (`tectonics/seabed.rs`), as turbidity currents carry sediment down the slope to fans and abyssal plains (flatter than 1:1000 because it ponds there): it fills each low of the sea floor to one level, spills over the lowest sill into the next and joins lows whose levels meet (Fill–Spill–Merge, Barnes et al. 2021, Earth Surf. Dynam. 9:105). A sea too small for its load silts up to a coastal plain, one graded slope over one cell above sea level (≈ 22 m on the Draft mesh), and the rest goes over the lowest ground around it to the next sea; only when the whole planet has no lower ground left does it level the lowest land. Mass is conserved throughout. Sediment loads the crust (isostatic subsidence): each metre lifts the surface 0.30 m on continental crust and 0.44 m on (submarine) oceanic crust. Oceanic floor also receives **pelagic rain**: red clay ≈ 1 m/Myr everywhere plus carbonate ooze ≈ 9 m/Myr above the carbonate compensation depth (blended over 4.2–4.8 km), recorded as shale and carbonate, so 150 Myr floor carries ≈ 400 m of sediment.
   - *Wave planation:* the sea bevels coastal land toward sea level, cutting about 8 %/Myr of its height on soft cover and ≈ 5× slower on hard basement; the debris builds the adjacent shelf. Coasts retreat into low coastal plains (target: land within 100 km of the coast averages ≈ 250–350 m, while 300–700 km inland stays near 1 km), and only actively uplifted belts keep high coasts.
   - *Crust evolution feeding the surface:* passive margins thin toward shelves and the stable crust thickens gently over ≈ 1500 km inland, so interiors stand higher than coasts. Only the 2-cell margin strip relaxes to this profile in both directions; further inland, stable crust thicker than the profile thins toward it (≈ 18 Myr within 5 cells of the coast, 250 Myr inland) and thinner crust stays as erosion left it. Relic volcanic arcs relax toward cratonic thickness (e-folding ≈ 45 Myr) and become ordinary continental crust. Continental collisions propagate thickening up to 8 cells (≈ 900 km on the Draft mesh) into the upper plate along noise-weighted weak zones (Tian Shan-style intracontinental ranges). Cratons are strong: they take a tenth of what a mobile belt takes of this distal shortening (and of flat-slab and retroarc shortening), about a third of the average for ordinary continental crust, whose noise-patchy share is zero on more than half of its cells. Neither distal shortening nor the distal reach of a collision turns craton into orogen; an arc or a suture at a craton's margin, or collision overlap, still reworks it, so cratons outlast the belts around them and keep steering rifts, though arcs and sutures still consume them at their margins. **Cratonization:** ordinary continental crust at least 30 km thick that has had no tectonothermal event for 1400 Myr becomes craton. An event is any time the cell is not continental or craton crust at the start or end of a step, lies on a plate boundary or within the convergent zone that interact acts on, or erupts; the quiet time is carried with the crust, starts at zero when the history starts and restarts at zero after an event. 1400 Myr is a modeling choice consistent with the trend of thicker lithosphere under provinces with older last tectonothermal events (Artemieva 2006; Pearson et al. 2021); that trend compares provinces of different ages and is not a growth curve. Oceanic crust that an intra-oceanic arc on the overriding plate thickens past 14 km becomes island-arc (continental) crust anywhere in the arc. Continental crust thinner than 18 km breaks up into ocean floor if it is a rift or lies below the sea; land that erosion has thinned stays continental. Island-arc crust breaks up only below 14 km, until it relaxes into ordinary continental crust. Thick oceanic crust on the overriding plate that the arc did not build (an oceanic plateau or hotspot ridge) joins the arc only in the forearc, within one cell of the convergent boundary; farther behind the trench it stays oceanic. A plateau on the downgoing plate is subducted whole with its slab: the model has no docking of plateaus or terranes onto the overriding plate (Wrangellia, the Caribbean plateau, Ontong Java at the Solomon arc), which is a research item. Andean arcs peak 2–3 cells (≈ 200–350 km) inland behind a low forearc (no magmatic thickening at the trench-side cell, little in the next) and need fast convergence to build great ranges. **Flat slabs:** where buoyant ocean floor (younger than ≈ 16 Myr, fully flat at 4 Myr, or carrying an oceanic plateau or hotspot track: plume crust thicker than ≈ 9 km) subducts fast under a continent that is driven toward the trench over the mantle (full strength at 2 cm/yr), the arc shuts down and shortening steps 3–8 cells inland (Laramide Rockies, Sierras Pampeanas), building interior ranges and plateaus; about a tenth of ocean–continent margins are flat at any time. **Retroarc shortening:** behind a normal (steep-slab) arc, an overriding plate advancing on the trench (full strength at 3 cm/yr) thickens its crust 3–7 cells inland, peaking 5 cells (≈ 550 km) from the trench (Andean fold-thrust belts, Altiplano); a retreating overriding plate builds none. **Crust loss:** subduction erosion removes forearc crust above the margin profile on the trench cell and the next one inland (≈ 30 km³ per km of trench per Myr at 5 cm/yr, scaling with convergence up to twice that), and arc and orogen crust below 52 km founders as eclogite with an e-folding time of 65 Myr; together ≈ 2 km³/yr over long runs. Crust is capped at 80 km (doubled crust under the greatest collisional plateaus). Above 65 km the hot lower crust flows out sideways (gravitational collapse, e-folding ≈ 20 Myr) even during convergence, so plateaus stall near 70 km; orogens and arcs with no convergence within 8 cells relax toward the margin profile over ≈ 70 Myr (the 250 Myr lower-crust flow applies while convergence goes on). In active belts half of the collapse and lower-crust flow moves into thinner continental neighbours of the same plate, in proportion to the thickness step, so plateaus widen; the other half leaves the column.
   - *Eustasy:* sea level holds the ocean's water volume. The volume is fixed at the start as the water that fills the starting basins to `oceanFraction` (the starting ocean floor is in steady state, Parsons' triangular age–area distribution up to 180 Myr, so the basins neither shoal nor deepen as the history begins). From then on young ridges, sediment fill and continental collisions move sea level as they reshape the basins (Hays & Pitman 1973; Müller et al. 2008), so the ocean fraction drifts with the tectonics: on 28 seeds at 2000 Myr land covers 17–29 % (mean 24 %, against 29 % in the setting) and the eustatic swings span ≈ 110–460 m (Phanerozoic ≈ 250–350 m).
   - *Stratigraphy* (`tectonics::strata`): each parcel's cover is a stack of up to 6 lithological units recorded from the environment of each deposit. Humid land and sea mud → shale; warm, dry land → loose sand, cemented into **sandstone** once buried under ≈ 500 m; warm, dry closed basins → evaporite. **Carbonate** grows in place on warm (≲ 30° latitude), shallow continental seas away from river mud (≈ 30 m/Myr, up to 15 m below sea level). **Flood basalt** is the basaltic eruption of continental plume tracks, plume heads and rifts (step 6, `volcanism`), up to 1.5 km per unit; silicic centres and anything beyond that build the volcanic pile instead. Exposed carbonate **dissolves** (≈ 45 m/Myr × the precipitation proxy × warmth; removed in solution, not as sediment) and records how long it has been exposed. Erosion strips the stack from the top; the top ≈ 120 m set the cover's erodibility (shale, sand, evaporite 1; sandstone 0.45; limestone 0.4; basalt 0.35), so resistant caps over weak strata erode differentially. At history end `Geology` carries the top unit (`lith_top`, `lith_top_m`), the weak strata beneath it (`weak_below_m`) and the carbonate's exposure time (`karst_myr`).
   - The result (`relief_m`, `sediment_m`, `erodibility`, `uplift_recent_m`, `exhumation_m`) drives the broad terrain form in synthesis (§6.4) and the landform classifiers, so Phase F only adds the finished-map detail.
9. **Optional carbon cycle** (`co2Evolution: tectonic`, `tectonics::carbon`). The ocean–atmosphere carbon reservoir turns over in ~10⁵ yr, far faster than a step, so CO₂ is solved as a **steady state** every 10 Myr (held in between, so checkpoints resume exactly): the CO₂ at which the weathering sink balances the net carbon input. Bisection on ln CO₂ (30 iterations) within 100–10 000 ppm.
   - *Outgassing*, relative to a present-Earth-like history state (each reference is the mean over default 600 Myr histories of the seeds terraforge, alpha, kepler and beta, sampled every 10 Myr after 50 Myr; recalibrated on engine 0.14.1, which puts the default history's median CO₂ at ≈ 290 ppm for `co2Ppm` 280): ridge production (ocean floor younger than 20 Myr per Myr; share 0.30), arc magma flux (0.35), plume and flood-basalt flux (0.10; LIP pulses), continental-rift magmatism (0.10) and metamorphic decarbonation in rising collisional orogens (0.15). Each source is capped at 8× its reference. Mantle sources scale with the secular melt factor (step 9b).
   - *Organic carbon burial* takes ≈ 20 % of the input, scaled by (mean land denudation / reference)^0.4 within 0.5–1.75× (sediment delivery buries more organic carbon).
   - *Silicate weathering* per land cell (Maher & Chamberlain 2014): solute flux `q·Ceq·x/(1+x)` with Damköhler number `x = e²·Dw/q`, so it is runoff-limited where water is scarce and supply-limited where fresh rock is scarce. `Dw` rises log-linearly from 0.001 m/yr at ≤ 1 m/Myr denudation to 0.3 m/yr at ≥ 1 mm/yr (denudation = recent uplift rate + 0.02 × elevation per Myr; West 2012) and with temperature (Arrhenius, E = 63 kJ/mol, T₀ = 15 °C). Runoff `q = P²/(P + 1500 mm)` from the cheap annual climate (`climate::quick`) on the history surface, ×(1 + 0.045 ΔT)^0.65 (GEOCARB III). `Ceq ∝ (CO₂/280)^0.3` × a plant factor (Michaelis–Menten above the ≈ 100 ppm C3 compensation point: CO₂-starved plants weather little, a soft icehouse floor; Pagani et al. 2009) × lithology (basaltic piles and flood basalt 2.5, andesite 1.6, carbonate/evaporite cover 0.3, else 1). Ground colder than −12 °C does not weather (full rate above 2 °C). Within the solve each cell warms 3 K per CO₂ doubling.
   - *Seafloor weathering*: 10 % of the present sink, ∝ ridge production × (CO₂/280)^0.25.
   - *Reference level*: `co2Ppm` is the start value and the level a present-Earth-like state balances at (outgassing is scaled by the reference cell's sink at `co2Ppm`), so a 1000 ppm preset stays a greenhouse world while its plates move it.
   - The global mean temperature of each solve (quick climate + 3 K per doubling) is the timeline's *Temperature* metric; the finished world's climate uses the CO₂ reached at that time (`Geology::co2_ppm`, `World::co2_ppm`). Cost: one solve (quick climate + bisection, ≈ 0.1 s on the Draft mesh) per 10 Myr, ≈ 6 s per 600 Myr; none when CO₂ is fixed.
   - Default worlds swing between ≈ 150 and 750 ppm (≈ 9–18 °C global) over 600 Myr: icehouses follow orogenies and large, warm, wet land; greenhouse spells follow fast spreading and plume heads.

   **9b. Planet age and secular cooling** (`tectonics.secularCooling`, `tectonics.planetAgeGyr`, `tectonics::secular`; off by default). The planet's age at time t is `planetAgeGyr − (durationMyr − t)/1000`. Mantle potential temperature: 1600 °C up to 1.5 Gyr, 1550 °C at 2.0 Gyr, 1350 °C at 4.5 Gyr, then −80 K/Gyr (Herzberg, Condie & Korenaga 2010). It scales `mantleHeat` each step (plate speeds, rifting, arc and plume output): *sluggish* (Korenaga 2006) ×(0.5 + 0.5·smoothstep(2.0, 4.5, age)), slower plates under a hot young mantle; *conventional* ×clamp(((Tp − 1000)/350)², 0.5, 3), faster ones. Mantle melt for CO₂ degassing scales ×clamp((Tp − 1100)/250, 0.3, 2.5). A pure function of time, so checkpoints stay exact.

10. **History capture** (see §6.3).

**Fallback "Quick tectonics":** a static partition, boundary stress and distance-to-boundary elevation profiles. It still honors the user seeds but produces no history, only a single frame.

### 6.3 History, replay and branching

**Recorded data**

| Record | Interval | Contents | Size (Standard) |
|---|---|---|---|
| **Frame** | `frameIntervalMyr` (5) | `plateId` u16, `crustType` u8, `elevation` f16 (from fast isostasy), `crustAge` f16, plate kinematics, CO₂ | ~1.3 MB/frame, compressed |
| **Checkpoint** | `checkpointIntervalMyr` (25) | Full exact simulation state: crust sample arrays, plate kinematics, step index, carbon state (without the event log, which is rebuilt from the branch head's events; beyond 64 checkpoints the older part is thinned to every other one, keeping the newest 16) | ~15 MB, compressed |
| **Metrics** | every frame | Land fraction, continent count, largest-landmass share, total orogen length, mean plate speed, CO₂, est. global mean T | bytes |

**Timeline UI**
- A horizontal time axis with a scrubber. The globe shows the frame under the cursor (plates, boundaries, coarse elevation, crust age).
- Metric sparklines sit under the axis.
- **Auto markers** flag notable moments:
  - "Supercontinent": largest-landmass share > 0.75.
  - "Max dispersal": the continent count peaks.
  - "Snowball risk": estimated global T < −5 °C.
  - "Rift event" and "Collision event".
  - "Subduction begins": a new trench at a passive margin. Starts beneath ocean floor are recorded in the history but not flagged, since there are too many.
- This replaces goal steering: to get a "Pangea" world, the user jumps to a Supercontinent marker.
- Branches are shown as a simple graph, like git history.

**Actions at a chosen time t**
1. **Finish world here.** Runs Phase F on the state at t and produces a **Finished World** attached to that point (several finished worlds per timeline are allowed).
2. **Continue.** Extends the current branch by N Myr with the same parameters. This is deterministic: identical to having chosen a longer duration at the start.
3. **Fork.** Starts a new branch from t with changed parameters, such as mantle heat, CO₂, a forced rift between two clicked points, or an added hotspot. The branch key is `hash(parentBranchKey, t, forkIndex)`.
4. **Export frame.** Exports plate map, crust age, coarse elevation and plate-boundary vectors directly from the frame, without finishing the world.

**Untrusted files.** Project files and `TF1.` recipes are validated before anything is simulated (`worldhost::validate`): ≤ 64 MB; branch ids `0…n` in order with branch 0 the only root, parents before children, forks within the parent's saved span, finite times with ends ≤ 20 000 Myr; every config within generous numeric bounds (e.g. ≤ 512 oceanic plates, step ≥ 0.1 Myr); finished worlds on existing branches within their span; annotations a GeoJSON FeatureCollection ≤ 16 MB; chronicle edits of ≤ 65 536 worlds. Invalid files are rejected with a message; valid files load exactly as before (a file from another engine version after a notice, §4.5). Configs from the UI get the same check. Opening a project replays its main branch as a job: `openProject`/`projectFromRecipe` report `replay` progress and can be cancelled (the half-opened project is closed). Replays inside `finishWorld`/`runHistory` report `replay` and honour the job's cancel flag too. Project saves are atomic (temp file, fsync, rename).

**Exact resume at any frame.** Resuming at a time that is not a checkpoint loads the nearest earlier checkpoint and re-simulates forward to t. That is at most 12 steps, which takes seconds, and the result is bit-identical by the determinism contract.

**Project data model**

```
Project
 ├─ config (base)
 ├─ Branch "main"  (key, parent: null, forkTime: 0, paramsPatch: {})
 │    ├─ frames[], checkpoints[], metrics[]
 │    └─ FinishedWorld @ t=400 Myr (Phase F outputs, user labels)
 └─ Branch "hot-mantle" (parent: main, forkTime: 250, paramsPatch: {mantleHeat: 1.4})
      ├─ frames[], checkpoints[], metrics[]
      └─ FinishedWorld @ t=320 Myr
```

**Saving and reopening.** A `.terracana` file stores the recipe only: base config, branch operations (`id, name, parent, forkMyr, config, endMyr`), finished-world references (`branch, timeMyr`, plus `config` when it differs from the branch's, e.g. after a re-run with a patched config), annotations and a thumbnail. Everything else is reproducible from `(engineVersion, config, seed, branch, time)`, so reopening is lazy:
- **Lazy replay.** Opening registers the project without simulating. The main branch replays during the open (the UI shows it first); every other branch replays on first access (timeline, frame, finish, continue, fork, export). Replaying branch *k* creates the saved forks in id order up to *k* (so fork keys and ids match the original), runs each parent only up to the fork time, then runs *k* to its saved end in 25 Myr chunks (other branches stay readable meanwhile). The project info lists every saved branch with its saved end before it is replayed, and saving an untouched reopened project writes back the same branch operations and thumbnail.
- **Finished worlds** reappear in the timeline and library as *pending* (`BranchInfo.worlds[].pending`, hollow pins) under ids reserved on open. Opening one re-finishes it (`finishWorld(project, branch, timeMyr, null)`, with the stored config) under that same id; the result is bit-identical to the saved world (`worldhost::api` test `reopen_restores_finished_worlds`). Pending worlds are kept when the project is saved again.

### 6.4 Isostasy, sea level, terrain synthesis
- **Airy isostasy:** continental elevation comes from crust thickness and densities, scaled by g.
- **Ocean depth:** the GDH1 plate model (Stein & Stein 1992): `d(t) = 2600 + 365·√t` m below the ridge datum for t < 20 Myr, `5651 − 2473·e^(−0.0278·t)` m after, so old floor flattens near 5.65 km instead of deepening forever. Sediment lifts the floor by 0.44 m per m on oceanic crust (water-loaded) and 0.30 m per m on continental crust. Phase F trenches are ≈ 60 km wide troughs.
- **Shelves:** passive-margin shelves with slope breaks.
- **Sea level:** with a simulated history, the detailed surface keeps the ocean area the history ended with (binary-searched on the area-weighted hypsometric curve), and the erosion that finishes the world then moves the level so that the sea keeps its water; without one, it hits `oceanFraction`.
- **Broad form from the history:** when the history ran, the large-scale land surface is the simulated surface (`relief_m`, §6.2 step 8), upsampled, rather than a fresh isostasy evaluation. Low, flat ground near sea level is smoothed (≈ 150 km) into coastal plains, and coast noise scales with local slope so flooded flats do not fray into islands. The noise below adds only texture on that form.
- **Feature-aware detail.** All noise is **3D**, evaluated on unit-sphere positions: OpenSimplex2, Worley/Voronoi, fBm, ridged multifractal, domain warp.

| Context | Noise treatment |
|---|---|
| Young orogens | **Anisotropic ridged multifractal**, with ridges perpendicular to the convergence vector and amplitude ∝ uplift. Capped by the gravity-scaled relief limit. |
| Old orogens | Low-amplitude, smoothed ridges |
| Volcanic piles (§6.2 step 6) | Worley-F1 stratovolcano cones on silicic and intermediate piles, broad shields and seamounts on basaltic ones; sharp while active, worn down over ≈ 25 Myr after the last eruption |
| Rifts | Graben profile + en-echelon fault blocks |
| Plateaus / mesas | Stepped terracing + domain warp where the history left a resistant cap over weak strata |
| Abyssal plains / ridges | Low fBm + ridge-parallel abyssal hills |
| Cratons | Very low relief, glacially scoured lake fields where glaciated |

### 6.5 Insolation and solar geometry
- Orbit: Kepler's equation gives the solar longitude λ.
- Declination: `sin δ = sin ε · sin λ`.
- Distance factor: `(ā/r)²`.
- Daily-mean top-of-atmosphere insolation:
  `Q = (S₀/π)(ā/r)²[h₀ sinφ sinδ + cosφ cosδ sin h₀]`, with `cos h₀ = −tanφ tanδ` (clamped for polar day and night).
- Per-cell solar elevation and azimuth at any date and time. These drive explorer hillshade and the day/night terminator.

### 6.6 Atmosphere and climate

**Atmosphere → radiative parameters**
- **Greenhouse forcing:**
  - CO₂: `ΔF_CO2 = 5.35·ln(C/280)` W/m².
  - CH₄: the standard square-root approximation.
  - Pressure broadening adds forcing ∝ ln(p).
  - Together these shift the outgoing longwave term in the energy balance model (EBM): `OLR = A − ΔF + B·T`.
- **Heat transport:** meridional diffusion `D ∝ p` (a thicker atmosphere means smaller equator–pole contrast).
- **Lapse rate:** derived from g and the heat capacity (moist-adjusted), about 6.5 K/km for Earth defaults.
- **Aerosols** raise planetary albedo.
- **O₂** does not affect the radiation. It feeds wildfire frequency (a biome modifier) and the habitability term for population.

**Climate model.** Layered and interpretable, not a GCM.
1. **2D Budyko–Sellers EBM:** `C·∂T/∂t = Q(1 − α) − OLR + ∇·(D∇T)`.
   - **Two surface tiles per coarse cell**, land and ocean, each with its own heat capacity (land 5 MJ m⁻² K⁻¹, a seasonal ocean mixed layer, sea ice) and albedo. They share the cell's horizontal transport and exchange heat through the boundary layer (12 W m⁻² K⁻¹). A cell without land (or sea) keeps a virtual tile of the other kind, so land and sea temperatures interpolate cleanly across coasts. Mixing both into one cell temperature gave coastal land the ocean's thermal inertia and delayed the land seasons (and the monsoon rains) by about a month.
   - **Seasonal mixed layer** (Kraus–Turner bulk layer; de Boyer Montégut et al. 2004). Depth 40 m in the tropics; outside them 20 m in summer (50 m poleward of 55° in a hemisphere with a circumpolar channel) and 200 m in winter at 40–60°, plus up to 250 m of convection where the ocean heat transport heats the sea (≥ 60 W/m²), shallow again (40 m) in halocline-capped polar seas. Below the layer a subsurface reservoir reaches down to the winter depth: in spring the shoaling layer leaves its water there, in autumn the deepening layer entrains it back (heat conserved; winter-to-winter reemergence, Alexander & Deser 1995). Seasonal sea ice adds the latent heat of 1.5 m of ice as an apparent heat capacity over its −1 to −9 °C range, so marginal seas freeze and thaw slowly.
   - Each monthly step eliminates the two tiles per cell and solves a symmetric system for the cell mean (conjugate gradients). Steps are time-centred (θ = 0.55); backward Euler would lag the fast land response by half a step.
   - **Maritime advection:** a land tile also exchanges heat (up to 20 W m⁻² K⁻¹, scaled by wind speed) with the sea surface upwind along the monthly steering wind, sampled 200–2000 km back. Western coasts in the westerlies get mild winters; eastern coasts stay continental.
   - **Cold-air outbreaks:** the ocean tile exchanges heat with the upwind land air (10 W m⁻² K⁻¹ when the air is colder, 30 % of that when it is warmer and stable), so winter continents cool their downwind seas.
   - Albedo responds to ice, desert, forest and ocean. Forest canopy masks lying snow (snow-covered forest albedo 0.35 rather than 0.62), so boreal springs are not held back by bright snow. Ice sheets keep albedo 0.7 year round.
   - The coarse EBM still diffuses away part of the land–sea contrast, so the land tile's seasonal anomaly is amplified a little with distance from the sea (annual mean unchanged). The circulation (thermal lows, ITCZ) sees a stronger amplification, and the land heating leads the land temperature by half a month (`T + τ·dT/dt`, the column heating that drives the flow). Summer continents pull the rain belt and monsoon inland (ITCZ to ≈ 15–20° over large tropical continents) on time: rains peak in Jul–Aug north and Jan–Feb south.
   - **Surface temperature** = sea-level temperature − lapse rate × surface height, plus plateau heating (2 K per km of broad, coarse-scale elevation: wide plateaus are warmer than the free air at their height) where ice free. Over ice sheets the surface inversion cools the polar night by up to 8 K.
   - **Surface energy partition (Bowen ratio):** dry soils turn absorbed sunlight into sensible heat. Monthly soil dryness (recent precipitation against a Thornthwaite-like PET) warms ice-free land by 9.5 K × (dryness − 0.2), scaled by the surface insolation (hot deserts, slightly cooler wet regions). The circulation does not see this term, because a desert heat low would pull the ITCZ into the desert.
   - **High-plateau winter dome:** on high ice-free land (500–3500 m) cold-season anomalies are damped by up to 35 %, because the surface sits above the shallow winter inversion that the coarse EBM spreads over the continent.
   - Integrate in monthly steps until the seasonal cycle converges.
   - **Ice sheets** (`climate/icesheet.rs`) are bistable, so their extent comes from the glacial maximum and the sheet's own mass balance. Start from the glacial extent (with ice-age cycles: land connected to an accumulation area with LGM summers below 10 °C; otherwise bare-ground accumulation areas). Thickness follows a Nye plastic profile `H = √(2·h₀·d)` from the margin distance `d` (τ = 100 kPa, ≤ 4 km); the surface rises by 0.7·H (isostasy). Surface mass balance is snowfall minus positive-degree-day melt (7 mm w.e. K⁻¹ day⁻¹, 4 K spread) at the ice-surface temperature (lapse rate plus the sunlight the ice reflects). The albedo cooling is scaled by `1 − exp(−R/400 km)` with the sheet radius `R = H_max²/(2·h₀)`: a small cap sits in air from the bare land around it, a large sheet makes its own katabatic cold air. Snowfall falls by 7 % per kelvin of lapse-rate cooling of the raised surface (Clausius–Clapeyron; Frieler et al. 2015). A sheet survives while its *integrated* balance is non-negative (interior accumulation feeds an ablation zone at the margin); a sheet in deficit drops its ablating margin ring by ring, iterated to equilibrium. With ice-age cycles the glacial extent must first survive the interglacial optimum (+1 K × (0.5 + 1.5·|sin φ|); Kaufman et al. 2004); today's bare-ground accumulation areas are then added and the extent re-settled without advancing. Without ice-age cycles a sheet in surplus advances into land that gains mass as a thin margin. The mass balance uses a short bare-ground EBM run (no canopy or desert albedo) that includes the first pass's ocean heat transport. The sheets feed back on the second EBM pass (albedo, surface height); output temperatures are at the ice surface, and `Climate::ice_thickness` gives `H`. The recent epoch takes them as present-day ice.
2. **Circulation.**
   - Cell count per hemisphere comes from the thermal Rossby number (rotation, radius, temperature contrast).
   - The ITCZ follows the thermal equator.
   - Pressure belts sit at cell boundaries, plus continental thermal highs and lows (1.2 hPa per K of the amplified land anomaly: monsoons) and lows over warm sea-surface anomalies (1.5 hPa/K, second pass).
   - Surface wind is geostrophic-ish with Coriolis turning and a friction angle.
   - Topography steers wind along ranges, creates lee weakening and channels flow through gaps.
3. **Jet streams.**
   - The subtropical jet sits at the Hadley cell edge; the polar-front jet at the latitude of maximum temperature gradient.
   - Both shift with the seasons. Meanders come from Rossby-wave curl noise.
   - They drive storm tracks.
4. **Ocean currents.**
   - Per-basin Stommel barotropic streamfunction gives gyres and western boundary intensification.
   - Circumpolar currents form where a channel is open.
   - Coastal upwelling comes from Ekman transport.
   - **SST anomalies:** the sea surface is the steady state of `u·∇T = (T_src − T)/τ` (τ = 400 days), solved by semi-Lagrangian Jacobi sweeps along the heat-carrying flow: geostrophic gyres, circumpolar flow, 30 % of the Ekman drift, and a weak overturning limb (0.02 m/s, from 15° to 62°, or to 65–80° in subpolar seas whose high-latitude ocean connects to 75°, like the Nordic Seas) in basins without a circumpolar channel. `T_src` is the annual EBM sea surface, cooled by up to 9 K where Ekman upwelling brings deep water up. Anomalies are capped at ±14 K, and warm ones fade where the sea, warmed by the anomaly itself, stays below 4 °C (halocline). Result: warm western boundary currents and drifts (+3 to +5 K), cold upwelling coasts (−3.5 K).
   - The anomalies feed back into the EBM (2 passes) as a heat flux (12 W m⁻² K⁻¹) balanced within each 5° latitude band, so they redistribute heat across a basin while the poleward transport stays with the EBM diffusion. A hemisphere without a circumpolar channel gets 15 % more extratropical EBM diffusivity (Hadley edge to 60–80°) for the overturning's net poleward heat transport (Trenberth & Caron 2001; Toggweiler & Bjornsson 2000). They also add 70 % of the anomaly directly to the sea-surface temperature.
5. **Moisture.**
   - Evaporation depends on SST and wind over ocean, and on soil moisture over land (recycling).
   - Moisture is advected semi-Lagrangian along the monthly wind, and mixed by transient eddies (4 + 14 × storm-track factor, in 10⁶ m²/s). The eddy flux carries midlatitude vapour poleward, which feeds polar precipitation (polar land ≈ Earth's, polar ocean ≈ 0.6 of it).
   - In the deep tropics the eddy mixing drops to 35 % (eddies are baroclinic), which keeps desert margins sharp.
   - Precipitation comes from orographic lift (giving rain shadows), convergence (ITCZ and monsoons), fronts (storm tracks), warm advection (slantwise ascent of poleward flow up the zonal temperature gradient, 0.25 day⁻¹ per K/day) and convection (stronger over warm land than over sea). The trade inversion caps background convection where the air subsides (halved at 3 × 10⁻⁶ s⁻¹ divergence). Lift-driven rain needs a humid column (25 % of the rate is independent of humidity).
   - **Mountain barriers to eddy mixing** (Boos & Kuang 2010): each eddy-mixing path loses weight by `exp(−(Δz − 300 m)/1500 m)`, where Δz is the highest terrain on the path above its lower end (sampled on a 96² cube map of the smoothed relief). The blocked share stays with the advected air, so high ranges insulate the air on either side (drier Tibet, Central Asia and continental interiors behind ranges).
   - **Shared slantwise-ascent budget:** fronts (0.8 day⁻¹ × storm-track factor) and warm advection draw on one ascent budget, saturating at 2 day⁻¹ (`k / (1 + k/k_max)`), so they no longer add up to double rain in the midlatitude baroclinic zones.
   - **Marine inversion over cold, subsiding coasts** (Klein & Hartmann 1993; Wood & Bretherton 2006; Garreaud et al. 2010): over the subtropical sea (≈ 3–42°) an inversion-strength proxy `EIS* = 1.0·ΔSST_cold⁺ + 1.5·min(div/3×10⁻⁶ s⁻¹, 3)·smoothstep(0, 2 K, ΔSST_cold)` (ΔSST_cold = zonal-mean SST − SST; subsidence counts only over cold, upwelled water) is carried onshore along the steering wind for 10 semi-Lagrangian steps, fading with an 800 km e-folding length. On land the lift and convective rain rates are multiplied by `exp(−(EIS*·(1 + 0.8·z_km) − 1.5)⁺/1.2)`: terrain rising through the inversion base meets only the dry subsiding air above it. This gives fog deserts (Namib, Atacama, Baja-type coasts) wherever upwelling and subsidence meet a coast, on any world.

Output: `tempMonthly`, `precipMonthly`, `windMonthly`, jets, currents, ice-sheet thickness.

**Earth validation** (`crates/worldcore/tests/earth_climate.rs`, ignored by default; see §13). Runs climate, recent epoch and biomes on ETOPO1 ice-surface topography (0.5° fixture) with Earth orbit and pre-industrial gases, and reports zonal-mean T and P against NCEP/NCAR, GPCP and University of Delaware climatologies, monthly cycles in 14 reference regions, Köppen shares against Peel et al. (2007) and ice-sheet cover. `climate::simulate_with` with `surface_includes_ice` keeps imported ice-surface topography from being raised twice. Current scores (Standard, engine 0.16.12; details and remaining biases in `docs/earth-validation.md`): zonal RMSE T 1.26 K (land 1.97 K), P 291 mm (land 162 mm); global mean 14.2 °C (obs 14.2), land P 693 mm (obs 725); monsoon rain-peak timing within ±0.9 month (mean −0.33); Köppen A 18.0 / B 28.7 / C 11.8 / D 26.5 / E 15.1 % (Antarctica included); Namib 139 mm and Atacama 259 mm; land runoff ratio 0.41; Antarctica 100 % and Greenland 73 % ice covered, 0.19 % of land iced elsewhere.

Output: `tempMonthly`, `precipMonthly`, `windMonthly`, jets, currents.

### 6.7 Hydrology and erosion
1. **Depressions and lakes.** **Priority-Flood** (Barnes 2014) finds depressions, and each one is judged by its water balance:
   - Open lake: filled to the spill point, with an outlet.
   - A planet without an ocean is one closed basin with no spill point: all its rivers end in endorheic lakes, one per low that water reaches. Its water comes from the land and returns to the air there. Winter snow melts with the next thaw, but where no month thaws it stays as ice and sublimates, as there is no sea for glaciers to carry it to, so a frozen planet has no rivers or lakes. The rule needs a planet without any ocean: a single cell below sea level is a sea that glaciers reach, and all the ice runs off again (on a frozen Draft world, seed quince at 1361 W/m², from 0 to 1.82 million m³/s). A lake loses 10 mm/yr by sublimation plus its open-water evaporation, which `lakeEvaporationFactor` cannot lower below the potential evapotranspiration of the land around it.
   - Endorheic lake: level where inflow equals evaporation. It takes whole mesh cells, and its area (`area_km2`) is the part of them its inflow can evaporate from. Labels, playas, the salt rule and the lake share of the scorecard use that area; the lake mask (maps, biomes, population) keeps whole cells.
   - Playa or salt flat: small endorheic remnant.
   - Nested lows: a closed basin split by inner sills (≥ 5 m deep on both sides) has one water balance per low. A low that evaporates its inflow holds its own endorheic lake; a low that cannot spills over its lowest sill into the next low as an open lake; lows full to a shared sill merge and rise together (Fill–Spill–Merge, Barnes et al. 2020, 2021). They also merge, a little early, when neither has room for the water on their sill but both together do, since a sill cell drains one way only. Cells drain by steepest descent to the lake of their low.
2. **Flow routing.** Single-flow steepest descent for rivers. Multiple-flow-direction (MFD) for wetness only.
3. **Runoff.** Annual runoff anchored to the Budyko curve in Fu's form, `R = P·(1 − ET/P)`, `ET/P = 1 + φ − (1 + φ^ω)^{1/ω}` with aridity `φ = PET/P` (Thornthwaite PET) and the global ω = 2.6 (Fu 1981; Zhang et al. 2004); frozen climates (PET 0) shed all precipitation as glacier discharge. It replaced a monthly soil bucket that sat far above the curve in cold, seasonal climates. On Earth the land runoff ratio is 0.42 (296 mm/yr, ice sheets included; observed ≈ 0.35–0.40, Dai & Trenberth 2002). Biomes and hydrology share one PET: day length from the planet's obliquity with the exact declination `asin(sin ε · sin λ)`, and the Willmott hot-month extension held at its 37.5 °C maximum (it would otherwise fall to 0 near 58 °C).
4. **Erosion.**
   - **FastScape implicit stream power** (Braun & Willett 2013): `∂h/∂t = U − K·A^m·S^n + D∇²h`. Deep-time erosion already ran during the history (§6.2 step 8), so this finished-map pass is light: it cuts valleys and drainage at full resolution without wearing the ranges down a second time.
   - Thermal (talus) erosion.
   - Sediment transport and deposition: fans, floodplains, deltas.
   - Glacial erosion: U-shaped valleys and fjords. Warm-based ice near the snowline scours 3× faster than rivers (the glacial buzzsaw); much colder summit ice (annual mean ≲ −12 °C) is frozen to its bed and erodes no faster than rivers, so the highest peaks (target 6–9 km) survive.
5. **Rivers.** Cells above the discharge threshold, with Strahler order and width ∝ `Q^0.5`.
6. **Coupling.** One climate re-pass on the eroded terrain, then a final hydrology pass that only routes: water balance, lakes, outlet breaching and flow on the eroded surface. Landscape evolution runs once.

**Outlet breaching.** Open lakes deeper than their equilibrium depth have their outlet channel incised (least-cost breaching, after Lindsay). Deep lakes keep their depth only where structure protects them: glacial scour on former ice-sheet beds, rift grabens and subsiding basins. Unprotected humid basins keep only a shallow floor lake, and pits smaller than 4 cells drain completely. Endorheic lakes are sized by the evaporation balance. A low that spills inside a closed basin cuts its sill by the same rule, with the next lake down as base level. The river below an open lake starts with the lake's outflow. The rule depends only on the lake bed, so repeated cuts settle: cutting and re-routing go on until nothing is left to cut (at most 8 rounds on 65 measured worlds, limit 20), and routing a finished surface again changes nothing. Target: open and salt lakes together cover about 1–3% of land.

### 6.8 Recent epoch: weather and events
- **Ice ages:** Milankovitch-style cycles change ice sheets and sea level (about −120 m), which opens land bridges. They also leave moraines, glacial lakes and loess. Present-day ice sheets are the climate stage's equilibrium sheets (§6.6): polar land whose sheet survives on its own height and albedo stays glaciated, as Greenland and Antarctica do.
- **ENSO-like variability** gives drought and flood frequencies.
- **Floodplains and wetlands** are derived from slope, river order and discharge variance.
- **Desertification and greening:** the aridity index `P/PET` evolves with a vegetation–albedo feedback. Paleo overlays mark former lakes and paleo-rivers.
- **Permafrost, sea ice and glaciers** are derived from monthly T.

### 6.8a Niche landforms (sparse)

Runs after the recent epoch and before biomes. It scores suitability for distinctive, rare features and sculpts the few best sites into the elevation. Hydrology stays valid: carving follows existing flow paths, and the finished surface is routed again (§6.8b).

- **Glacial:** terminal and recessional moraines with outwash plains at the LGM ice margin. Where the margin meets a shallow shelf, these become moraine islands and forelands (Long Island, Cape Cod). Also overdeepened finger lakes, extended fjords, megaflood scablands from drained proglacial lakes, and subtle drumlin and esker fields.
- **Fluvial:** canyons where large rivers cross uplifted dry plateaus (Grand Canyon), with side canyons; antecedent gorges; meander belts and oxbow lakes; distributary deltas; braided outwash rivers.
- **Coastal:** barrier islands and lagoons, tombolos, rias, sea cliffs.
- **Volcanic** (detected from the history's magmatism, §6.2 step 6; see §6.8b): calderas, volcanic arcs, shield volcanoes, volcanic island and seamount chains, traps, oceanic plateaus.
- Mesas, buttes and karst emerge from the layered cover (§6.8b).

Each kind has a cap (typically 0–3 per world) and is recorded with a name anchor, so labels and the inspector can reference it.

### 6.8b Emergent surface evolution (direction)

**Goal.** Distinctive landforms should *emerge* from simulated processes, not be placed by rules. §6.8a placement is a stopgap; we judge progress by how much of the map comes from process. A world should carry roughly 20–30 notable features, found by *detecting* simulated results rather than by capping placements.

**Deep time (during plate history, Draft mesh, advected with the crust).**
- **Surface processes run every history step:**
  - tectonic surface uplift (isostasy of thickened crust);
  - stream-power fluvial erosion;
  - hillslope diffusion;
  - sediment routing and deposition into basins and onto margins, and compaction of deep continental cover into crust;
  - carbonate growth on warm shallow seas, flood basalt from continental magmatism (step 6), carbonate dissolution;
  - eustatic sea level.
- **Carried per crust parcel** and exposed on `Geology`:
  - eroded tectonic relief;
  - sediment and strata thickness, and the stratigraphy (top unit, weak strata beneath it, carbonate exposure time);
  - rock erodibility (soft cover, hard basement, volcanic);
  - cumulative recent uplift (≈ last 20 Myr);
  - exhumation.
- **What emerges:**
  - old ranges wear down;
  - sedimentary basins and passive-margin wedges build up;
  - layered plateaus form, ready for incision, with caprock (sandstone, limestone, basalt) over weak strata where the parcel's drift through climate belts and sea levels laid them down.

**Finished map (full resolution).**
- **Fluvial:** stream-power incision with uplift history and layered erodibility gives knickpoints, canyons and gorges. Sediment transport and deposition build floodplains and deltas.
- **Glacial:** a shallow-ice flow model of the LGM ice sheets erodes in proportion to sliding, which carves troughs, fjords and finger lakes. Debris carried to the margin forms moraines, and on a shelf these become moraine islands. Meltwater builds outwash plains and eskers.
- **Coastal:** wave energy and longshore drift build spits, barriers and tombolos.
- **Layered cover** (`landforms::layered`):
  - *Scarp retreat → mesas and buttes.* Where a resistant unit (sandstone, limestone, basalt; ≥ 25 m) caps weak strata (≥ 40 m) on dry ground (aridity index ≲ 0.9), every river that has cut through the cap (valley depth below its banks plus knickpoint incision) and every cap edge above lower uncapped ground starts a cliff that retreats sideways at ≈ 3 km/Myr × the weak share of the cliff × jointing noise (0.45–1.55), for 20 Myr. Behind the fronts the cap and the weak rock beneath are stripped (by the share of each cell crossed, never below the breach's base level plus a 1 m/km bench). Ground the fronts did not reach keeps its cap: flat-topped mesas, and buttes where fronts closed in from all sides. Detected where surviving caps stand ≥ 120 m above stripped ground (≥ 80 m stripped) in reaches of ≤ 400 km.
  - *Karst.* Exposed limestone dissolves at 0.06 m/Myr per mm/yr of runoff × warmth (0.4 + 0.04·T, soil CO₂) × (CO₂/280)^⅓ over its exposure time (≤ 10 Myr). ≥ 40 m makes karst: joint-controlled hollows lower the surface; ≥ 250 m under a hot (T ≥ 18 °C), wet (runoff ≥ 700 mm) climate leaves residual towers (**tower karst**), otherwise a pitted **sinkhole plain**. Small streams on karst (discharge < 6× the river threshold) sink underground (losing streams: `order` 0, discharge kept, so the water re-emerges downstream). Detected as karst reaches of ≤ 600 km (≥ 3 cells; tower karst ≥ 150 km, sinkhole plains ≥ 250 km across) averaging ≥ 60 m of dissolution, tower karst where ≥ 20 % of the reach is towers.
- **Volcanic** (from the history's magmatism fields, upsampled):
  - *Calderas* collapse where the recent magma supply drained a chamber: **silicic calderas** where silicic eruption rate × a 40 km chamber catchment exceeds ≈ 100 km³ per eruptive cycle (≈ 1 Myr) on continental crust ≥ 30 km thick with a silicic share ≥ 0.55 (continental plume tracks, fast thick continental arcs: Yellowstone, Toba, Altiplano–Puna), and **summit calderas** on active basaltic shields with a pile ≥ 2 km and a supply ≥ 400 km³ per cycle (2 % of it drains laterally). Radius ≈ 9 km × (V / 100 km³)^⅓, 2–40 km; systems stand ≥ 350 km apart. The collapse is sculpted in proportion to the cell area it covers and holds a crater lake when it closes a basin.
  - *Volcanic arcs:* young arc piles (erupted within 4 Myr, ≥ 200 m), in ≈ 2000 km segments with emergent land. *Shield volcanoes:* emergent active plume shields (pile ≥ 800 m, basaltic). *Volcanic islands* / *seamounts:* plume tracks on ocean floor (pile ≥ 400 m), ≈ 3000 km segments (seamount chains ≥ 800 km), islands where any edifice still stands above the sea. *Traps* / *oceanic plateaus:* plume-head flood basalts (pile ≥ 400 m) on continental / oceanic crust.

**Rivers and lakes afterwards.** The finished surface is routed with the water balance and lake rules of §6.7, so a dammed lake rises until it finds its lowest spill point, which may be another valley, and every lake's level, outlet and outflow match the river below it. Ground exactly level with an overflowing lake on the way to its outlet is worn down by 1 cm, so that the lake covers it and takes in the rivers that end there. Rivers stay in their channels wherever these still run downhill. Rivers cut moraine and outwash dams, once right after the ice and again on the finished surface. Each cell of a dam counts as 20 km of deposit along the river, whatever the size of the cell and however many cells the dam covers, because moraine belts on Earth are some 8 to 32 km wide (Valparaiso Moraine; figure from a search summary, source not opened). The cut moves through it at the celerity of soft sediment (1e-5·√A m/yr, with A the discharge divided by an assumed runoff of 0.5 m/yr, in m², not the drainage area itself) for the time since the ice left: a river gets through with about 160 m³/s in 20,000 years and 440 m³/s in 12,000 years. That threshold is right only to an order of magnitude. Lago Argentino lies on the other side of it: moraines still hold the lake although the Santa Cruz carries about 730 m³/s on average (23 km³/yr; figure from a search summary, source not opened), and the model would cut through them. The dam width per cell, the celerity in moraine, the runoff and the outwash limit below are not calibrated. The dam is cut to the ground that was there before the deposits, or to the water below, but never lower than 0.5 m above sea level, and river sediment on top goes with it. River sediment without a dam under it is cut too, where the river below has been lowered or has moved, but only down to the slope on which the river carries its load on. This also holds for moraines that rose out of the sea, where the ice-free time starts at the latest when the sea came back. Smaller rivers stay dammed and hold their lakes, as moraines of the last glaciation still do on Earth. The valley is narrower than a cell, so moraines and outwash plains beside it remain landforms, except an outwash plain that rivers cut in more than nine tenths of its cells. **River sediment** is laid down in 15 steps of 1,000 years, where the load exceeds what the river can carry, so a level reach fills up as a whole. Rivers lay nothing down under today's ice sheets. **The cut material leaves the model.** It is not added to the river load, so it builds no plain, fan or delta. That is 24-47 % of the glacial deposits on ten Standard worlds, and on two measured Standard worlds (sextant and hazel) 131,180 and 302,115 km³, against 7,472 and 13,131 km³ of river sediment that stays. The volume is overstated, because the whole cell is lowered although the valley is narrower. Both need valleys with a width of their own, that is, a finer drainage surface. Cutting and routing repeat until nothing changes. Only then are the closed pits that are left filled until they drain, each cell just above the one it drains into (up to 134 m deep on 18 measured worlds, mostly less than 30 m), except on former ice-sheet beds and where a deposit dams an existing lake. The equilibrium depth of outlet breaching is not applied here, because the deposits are too young.

**Detection.** A detection pass then classifies these results into the `Landforms` record, keeping labels and the inspector working.

**How many are recorded and labelled.** On Standard the processes leave about 250–600 raw candidates. Those of notable physical size (minimum extent per kind) are claimed round-robin: the strongest of every kind first (kinds in `ALL` order), then the second strongest, and so on. Every candidate that is not mostly covered by an earlier claim is **recorded** as a `Landform` (≈120–180 on the `terraforge` and `alpha` seeds), so the inspector and exports see all of them. There is no per-kind limit unless `landforms.perKindCap` is set. `Some(n)` scales the classic caps (4; 3 for drumlins, eskers and scablands) by n/4, so 4 reproduces them. No landform is placed by rule any more; calderas, shield volcanoes, traps and oceanic plateaus have a classic cap of 2, mesas, tower karst and sinkhole plains 3. `landforms.maxLabelled` (default 30, range 10–150, clamped) limits only the **map labels**. The largest detected feature of each kind comes first (calderas, sculpted before detection, join the detected kinds), then the second largest, and so on by notability (`Landform::label_rank`). Unlabelled features keep a generated name in the inspector. Labels carry a zoom `tier` by label rank: the first 15 show at every zoom, up to 30 from zoom 2.5, up to 75 from 3.5 and the rest from 4.5. Recording all features costs nothing extra in sculpting, because processes act on the terrain before detection; the stage takes 0.5-1 s on Standard and about 3-5 s on High (four cores).

### 6.9 Biomes, Köppen, soils, NPP
- Full **Köppen–Geiger** classification from monthly T and P.
- The Mediterranean (dry-summer) test follows Kottek et al. (2006) in both Köppen and the biome classifier: the driest summer month must also be drier than the driest winter month, so late monsoon rains are not read as a dry summer.
- Realism targets (Earth): about 30% of land arid or semi-arid (Köppen BW ≈ 14–19%, BS ≈ 10–14%), land-mean precipitation ≈ 700–800 mm, Mediterranean ≈ 2–3% of land.
- About 16 **Whittaker-style biomes**, plus alpine, wetland and mangrove variants and an O₂-driven fire modifier (savanna vs. forest).
- **Miami-model NPP.**
- **Soil fertility** from alluvial, volcanic, loess and glacial-till sources, with leaching penalties.
- **Satellite colours** (Blue Marble look): deserts mostly pale sand and light ochre, iron-red sand only where a red regional soil hue meets an old craton, grey gravel on cold deserts; steppe khaki to prairie olive and dry to wet savanna by NPP; tundra grey-brown polar desert to brownish-olive shrub tundra; forests dark green; bare rock and snow by relief and snow line; smooth relief shading.

### 6.10 Population (tiered)

**Spawn points.**
- With `spawns: "auto"`, the top-k carrying-capacity cells (with spacing) are chosen.
- Otherwise the user places spawns on the globe in the setup screen, or in the Finished World before re-running population. Each spawn has a start time (kyr before present) and an initial size.
- Spawns in uninhabitable cells (capacity K ≈ 0) are flagged in the UI.

**Carrying capacity K** = f(NPP, soil, freshwater, coast, ruggedness, temperature comfort, O₂ habitability, flood and drought risk). The recent-epoch climate events move K over time.

**Technology-dependent capacity.** K above is the present-day capacity K₀; the population only reaches it at the present. At time t, K = climate × K_tech, with K_tech = min(0.006 K₀, 0.5/km²) + 0.994 K₀ × farming × (0.025 + 0.975 × e^(−t / 0.8 kyr)) (`spread::tech_capacity`):
- **Foragers** (before farming): 0.6 % of K₀, i.e. ≈ 0.01–0.1 people/km², capped at 0.5 on the richest coasts and floodplains. That stays below the settlement threshold (1 person/km²), so no settlement is founded before farming.
- **Neolithic transition**: regional onsets scatter around 9 kyr BP (≈ 12.5–4 kyr BP; earlier on rich land with high NPP and more domesticates; runs shorter than 15 kyr farm in their second half), each spreading over ≈ ±1.3 kyr. Farming never recedes and advances only where the climate is near present (K modifier ≥ 0.93), so glacial and cold-snap climates stall it. Early farmers reach 2.5 % of K₀ (≈ 1–3 people/km² on good land).
- **Intensification** toward K₀ over the last few kyr (≈ 10 % at 2 kyr BP, 30 % at 1 kyr BP). Present-day clumping (agglomeration, §6.10 Low) is unchanged.
- Settlement sizes through time (`size_history`) scale with the square of their catchment's population relative to today (superlinear urban scaling), so early farming towns hold hundreds to thousands, and cities of millions appear only in the last 1–2 kyr.

**Names.** Settlement names are unique world-wide: living settlements keep their drawn names largest first, then ruins; a taken name is redrawn from the same culture's language (as a last resort qualified: "New …", "Upper …"). Feature names (rivers, ranges, landforms, seas …) redraw stems that a settlement already uses.

| Tier | Model | Outputs | Budget (Standard) |
|---|---|---|---|
| **Low** | Anisotropic **Fisher–KPP** reaction–diffusion, century steps. Diffusion is high along rivers and coasts and low across mountains and deserts. Sea crossings are gated by `techMobility`. | Density field | ~1 s |
| **Medium** | Low + decadal steps + Zipf-thinned **settlements** (city/town/village, sited at confluences, mouths, bays, passes, oases) + **least-cost routes** + sea lanes | + settlements, roads | ~4 s |
| **High** | Medium + cost-distance **regions/cultures** + Markov **naming** per culture + **migration snapshots** every 1 kyr (scrubbable) + climate-driven migration pulses | + regions, names, migration history | ~10 s |
| **Extreme** | High + **band agents** (≤ 10k coarse groups) on the mesh graph, yearly steps. Bands follow K gradients, split at a size threshold, and carry a `cultureId` that drifts with distance and isolation, which drives a **language-drift naming** model. Settlement growth and abandonment history. Trade-route evolution. | + migration paths, culture tree, settlement timelines | ~60 s+ |

Population runs within Phase F, so a world finished at any point in history gets its own population.

#### 6.10.1 Historical eras (optional, `population.eras`)

Eras are a **post-processing layer over the population run**. They are derived from what the simulation already produced, so they add no new randomness except naming.

**Detection.**
- Record time series per region (or per tier-appropriate unit): population, settlement count, carrying capacity K, and climate-event flags (droughts, floods, glacial advances, sea-level changes).
- **Change-point detection** (PELT on log-population and K) splits each series into segments.
- Segments are labelled by trajectory: *expansion*, *flourishing*, *contraction*, *collapse*, *migration*, *resettlement*.
- Each segment is linked to likely causes, such as a climate event within its window or a neighbouring region's expansion.
- Global eras are segments that line up across a majority of the population, such as a world-wide glacial-maximum contraction.

**Depth follows the chronicle detail** (`population.chronicleDetail`; omitted = the population tier, Low when that is Low). A chronicle tier above the population tier runs the extra bookkeeping it needs (settlements from Medium, regions/cultures and era snapshots from High, band agents at Extreme) while the density simulation keeps the population tier's time step, so population density, goldens and the default output do not change; the setup panel notes the added cost.

| Tier | Eras output |
|---|---|
| **Low** | 3–6 **global eras** from the world population curve, with deterministic names (e.g. "The Long Thaw", "The Dry Centuries"). One summary map per era. |
| **Medium** | Global eras + **settlement lifecycles**: founding and abandonment dates, ruins as map features, abandoned routes. Era-boundary snapshots of settlements and routes. |
| **High** | + **regional eras** per region/culture (rise, peak, decline). Era-scoped region names and borders. An era map for each boundary. An **event log** of notable shifts (e.g. "Drought drives the Vel peoples south, −8.2 kyr"). |
| **Extreme** | + a full **chronicle**: culture splits and mergers (from the band agents' `cultureId` tree), named migrations with path geometry, settlement founding lineages (colony-of relationships), trade-route rise and fall, and per-era language drift in names (older eras use older name forms). |

**The chronicle document** (`worldcore::population::chronicle`, a pure function of the world) is what the panel, the Markdown, the JSON and the history book render:
- **Title and historian**: an in-world chronicler (named from the largest city); all prose is deterministic templates in the historian's voice (no LLM, no network).
- **Geological backdrop**: a short preface from the plate history (supercontinent assembly and break-up, rifts, collisions that raised the present ranges, snowball episodes, the last ice age from the recent epoch), with events carrying their plate-history frame time.
- **Ages of the world**: one chapter per global era with its sea level, ice area, population, opening paragraph (trajectory, causes, climate) and, by tier, settlements founded/abandoned (Medium), regions, civilizations, routes and migrations (High), lineages, cause chains, culture splits and older name forms (Extreme). Each era has a snapshot time (its end) and a density snapshot for the heat map (kept at every tier).
- **Events**: climate (droughts, floods, pestilence, glacial maximum, land bridges), geology, foundings and abandonments, routes rising and falling, landfalls, regional expansion/decline/collapse, migrations, culture events; each with time, position, era, references and (Extreme) causes.
- **Parts and chapters**: High+: one part per **civilization** (root culture; stable key `c:<id>`), a chapter per region with per-era sections and a bounding box for regional maps. Below High: chapters per landmass.
- **Migrations** with paths (High: from regional migration segments; Extreme: band migrations) and an **index of places**.
- Text references entries with tokens (`[[s:12]]`, `[[s:12@3]]` = the name used in era 3), so renames apply everywhere.

**User edits** (`ChronicleEdits`, stored per finished world in the project file, never in recipes, never changing simulation output): renames and notes by key (places, regions, civilizations, eras, events, migrations, lands); **civilizations are replaceable**: a civilization takes a user name, a description (quoted by the historian in the panel, Markdown and book), its own **place-name list or a naming style**, from which the names of its settlements, regions and migrations are regenerated deterministically (a letter chain trained on the user's names; explicit renames win), and can be **merged** into another (its chapters join that civilization's part; its people are called by that name). Renames reach map labels (settlements, regions, era snapshots), the inspector, poster labels and every chronicle export.

**Outputs:**
- The Chronicle panel (§7.5).
- Era snapshot layers: `population-at:<kyr>` (density heat map), `paleo:<kyr>` (exposed shelf and ice at that time) and vectors `era-settlements:<kyr>`, `era-routes:<kyr>`.
- Exports: Markdown, JSON (document + edits) and the printable **history book** PDF (§8).

**Budget (Standard):** Low ~0.2 s, Medium ~0.5 s, High ~2 s, Extreme ~10 s, on top of the population run. Building the chronicle document from a finished world takes tens of milliseconds; the history book a few seconds.

### 6.11 Bake, vectorize, label
- Tier B cube-sphere raster bake.
- **Marching triangles** on the Delaunay mesh extract globally consistent coastlines, contours and biome boundaries.
- **Marching squares** on tiles produce high-res contours and elevation-step polygons. Saddle cases are resolved by the cell-center average.
- Lines are smoothed (Chaikin) and simplified (Douglas–Peucker per zoom level).
- Rivers are traced from the flow graph, with meander perturbation at high zoom.
- **Auto-labels:** continents, oceans and seas, mountain ranges (principal-axis line labels), rivers, lakes, deserts, islands, settlements and regions.

---

## 7. Explorer

### 7.1 Views
- **Globe** (MapLibre globe projection) and **2D map**, which is **equirectangular** (default; 90° N to 90° S) or **Mercator** (±85.05°). Both show the whole world exactly once when fully zoomed out, revolve without end east and west, stop at the top and bottom edges, and never show a place twice at once. The equirectangular map fills the map area for shapes between 1.4:1 and 2.7:1, stretched from its natural 2:1 while zoomed out and easing to true proportions over two zoom levels; the Mercator map is the largest centered square. Design: `docs/design/2d-maps.md`. Extra projections are available in export and in the poster view.
- **3D terrain** via terrain-RGB (Terrarium) DEM tiles, with hillshade lit by the planet's real sun position for a chosen date and time.
- **Timeline panel** (§6.3), docked at the bottom. In a Finished World it highlights that world's point on its branch.

### 7.2 Layers

| Group | Layers |
|---|---|
| Terrain | Hypsometric tint, hillshade, elevation steps, contours, bathymetry, slope |
| Geology | Plates, boundary types, crust age and type, hotspots |
| Climate | Temperature, precipitation (monthly and annual), animated wind streamlines, jet streams, ocean currents, insolation, Köppen, aridity, snow and ice |
| Water | Rivers (with detail relief on, from z6 the lines follow the detail-eroded valleys: MVT river tiles, §7.4), lakes, wetlands, floodplains, watersheds |
| Life | Biomes, satellite-style blend, NPP, soils |
| People | Density, settlements, routes, regions, migration paths (Extreme) |
| Overlay | Graticule, scale bar, day/night terminator, labels |

### 7.3 Interaction
- **Inspector:** click a location to see every field, including a climograph.
- **Labels:**
  - Auto labels can be edited inline (rename, hide, move).
  - User annotations include pins, text, lines and polygons.
  - All of these are stored as a GeoJSON overlay on the Finished World, separate from generated data.
- **Measure tool:** great-circle distance and area on the true radius.
- **Search:** jump to a named feature.
- **Recipe string:** a compressed config + seed + branch path that recreates the world exactly in the same engine version (§4.5).

### 7.4 Tiles
- `world` URI scheme: `/{worldId}/{layer}/{z}/{x}/{y}.png` (rasters) or `.pbf` (Mapbox Vector Tiles: `rivers`), handled asynchronously by a Rust thread pool.
- `?grid=equirectangular` gives tiles for the equirectangular map: rows linear in latitude, the world in the middle half of the square pyramid. `?grid=mercator` gives tiles for the 2D Mercator map: the globe's without its pole caps (below) (`worldcore::tile::TileGrid`). Tiles without `grid` are the globe's and unchanged.
- z ≤ the baked level: resample from Tier B.
- z > the baked level: the deterministic amplification kernel adds drainage-aligned ridged noise, river meanders and coastline detail.
- An in-memory LRU cache with a disk spill in the project cache directory.
- **Pole caps (globe tiles).** Web Mercator tiles end at ±85.05°; MapLibre's globe closes the caps by stretching the last tile row to the pole, which would fan every pixel column out radially. Tile rows poleward of 80.5° therefore blend (smoothstep, fully by 84.5°) into one per-pole pixel: the mean of the layer over the cap beyond 85.05° (RGBA mean; for DEM layers the mean elevation, re-encoded), a pure function of (world, layer, pole) (`render::pole_pixel`). The caps render as a clean disc of the polar mean colour at every zoom, and tiles below 80.5° are unchanged.
- **Detail erosion (deep zoom).** With `?detail=1` on the tile URL (the map's "Detailed mountains (erosion)" setting; default on for desktop, and on the web when the browser reports ≥ 4 GB), elevation-based layers (`elevation`, `steps`, `dem`, `dem-bathy`, `satellite`) at tile pixels ≤ ~2.6 km use the detail-erosion cascade (`worldcore::detail`, `docs/design/detail-erosion.md`): ridges, side spurs and dendritic valleys from a steady-state stream-power solve.
  - Level by zoom (equatorial pixel size, zoom only, so neighbouring tiles agree): z6–7 → 4 km, z8 → 1 km, z ≥ 9 → 250 m (the web stops at 1 km); z ≥ 11 → 62.5 m inside high-detail regions only (below).
  - Applied on land where interpolated coarse relief exceeds ~350 m, fully above ~650 m (`render::DETAIL_RELIEF_M`); flat land, the sea and coastlines are exactly the plain sampler's.
  - Never blocks a request: a tile renders from the patches already solved, plain elsewhere, and queues the missing patches. A background solver (desktop: one thread with its own rayon pool of half the cores; web: one patch per idle tick of the engine worker) fills a per-world patch cache (LRU, 640 MB desktop / 96 MB web, keyed by world id, level and patch). Each landed batch bumps a version reported by `EngineAPI.detailStatus()`; the UI polls it and puts the version in the tile URL (`&v=N`), so tiles re-render (tiles are served with immutable caching).
  - The first deep zoom on a world also prefetches the 4 km level over rugged land within ~1500 km.
  - A tile whose patches all exist is a pure function of `(world, layer, z, x, y)`: patches are pure functions of `(world, cascade, level, patch id)`, so request order never matters (`worldhost/tests/detail_tiles.rs`). World generation, goldens and plain tiles are unchanged.
  - **Persistent patch cache (desktop).** Solved patches are also written to `<app cache dir>/detail-patches` (deflated, byte-plane-shuffled f32, ~1.0–1.6 MB per 1 km patch; 1 GB cap, least-recently-used eviction) and read back instead of solved (~10 ms vs ~4 s of a core per 1 km patch), so reopening a project or revisiting a range is instant. Keyed by `(engine version, world fingerprint, solver probe, level parameters, patch)`: the fingerprint hashes every world field the solve reads, and the probe is a tiny real solve on that world, so solver changes invalidate old entries without a version bump. Loaded patches are bit-identical to recomputed ones (`worldhost::detail` tests). Never part of the `.terracana` file. The web has no persistent cache yet (IndexedDB is asynchronous; see the design note).
  - **Rivers follow the carved valleys.** With detail relief on, the map draws rivers from map zoom 5 from `/{worldId}/rivers/{z}/{x}/{y}.pbf?detail=1&v=N` (`EngineAPI.vectorTileUrl`, 512-px MVT tiles, layer `rivers`: `order`, `detail`, `river`, `discharge`; source maxzoom 10, overzoomed beyond) and the coarse GeoJSON network stops there. MapLibre loads these at `floor(m)` but 256-px rasters at `round(m + 1)`, so a river tile of zoom `z` uses the cascade level of raster zoom `z + 2` and the channel threshold of `z + 1`. In the detail zone (coarse relief blend ≥ ½, land, not lake) lines are the level's grid cells whose blended runoff-weighted drainage area exceeds `2400 km² / 2^(z−6)` for raster zoom `z` (at least 6 cells), each flowing to its neighbour with the largest larger area (`worldcore::detail_rivers`); elsewhere the coarse polylines, clipped to outside the zone. Channels within 0.6 mesh spacings of a coarse river carrying ≥ 25 % of its discharge take its Strahler order and id (trunks keep width class and labels); a trunk carrying ≥ 50 % connects to the polyline where the zone ends; others get an order from a per-world discharge → order table of the coarse network. Every per-cell quantity is a pure function of `(world, level, cell)`, and a tile draws each segment that starts or ends in it, so lines are continuous across tiles and independent of request order. A tile with a missing patch shows the coarse network and queues the patch; the tile URL carries the detail version, so lines move into the valleys when the relief does.
  - **Rivers first (trunks).** Coarse rivers with runoff-weighted upstream area ≥ 5 × 10⁴ km² (≈ 635 m³/s) are *trunks* (`worldcore::detail::trunks`, built once per world with the patch cache's coarse fields). Each trunk reach is a quadratic Bézier on the sphere between coarse edge midpoints (tributaries end tangentially on the main stem) plus a low-frequency valley wander. Every detail patch the trunk crosses routes it as a fixed channel path (`solver::CHAN`: forced receiver, height integrated by the solver, upstream area injected where it enters the patch or leaves a lake; reaches of the level above that duplicate a trunk crossing are not injected again), and keeps slopes near zero on a floodplain whose half-width scales with discharge, so carved valleys follow the trunk exactly and trunks are continuous across patches and levels. River tiles at detail zooms draw trunks along their planform whatever the patch state (it does not depend on patches): a sine-generated meander train (Langbein & Leopold) with width `W = 7.2 Q^0.5` m, axis wavelength `λ = 11 W` (±30 %), sinuosity from the valley slope relative to the Leopold & Wolman braiding threshold `0.013 Q^−0.44` (wide rivers meander less), braid threads on steep, sediment-rich (high erosion-rate) reaches; meanders fade out below ~4–10 px per wavelength. Phases accumulate along the tree from hashed mouth phases, so vertices are fixed per piece and zoom and lines continue across tiles. Detail channel cells that are a trunk's own channel are not drawn; tributaries reaching one end on the trunk's drawn line; coarse polylines covered by a trunk are hidden. `DetailParams::rivers_first` (default on) is part of the patch-cache key. Render/export time only: world generation output is unchanged (the golden hashes change only by the engine version header).

- **High-detail regions (62.5 m).** For an area the user picks (Layers → Relief & view: "Generate high detail for this area" for the current view, or "Draw area"; also from the export dialog), the cascade gets a fourth level at 62.5 m (`detail_view::REGION_LEVEL`, constrained to 250 m at 750 m, ending with 12 hillslope-diffusion passes, σ ≈ 70 m), solved only there (`docs/design/region-detail.md`). Like all detail erosion it changes only rugged land (coarse relief above 350 m, elevation above 50 m; `render::detail_gate`): low land and water keep their plain surface. The plan shows how much of the area's relief detail erosion reshapes (the mean detail-erosion weight, the measure export reports use too) before Generate, warns under 30%, and refuses at 0 ("None of this area is rugged land") and under 1% ("Only a small part… Zoom in on the rugged part or draw a smaller area around it").
  - `EngineAPI.detailRegionPlan(world, [w, s, e, n])` returns the patches still to solve per level, a time estimate and the memory, or a refusal: longest side ≤ 200 km desktop / 100 km web; all regions' patches (every level, overlaps once) ≤ 640 / 192 MB; at most 8 regions; an area inside an existing one is refused ("already has high detail" once that one is ready, "already being solved" before). `detailRegionGenerate` queues it (the UI confirms the estimate first, and ignores a second press), `detailStatus().regions` reports `queued`/`solving` (done/total patches), `ready` or `failed` (with `error`), and `detailRegionRemove` cancels or removes one. A region whose world is released is removed; when the engine unloads a finished world to free memory (worlds without regions go first), its regions stay listed as failed ("Dropped: the world was unloaded to free memory…"), also after the world is opened again, with **Generate again**, which plans the same bounds and replaces the failed row once generated; a batch still in flight never moves a failed region back; a ready region missing any of its pinned patches is queued again, so `ready` always means its patches are held. The UI polls while a region solves, whatever the detail-relief setting, and lists other worlds' regions (they share the budget) with Remove.
  - The box only chooses which patches are solved: every 62.5 m patch whose blend window reaches into it, plus the coarser patches they depend on. Patches are those of the global cascade (pure functions of `(world, cascade, level, patch)`), so the same patch is identical whether a region or a tile solved it, in any order; levels 0–2 are unchanged by the new level.
  - Tiles at ≤ 87.5 m/px (z ≥ 11) render inside regions from their finest patches: each region level, finest first, is cross-faded into the next coarser one (then the tile level) over its patch blend band where only some of its patches exist (partition of unity, continuous across the region edge), so a region solved to 250 m keeps its 250 m next to one solved to 62.5 m. Elsewhere they are the 250 m tiles. Tiles never queue region patches. On the web regions also show their 250 m patches from z9.
  - Region patches are pinned against eviction (every level while solving, levels finer than tiles once ready). Pinned patches have their own budget (above) and never count against the tile patch cap, and a world with regions is unloaded only after every world without them. Desktop solves regions on the detail thread in batches of one patch per pool thread, letting tile jobs run between batches; a batch solves from a snapshot of the shared patches and holds no cache lock, so tiles, status polls and removing an area never wait for it. A panic while a region's job is planned fails the region, and a ready region that loses patches is solved once more, failing if it still misses them; the 62.5 m patches also go to the disk patch cache. The web solves them one patch per idle tick. Regions are session state (not saved in the project).
  - **Export this area** (region list, or the export dialog when nothing is cropped) opens the Export tab with the area as crop, detail erosion on and one pixel per 62.5 m cell at the centre (≤ 8192 px a side; sizes use the world's own radius), keeping the kind if it uses detail relief, else a 16-bit PNG heightmap. The export dialog says when the crop overlaps a high-detail area but the file would not get it (detail erosion off, coarser than 87.5 m/px, a kind without detail relief, the area still solving) with a one-click fix (for a crop too wide for ≤ 87.5 m/px within 8192 px, "Export just the high-detail area"), the share of the image at 62.5 m, or offers to generate high detail for the crop. When the host unloads a finished world to make room (worlds without regions go first), that world's regions stay listed as failed with the reason. Exports use only ready regions.
  - Cost (4 busy cores, 2 threads; single-threaded ≈ 6.7 s per 62.5 m patch): 25 km ≈ 18 patches ≈ 1.7 min, 50 km ≈ 30 patches ≈ 3.3 min, 100 km ≈ 68 patches ≈ 6.4 min, 156 MB.

### 7.4.1 Host memory and robustness
- **Release and eviction.** `EngineAPI.closeProject(id)` frees a project with its history, worlds, chronicles and detail caches; the UI calls it when another project replaces the current one. `releaseWorld(id)` drops a history frame or plate preview; a finished world is *unloaded* instead (still listed in `BranchInfo.worlds` as `pending`, rebuilt by `finishWorld(project, branch, time, null)` under the same id, exactly as for a reopened project file). The engine itself keeps at most 4 finished worlds resident (2 on the web), 8 frame worlds per project and 2 previews: older finished worlds that a plain Phase F reproduces bit-identically (finished, re-finished, or re-run from `terrain`) are unloaded least-recently-used first; worlds re-run from a later stage stay resident (their earlier stages came from another world). Rebuilds are deterministic and identical (`worldhost` `memory_tests`). Per-world detail state (patches plus the whole-mesh `Coarse`/`CoarseRivers` fields) counts towards the detail cap and is dropped with its world.
- **Tile URLs** carry world ids numbered from a per-launch base on desktop, so immutable caching can never serve a tile of an earlier session's world. At most 2–8 tile renders run at once (cores-bounded).
- **Panics** never disable the host: shared locks recover from poisoning, the detail solver drops the job that panicked and keeps going, every desktop command and tile request answers (tiles: 500) even if the work panicked. On the web a trapped WASM instance (`unreachable`) is replaced by a fresh worker; pending calls fail with "engine restarted — reopen your project".
- **Web detail solving** yields while calls (tiles, inspect) keep arriving: a patch solve starts only after 150 ms without calls. Detail status polls are posted as quiet calls that never interrupt a solve (polled every second, they used to restart every patch solve longer than that).

### 7.5 Chronicle panel
Docked on the right of the map (resizable, collapses to a strip), opened from the top bar on a finished world with eras. Prose and map have equal weight and stay in sync:
- **Era ribbon** (square-root kyr axis): eras as bands, event ticks coloured by kind; click or drag to scrub. The map then shows the **era snapshot** (coastline at that era's sea level, ice, settlements and ruins with era name forms, routes of the time) and, optionally, past population as a **heat map**. "Today" returns to the present.
- **Playback**: era by era with play/pause and speed; each era's migrations animate along their paths; **follow text** scrolls the history to the era shown.
- **Text**: foreword, the making of the world (backdrop events jump to that frame of the plate history), the ages with their events, civilizations with regional chapters, the great migrations and an index of places. Names are links: click to fly to and highlight the entry and open its editor.
- **Editor**: rename, note; for civilizations also description, own place names, naming style and merge.
- **Exports**: Markdown, JSON, history book (PDF).

---

## 8. Export

Exports run natively and stream to disk via a native save dialog. They are tiled internally, so there is no practical size limit (for example 32768 × 16384 equirectangular).

| Export | Formats | Options |
|---|---|---|
| **Heightmap** | 16-bit PNG, R16/R32 RAW, float32 GeoTIFF, terrain-RGB tiles | Projection, crop, resolution (incl. 2ⁿ+1), normalized or meters, sea-level offset, bathymetry |
| **Color map** | PNG / WebP | Biome, satellite, hypsometric, Köppen or political; hillshade blend (exaggeration `3·√px` for the pixel size in km, 1–30: crops and azimuthal views measure their real pixel, other full maps the equatorial one; under 1 km px the light factor rolls off softly instead of clamping, so steep slopes keep their texture; posters shade the same way) |
| **Elevation step map** | PNG + SVG | Bands or breaks, palette, contours |
| **Normal map** | PNG | Strength |
| **Splat/mask maps** | RGBA PNG sets, written into a folder (`world.png` → `world/world-weights.png`, `world/world-water.png`) | Biome weights, water, snow, rock |
| **Vector** | GeoJSON, SVG | Coastlines, rivers, lakes, contours, plates, settlements, routes, regions, labels |
| **Cube map** | 6 PNG faces | |
| **Data fields** | CSV, raw arrays + JSON manifest | Any field |
| **Poster** | PNG / SVG / PDF | Projection, title, legend, labels, graticule, scale; overlays from the vector list (coastlines, rivers, lakes, contours, `labels`: continents, oceans and seas plus the 8 highest-ranked auto labels of each other kind, `settlements`: the 25 largest cities and towns, `graticule`); hillshade blend on the embedded raster |
| **History frame** | PNG (plates, crust age, coarse elevation), GeoJSON boundaries | Any frame, no finishing required |
| **History animation** | PNG sequence / WebM | Frame range, layer, projection |
| **Chronicle** | Markdown, JSON, **history book PDF** | With the user's renames and notes. The book (A4, pure-Rust PDF writer, bundled Noto Sans under the OFL, outlines/bookmarks and a linked contents page) has a title page with a world map, the foreword and geological backdrop, the ages of the world with an era map each (satellite + paleo-coastline + population heat map rendered by `worldcore::render`, vector settlements, ruins, routes and migrations), one part per civilization (or land) with region chapters and era maps, the great migrations and an index of places with page numbers. Byte-identical for the same world and edits. |
| **World / project** | `.world` (ZIP) | Finished World only, or the whole project with branches |

**Overlay layers.** GeoJSON exports include every requested layer: coastline, rivers, lakes, contours, biomes from `worldexport`, plus `plates`, `settlements`, `routes`, `regions`, `labels` and `graticule` from the map's vector kinds (features tagged `"layer"`). SVG posters draw `plates`, `routes` and `regions` as line overlays in addition to their own overlays.

**Robustness.** Disk exports are atomic: each file is written to `name.part`, synced and renamed only when complete; a failed or cancelled export leaves no partial file. The final flush of streamed PNGs is checked, so a full disk reports an error. Exports are cancellable (`cancel(jobId)`; checked at every chunk write) and history animations no longer hold the project's history lock while rendering. Web (in-memory) exports are limited to 64 MP per raster. Export names may contain `..`; only separators, `.`/`..` and Windows device names are rejected. An unknown projection is an error; `cubeFaces` only applies to cube maps. "Step map SVG" writes only the SVG. `graticule:<step>` accepts 1–90°.

**Projections:** equirectangular, mercator, Robinson, Mollweide, orthographic, cube faces, and a local azimuthal-equidistant crop for regional maps.

**Detail erosion (opt-in).** Heightmap (all formats), colour map (with or without hillshade) and normal map exports take `detailErosion: true` (export dialog: "Detail erosion", with a pixel-size check and a rough time estimate). It applies only at ≤ ~2.6 km per pixel at the raster centre (the cascade level follows the pixel size as for tiles; 250 m on desktop, 1 km on the web); coarser rasters export as usual. Rows stream in the usual 64-row chunks sharing one patch cache (768 MB desktop / 160 MB web, finest level evicted first); each chunk is rendered, missing patches are solved, and the chunk is rendered again until a pass has no miss, so output never depends on chunk order or cache history. Heightmap metadata records `detailErosionKm`. At ≤ 87.5 m/px, inside high-detail regions the host has finished (§7.4), the region levels are blended in the same way as on tiles; exports never solve them themselves, and the host's patches (shared, not copied) only seed the export's cache. `detailErosionKm` is the coarsest detail resolution with any detail-erosion weight in the file (every pixel counted while its rows render, so the count adds little time, finishes before progress reaches 100% and stops with Cancel; null when no pixel has weight), and `detailLevels` lists each resolution with its summed weight as a share of the pixels when a file mixes them, with `km: null` for the rest, which detail erosion leaves plain (low relief, low land or water); the export result (`ExportResult.detail`) reports the same for every detail raster with relief in it (heightmaps, normal maps, colour maps of an elevation layer or with hillshade), and the dialog shows it. Export crops cannot cross the 180° meridian: the dialog turns Export off for such a crop and offers its two sides. Off by default; default exports are byte-identical to before (`worldexport/tests/detail_export.rs`). Expect seconds for a few hundred km at 1–4 km, minutes for large areas at 250 m.

---

## 9. UX and orchestration

1. **Setup**
   - Screens: Planet (radius, orbit, rotation) → Atmosphere → **Continents** (click-to-place continental seeds, drift arrows, instant plate preview) → Climate & water → **People** (detail tier, spawn points) → Quality.
   - Presets: Earth-like, Supercontinent start, Archipelago, Arid, Snowball, Water world, Thick-atmosphere hothouse, Random.
2. **Build history.** Phase H runs with a live plate animation, and the timeline fills in as it goes. The run can be cancelled; completed frames are kept.
3. **Pick and finish.** Scrub, use markers, then **Finish world here**. Phase F progress shows stage previews.
4. **Iterate.** Edit any Phase F parameter and re-run from that stage. Fork history from any time.
5. **Library.** Projects with thumbnails, branches and Finished Worlds.

**Engine API** (shared by `NativeEngine` and `WasmEngine`):

```ts
interface EngineAPI {
  createProject(cfg: WorldConfig): Promise<ProjectHandle>;
  previewPlates(cfg: WorldConfig): Promise<PlatePreview>;              // instant, Draft
  runHistory(p: ProjectHandle, branch: BranchId, onProgress: ProgressCb): Promise<void>;
  continueBranch(p: ProjectHandle, branch: BranchId, addMyr: number, onProgress: ProgressCb): Promise<void>;
  forkBranch(p: ProjectHandle, from: BranchId, tMyr: number, patch: Partial<WorldConfig>): Promise<BranchId>;
  getFrame(p: ProjectHandle, branch: BranchId, tMyr: number): Promise<FrameData>;
  getMetrics(p: ProjectHandle, branch: BranchId): Promise<MetricSeries>;
  finishWorld(p: ProjectHandle, branch: BranchId, tMyr: number, onProgress: ProgressCb): Promise<WorldId>;
  rerunFrom(w: WorldId, stage: StageId, patch: Partial<WorldConfig>, onProgress: ProgressCb): Promise<WorldId>;
  cancel(jobId: string): void;
  tileUrl(w: WorldId | FrameRef, layer: LayerId, detail?: TileDetail, grid?: TileGrid): string; // template for MapLibre
  detailStatus?(): Promise<DetailStatus>;                              // background detail erosion (+ regions)
  detailRegionPlan?(w: WorldId, bounds: Bounds): Promise<DetailRegionPlan>; // high-detail area estimate / refusal
  detailRegionGenerate?(w: WorldId, bounds: Bounds): Promise<DetailRegion>; // solve an area at 62.5 m
  detailRegionRemove?(regionId: number): Promise<boolean>;            // cancel / remove it
  inspect(w: WorldId, lat: number, lon: number): Promise<CellInfo>;
  export(target: WorldId | FrameRef, req: ExportRequest, onProgress: ProgressCb): Promise<ExportResult>;
}
```

On desktop, each method maps to a Tauri command, run on a blocking thread (never the window's event loop). Progress and previews stream over a `Channel`, and bulk data is returned as raw `Response` bytes (GeoJSON overlays too: one parse, coordinates rounded to 1e-5°). `ProgressEvent.timeMyr` is omitted (not `null`) when a stage has no simulated time.

---

## 10. Performance budget (Standard, 8-core laptop, native)

| Stage | Target | Measured (engine 0.13.1) |
|---|---|---|
| Mesh + plate init + preview | < 1 s | 0.18–0.22 s |
| **Phase H:** 400 Myr (200 steps) incl. frames, checkpoints, coarse erosion | < 15 s | 4.9–5.1 s |
| Resume from checkpoint (≤ 12 steps) | < 2 s | 0.28–0.30 s |
| **Phase F:** isostasy + terrain | < 2 s | 0.35–0.39 s |
| Climate | < 8 s | 3.2–3.6 s |
| Hydrology + erosion (+ climate re-pass) | < 8 s | 4.4–4.9 s (hydrology alone ≈ 0.6 s per pass) |
| Recent epoch + landforms + biomes | < 4 s | 0.27–0.33 s |
| Population | 1 s (Low) to 60 s (Extreme) | 1.7–1.9 s (Medium) |
| Bake + vectors + labels | < 5 s | 0.45–0.61 s (all overlay kinds) |
| **Total** (Medium population) | **≈ 45 s** | **15.9–17.2 s** |

Explorer targets: 60 fps, under 30 ms per amplified tile. Measured plain tiles (render + PNG): median 1.5 ms, worst 19 ms (satellite/elevation ≈ 12 ms; the first tile of a world pays ≈ 40 ms of cache warm-up). Detail-erosion tiles are asynchronous and not included.

Measured on a 24-thread Windows desktop (Dec 2026) with other builds running, seeds `terraforge` and `alpha`, two runs per seed (`cargo run -p terraforge-worldhost --release --example budget_bench -- standard <seed> medium`; per-stage fingerprints: `worldcore` example `stage_bench`). Peak working set ≈ 380 MB. An 8-core laptop should land at roughly 2–3× these times, still within budget. **Ultra** (2.6 M cells, seed `terraforge`, engine 0.13.1, two runs under load, ranges cover both): ≈ 3.0 min total in the less loaded run, of which population ≈ 64 s, climate ≈ 38–39 s per pass, hydrology ≈ 9–18 s per pass, landforms ≈ 4–7 s, Phase F terrain ≈ 6.5 s (mostly Delaunay triangulation); vector requests: contours ≈ 0.5–0.7 s, labels ≈ 1.5–1.8 s, plates ≈ 0.4–0.5 s. Peak working set ≈ 4.9–5.0 GB, reached during a climate pass.

---

## 11. Repository layout

```
world-builder/
├─ apps/
│  ├─ ui/                     React app (shared by desktop & web)
│  │  └─ src/features/{setup,history,build,explore,export,library}/
│  ├─ desktop/                Tauri v2 shell
│  │  ├─ src-tauri/           commands, URI-scheme tile handler, project store, export writers
│  │  └─ tauri.conf.json
│  └─ web/                    (later) web entry + WasmEngine wiring
├─ packages/
│  ├─ schema/                 WorldConfig types, zod validation, presets
│  ├─ engine-api/             EngineAPI interface + NativeEngine (Tauri invoke) client
│  └─ (engine-api/src/wasm.ts + wasm-worker.ts: WasmEngine; see docs/WEB.md)
├─ crates/
│  ├─ worldcore/              deterministic simulation core (no I/O)
│  │  └─ src/{rng,noise,mesh,tectonics,history,isostasy,terrain,solar,atmosphere,
│  │          climate,ocean,hydro,erosion,biome,population,raster,vector,encode}/
│  └─ worldstore/             project/branch/frame/checkpoint persistence (native)
├─ tests/golden/              cross-platform determinism hashes
├─ e2e/                       Playwright UI tests
└─ docs/SPEC.md
```

Tooling: pnpm workspaces, Cargo workspace, Tauri CLI v2, Biome, Vitest, Playwright, and GitHub Actions (a `windows-latest` app build, plus a Linux runner for core-only determinism tests). The product name is **Terracana World Builder**, the bundle identifier `dev.terracana.worldbuilder`, and the crate and package prefix stays `terraforge-` (internal ids). The repository directory keeps its current name.

---

## 12. Milestones

| # | Milestone | Deliverable |
|---|---|---|
| **M0** | **Desktop skeleton** | Cargo + pnpm workspace. Tauri v2 app (Windows) boots the React UI with a MapLibre globe. The `world` URI scheme serves a test-pattern tile from Rust. An `EngineAPI` stub. |
| M1 | Sphere + noise + determinism | Mesh, RNG, 3D noise suite, noise-only planet via tiles, `libm` lint, golden-hash CI |
| M2 | Plates | Continental seed placement UI, oceanic fill, instant preview, Quick tectonics, isostasy, sea-level solve |
| M3 | Tectonic history | Time-stepped sim, frames, checkpoints, metrics, timeline scrubber + markers, continue, fork, exact resume, frame export |
| M4 | Climate | Insolation, atmosphere forcing, EBM, circulation, jets, currents, moisture |
| M5 | Hydrology & erosion | Priority-Flood, lakes, discharge, FastScape, rivers, coupling |
| M6 | Biomes | Köppen, biomes, NPP, soils, satellite-style color |
| M7 | Explorer | Layers, inspector, labels and annotations, search, measure, 3D terrain, sun position |
| M8 | Export | All raster, vector, poster and `.world` exports, history animation |
| M9 | Recent epoch | Ice ages, floods, desertification, ENSO |
| M10 | Population | Low → Medium → High → Extreme, spawn placement, historical eras per tier |
| M11 | Web build | `worldcore` → WASM, `WasmEngine`, native/WASM hash parity, static deploy with COOP/COEP |
| M12 | Polish | Presets, Ultra quality, `co2Evolution: tectonic`, updater, code signing |
| Later | Other desktops | macOS and Linux builds (WKWebView / WebKitGTK testing, platform CI) |

---

## 13. Risks and mitigations

| Risk | Mitigation |
|---|---|
| The tectonic sim is complex and slow | Ship Quick tectonics in M2. Run the history at Draft resolution and upsample crust properties for higher-quality Phase F. |
| Cross-platform float drift (native OS libm, FMA, WASM) | `libm` only (lint enforced), no FMA, pinned target features, golden hashes on 3 OSes + wasm |
| History storage grows large (long runs, many forks) | Frames f16 + zstd compressed. Checkpoints sparse, with deterministic re-sim between them. A "prune branch" action. |
| Platform leaks block future macOS/Linux/web ports | Core-only determinism tests already run on Linux in CI. Platform code stays in `apps/desktop`. URLs go through `tileUrl()`. |
| Memory at Ultra | Memory-mapped fields, Tier A only for monthly fields, a quality gate based on available RAM |
| Climate looks "procedural" | Validated on a real Earth DEM fixture (ETOPO1, 0.5°): zonal T/P, regional seasonal cycles, Köppen shares and ice-sheet cover against observed climatologies (§6.6, `tests/earth_climate.rs`) |
| Generated worlds drift from Earth-like shape (e.g. "spaghetti" continents after > 1000 Myr) without anyone noticing | **Earth-likeness scorecard** (R7 + R1, `docs/scorecard.md`): about 40 metrics on finished worlds — hypsometry, landmass sizes and Korčák slope, distance to coast, coastline dimension, shelf width, relief by coast distance, Hack/Horton/sinuosity, lakes and endorheic share, Köppen/desert/dryland/ice shares, population clumping, landform count, and continent health over the plate history (crust area and drift, fragments, crust distance to margin). Shape references are computed from ETOPO1 sampled to the same mesh; the rest cite literature. `scorecard` example and ignored `tests/earth_scorecard.rs` (four seeds, fails on hard metrics only). Diagnostics only: output unchanged |
| Extreme population is slow | Bands on a coarsened graph, yearly steps only within the last N kyr, decadal before that |

---

## 14. Decisions log

| # | Question | Decision |
|---|---|---|
| 1 | Planet radius | Adjustable from 0.3 to 2.0 R⊕, default 1.0. Gravity is derived from density unless overridden. Physical scaling rules are in §3.1. |
| 2 | Starting-condition authoring | The user places **continental plate seeds** (position, size, craton age, optional drift), and oceanic plates are generated procedurally around them. Optional **human spawn points**. **Atmosphere inputs**: pressure, CO₂, CH₄, O₂, aerosols, optional tectonic carbon cycle. |
| 3 | Population fidelity | Four tiers: **Low, Medium, High, Extreme** (§6.10) |
| 4 | Desktop | **Tauri v2 desktop first.** The web build follows in M11 on the same core and UI. |
| 5 | Output ownership | **Generated worlds and all exports belong to the user.** No third-party data is used; everything is procedural. Dependencies are permissively licensed: Tauri (MIT/Apache-2.0), MapLibre GL JS (BSD-3-Clause), Rust crates (MIT/Apache). The label font is bundled under the SIL OFL (e.g. Noto Sans), with MapLibre glyph PBFs generated at build time. Name-generator corpora are original. Exported images carry no attribution requirement. |
| 6 | End-state targets | **Goal steering is dropped.** It is replaced by history replay: scrub, auto markers, finish world at any time, continue, fork (§6.3). |
| 7 | Name and license | **Terracana World Builder** (originally "Terraforge"; internal crate/package ids keep the `terraforge` prefix). Private for now: no license file, `"private": true` in package manifests, `publish = false` in crates. Project files use the `.terracana` extension (`.terraforge` still opens). |
| 8 | Platforms | **Windows x64 only for v1.** Web build in M11. macOS and Linux later. |
| 9 | Historical eras | A separate option (`population.eras`); its chronicle depth has its own setting (`chronicleDetail`, default = the population tier) (§6.10.1) |
| 10 | Updates | Tauri updater reading `latest.json` from **GitHub Releases**; CI builds and uploads signed update bundles on version tags. |
| 11 | Code signing | Signing hooks in the Windows build/CI driven by env vars (certificate thumbprint or Azure Trusted Signing). **Unsigned** until a certificate is provided. |
| 12 | Niche landforms | After the core pipeline: a sparse landforms stage (moraine islands à la Long Island, canyons à la Grand Canyon, glacial/fluvial/coastal features) between epoch and biomes. Each kind appears only where conditions justify it. |
| 13 | Climate validation data | The Earth validation test (§6.6) uses a public-domain NOAA ETOPO1 fixture (0.5°, 518 KB, test-only, never shipped or used by world generation) and observed reference numbers hard-coded with citations (NCEP/NCAR R1, GPCP v2.3, University of Delaware v5.01, Peel et al. 2007). |

### Remaining open questions
None blocking. (Eras are presented in the Chronicle panel, §7.5; design in `docs/design/chronicle.md`.)

---

## 15. References

- Cortial, Peytavie, Galin, Guérin. *Procedural Tectonic Planets.* CGF 2019.
- Braun, Willett. *A very efficient O(n), implicit and parallel method to solve the stream power equation.* Geomorphology 2013.
- Barnes, Lehman, Mulla. *Priority-Flood.* Computers & Geosciences 2014.
- Barnes, Callaghan, Wickert. *Computing water flow through complex landscapes – Part 3: Fill–Spill–Merge.* Earth Surface Dynamics 9, 2021.
- Génevaux et al. *Terrain Generation Using Procedural Models Based on Hydrology.* SIGGRAPH 2013.
- Cordonnier et al. *Large Scale Terrain Generation from Tectonic Uplift and Fluvial Erosion.* Eurographics 2016.
- Budyko 1969; Sellers 1969: energy balance climate models.
- Myhre et al. 1998: simplified greenhouse-gas radiative forcing expressions.
- Berger 1978: long-term variations of daily insolation.
- Parsons, Sclater 1977: ocean floor bathymetry vs. age.
- Walker, Hays, Kasting 1981: silicate-weathering feedback.
- Lieth 1975: Miami NPP model.
- Kottek et al. 2006: Köppen–Geiger rules.
- Stommel 1948: westward intensification.
- Fisher 1937; Kolmogorov–Petrovsky–Piskunov 1937: reaction–diffusion spread.
