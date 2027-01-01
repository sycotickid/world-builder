# How isostasy depends on gravity

**Recommendation:** count crust in true km and put gravity only on the thickness limits, set by force balance (option B below). Do it as a separate change after #43 and R9. Until then, leave the engine as it is; nothing here blocks either PR.

**Decision:** option B became a follow-up after R9 (#11) and #43. It is built on `feature/true-km-crust` (section 4); sections 1 to 3 describe the state before it.

## 1. Is "low-gravity crust is 1/g thicker" reasonable?
**Only for the strength limit of high plateaus, not for ordinary continents.**

- **The 1/g in `isostasy` is not wrong by itself.** Stored thickness is a load, so 150/g m per stored km is 150 m per true km at any gravity. The problem is what gets stored. Every planet starts with 35 km of load, which is 117 true km at 0.3 g.
- **Why ordinary crust shouldn't scale (my reasoning):** erosion and sea level hold continents near the sea surface. Buoyancy and ocean depth don't depend on gravity, so neither should the thickness of a continent at sea level.
- **Weak outside support:** InSight studies put Mars's mean crust at 24–72 km (search summaries, papers not read). Our rule gives 92 km at Mars's gravity.
- **The proportions break.** Starting highlands and thinned margins are stretched by 1/g, while the step from ocean to continent stays fixed.

R9's code at 30 Myr, `basalt1–16` and `gneiss1–16` (± one standard error):

| | 1 g | 0.3 g today | 0.3 g, true km |
|---|---|---|---|
| Worlds with the sea below a new ridge crest | 0 of 32 | **8 of 32** | 0 of 32 |
| Sea level above ridge crest (m) | 2384 ± 69 | 1234 ± 205 | 2384 ± 69 |
| Median ocean depth (m) | 4917 ± 75 | 3730 ± 212 | 4917 ± 75 |
| Continental crust below the median ocean floor | 0 % | **5.2 %** | 0 % |
| Mean land height (m) | 902 ± 30 | 2653 ± 79 | 901 ± 30 |

The fault is there at t = 0 (also 8 of 32), so it comes from the starting crust. R9 only exposes it. In a separate set of 6 seeds, no world had it from 200 to 400 Myr.

## 2. Are 19 km peaks and 16 % of land above 5 km more than 1/g predicts?
**No, not more than 1/g.** But 1/g is the generous version of strength scaling.

#43's code, mean of 200, 300 and 400 Myr, `slate1–6`:

| | 1 g | 0.3 g, Earth's radius | radius 0.3 |
|---|---|---|---|
| Highest cell (km) | 5.5 ± 0.1 | 17.0 ± 0.5 | 14.1 ± 0.7 |
| The same times gravity | 5.5 | 5.1 | 4.2 |
| Land above 5 km | 0.1 % | 10.2 ± 1.2 % | 11.8 ± 0.9 % |

- **The fair comparison** for land above 5 km at 0.3 g is Earth's land above 1.5 km: 13.3 ± 1.0 %.
- **Force balance gives less.** If plates push with the same force per length, t² − 35² goes with 1/g. The limit at 0.3 g is then 106 km instead of 135, and a plateau stands about 11 km high instead of 15.
- **Limit of this check:** these are heights on the history mesh. #43's 19 km and 16 % come from finished worlds, which I did not rebuild.

## 3. Options

- **A:** leave as is.
- **B:** true km everywhere, with thickness limits from force balance. Swells and blanketing are no longer divided by g.
- **C:** as B, but the thickness allowed above 35 km goes with 1/g.
- **D:** as A, but the step from ridge crest to continent is stretched by 1/g too.

A, B and C on #43's code and D on R9's, `slate1–6`, 200–400 Myr. For comparison, 1 g gives a highest cell of 5.5 km with #43 and 4.5 km with R9.

| | g | A | B | C | D (R9) |
|---|---|---|---|---|---|
| Highest cell (km) | 0.3 | 17.0 | 10.0 | 13.5 | 13.5 |
| | 0.5 | 10.2 | 7.6 | 8.9 | 8.5 |
| | 2 | 3.1 | 4.1 | 3.7 | 3.5 |
| Land above 5 km (%) | 0.3 | 10.2 | 3.2 | 3.3 | 5.2 |
| | 0.5 | 6.6 | 2.5 | 2.9 | 2.0 |
| Mean land height (m; 1 g: 816, R9 597) | 0.3 | 2396 | 968 | 999 | 1899 |
| | 2 | 458 | 741 | 707 | 410 |
| Median ocean depth (km; 1 g: 5.1) | 0.3 | 4.4 | 5.1 | 5.1 | **11.3** |
| | 2 | 5.2 | 5.1 | 5.1 | **3.8** |
| Land share (%; 1 g: 24.1, R9 23.5) | 0.3 | 24.4 | 24.0 | 23.4 | 25.1 |
| | 2 | 22.8 | 23.7 | 24.2 | **17.3** |

- **B** repairs margins, sea level and ocean depth, and low-gravity mountains still stand higher than Earth's.
- **C** repairs the same things. It differs from B mainly in the highest peaks. Choosing between them is a judgment about strength, not something these runs decide.
- **D** is out: its oceans are 11 km deep at 0.3 g, and land shrinks to 17 % at 2 g.
- **A** is defensible for now. Its main faults are at 0.3 g; at 0.5 g no margin crust lay below the median ocean floor and no sea lay below the ridge crests.

**What B would cost**
- **It needs #43 first.** On R9's code, B's highest cell is 4.4 km at 0.3 g and 2.7 km at radius 0.3, against 4.5 km on Earth. Convergence there builds too little crust to reach the limit.
- **Small planets lose most of their high land.** With #43 at radius 0.3, the highest cell falls from 14.1 to 5.7 km and land above 5 km from 11.8 to 0.6 %. The owner should see that before deciding.
- **Heavy planets get higher land:** at 2 g, land above 2.5 km rises from 0.3 to 4.1 %.
- **Tests that encode load units would fail** and need the owner's decision: groups in `sim.rs`, `volcanism.rs`, `units.rs` and `surface.rs`. (Done: 11 tests have new expected values, approved by the owner.)
- **`terrain.rs` still assumes heights go with 1/g.** I did not change or test that, nor any finished world.
- **Earth gravity:** the scratch versions of B and C matched A in every printed figure, but on one seed at 200 Myr. The golden tests were not run.

## 4. Option B as built
- **Units:** crust is true km everywhere. Gravity appears in two places (`tectonics/units.rs`): `thickness_limit` for foundering, collapse and the thickest crust, and `same_pressure` for cover that turns to rock.
- **Foundering** is set by pressure in nature (eclogite), which would put it at 173 km at 0.3 g and at normal thickness at 2 g. That rule was tried: no figure moves by as much as two standard errors, so it follows the same rule as the other limits.
- **What the limits assume:** plates push equally hard on every planet. If the push grew with gravity, as it would if slabs of the same size drove it, the limits would not depend on gravity. If the strength of rock were fixed instead, the thickness above normal crust would go with 1/g (option C). The rule used lies between.
- **A possible counter-view, not checked:** according to a search summary, the introduction of Cowan & Abbot (2014, *Water cycling between ocean and mantle*) says that strong gravity makes ocean basins shallower. Here their depth does not depend on gravity. The paper itself was not read, so how it gets there is open.
- **Ocean crust** stays 7 km thick at every gravity. How much melt a mantle gives under another gravity is not modeled.
- **Finished terrain:** hills, ridges, mesas and rift blocks no longer grow with 1/g; ridges already follow the simulated height. The soft ceiling of 6 km goes with the highest plateau (14 km at 0.3 g).
- **Finished stages, region detail and exports** read heights only, or compare thickness with true km (calderas need 30 km), and needed no change.
- **Known limit:** a history frame stores thickness in one byte (up to 255 km), which only planets below about 0.08 g exceed.

New seeds `walnut1–6`, history mesh, mean of 200, 300 and 400 Myr, ± one standard error; 1 g is identical before and after.

| | | land (%) | mean land height (m) | highest cell (km) | land above 5 km (%) | median ocean depth (km) | lowest sea level above ridge crests (m) |
|---|---|---|---|---|---|---|---|
| 1 g | | 23.4 ± 1.3 | 728 ± 56 | 5.2 ± 0.1 | 0.04 | 5.0 | 2282 |
| 0.3 g | before | 25.1 ± 1.3 | 2070 ± 167 | 15.9 ± 0.4 | 7.8 ± 0.9 | 4.3 | 177 |
| | after | 23.2 ± 1.7 | 912 ± 70 | 10.5 ± 0.1 | 4.2 ± 0.9 | 5.1 | 2335 |
| 0.5 g | before | 24.6 ± 1.3 | 1383 ± 118 | 9.8 ± 0.3 | 6.4 ± 0.7 | 4.7 | 1481 |
| | after | 23.5 ± 1.6 | 893 ± 64 | 7.8 ± 0.1 | 4.3 ± 0.8 | 5.1 | 2247 |
| 2 g | before | 21.5 ± 2.2 | 470 ± 29 | 3.0 ± 0.1 | 0 | 5.2 | 2598 |
| | after | 24.7 ± 1.1 | 622 ± 71 | 3.8 ± 0.2 | 0 | 5.0 | 2231 |
| radius 0.3 | before | 27.3 ± 1.7 | 2339 ± 170 | 13.9 ± 0.8 | 10.4 ± 1.4 | 4.3 | 552 |
| | after | 26.0 ± 1.0 | 885 ± 92 | 7.0 ± 0.6 | 1.6 ± 0.9 | 5.1 | 2456 |
| radius 0.5 | before | 25.0 ± 1.5 | 1472 ± 158 | 9.0 ± 0.6 | 4.8 ± 0.7 | 4.7 | 1405 |
| | after | 24.3 ± 1.5 | 777 ± 66 | 7.1 ± 0.3 | 1.4 ± 0.4 | 5.0 | 2338 |
| radius 2 | before | 22.5 ± 1.1 | 402 ± 28 | 3.5 ± 0.2 | 0 | 5.3 | 2800 |
| | after | 24.4 ± 0.9 | 601 ± 75 | 4.0 ± 0.2 | 0 | 5.1 | 2351 |

**Small planets vary by seed set.** Land above 5 km (%) after the change, ± one standard error; the other two sets come from an independent review:

| | `walnut1–6` | second set | third set |
|---|---|---|---|
| radius 0.3 | 1.6 ± 0.9 | 3.0 ± 0.8 | 1.3 ± 0.3 |
| radius 0.5 | 1.4 ± 0.4 | 3.6 ± 0.6 | 2.1 ± 0.3 |

Continental crust below the median ocean floor reached 5.9 % at 0.3 g and 7.8 % at radius 0.3 in the worst world before, and at most 0.01 % after. Finished Draft worlds (two seeds) have their highest cell at 14.4 km at 0.3 g (20.8 before), 10.4 km at 0.5 g (12.5), 6.7 km at 1 g, 4.5 km at 2 g (3.3) and 10.5 km at radius 0.3 (14.9).

**Worlds with strong gravity get colder and icier.** Finished Draft worlds at 400 Myr from an independent review (`opal1–2`, `beryl1–4`), before → after, with the paired change ± one standard error:

| | before → after | change |
|---|---|---|
| 2 g, six seeds: ice (% of land) | 20.7 → 31.8 | +11 ± 5, more in 4 of 6 |
| mean temperature (°C) | 13.2 → 11.5 | −1.7 ± 0.7 |
| population (billion) | 11.5 → 6.5 | −5.0 ± 1.4 |
| mean land height (m) | 466 → 775 | +308 ± 37 |
| 3 g, two seeds: ice (% of land) | 26.8 → 44.9 and 29.1 → 48.4 | |

The likely cause is that land stands higher while air cools faster with height under strong gravity. It was not isolated.

**Region detail and exports** at the highest peak of one finished Standard world (`walnut1`, 400 Myr, 0.16.26 → now). No run gave a value
that is not finite, and the exported heights agree with region detail. At 1 g the exported map is byte-identical.

| | highest cell (m) | highest point, 1 km per pixel (m) | the same at 0.25 km (m) | relief over 10 km (m) | deepest and highest value of a world heightmap (m) |
|---|---|---|---|---|---|
| 0.3 g | 20,451 → 13,511 | 22,979 → 15,192 | 23,769 → 14,050 | 2,481 → 2,182 | −11,508, 20,024 → −10,512, 13,582 |
| 2 g | 3,300 → 4,422 | 4,050 → 5,321 | 4,075 → 5,504 | 758 → 1,005 | −10,785, 3,236 → −10,962, 4,403 |

On the exported map at 0.3 g the slopes at the peak were cut off by straight cliffs before; now they show ridges and valleys.

## 5. Does very thick crust stand too high?
**No. The peaks above 6 km come from the mountain texture of the finished terrain, not from the crust.** The engine's isostasy stays as it is.

**Thickness and height.** History mesh at 1 g, `slate1–6`, 200, 300 and 400 Myr. Height is above sea level, and includes sediment, swells and flexure:

| Crust (km) | 40–45 | 45–50 | 50–55 | 55–60 | 60–65 | 65–70 |
|---|---|---|---|---|---|---|
| Mean height (km) | 1.2 | 1.9 | 2.7 | 3.4 | 4.3 | 4.6 |

- **Tibet:** about 5 km high (reviews give 4 to 5) on 65 ± 5 km of crust in the center and 70 to 80 km elsewhere.
- **Altiplano:** about 3.5 km high on 60 to 70 km.
- **The model lies between them.** Its crust of 63.4 km stands at 4.3 km, not 6.5.
- **Denser roots exist:** gravity models need partly eclogitized lower crust under southern Tibet, and the Altiplano is said to stand 1 to 2 km lower than Airy isostasy predicts, because of dense mantle below it. Warm mantle pushes the other way (about 1 km estimated for the Altiplano). The two plateaus differ by 1.5 km at similar thickness, so they give no reason for a correction in one direction.
- **Read:** only search summaries of these papers. The sites that hold the full texts were not reachable, so check the figures before relying on them.

**Where the height comes from.** Finished Standard worlds, `walnut1–8`, 400 Myr, against ETOPO1 on the same meshes:

| | Earth | simulated surface | finished world | finished, ridge texture off |
|---|---|---|---|---|
| Highest cell (km) | 5.5 | 4.9 ± 0.1 | 6.7 ± 0.1 | 5.8 ± 0.2 |
| Highest ground after smoothing (km) | 5.2 | 4.6 | 4.9 | 4.9 |
| Cell-to-cell relief on ground above 4 km (m) | 229 | 147 | 579 | 257 |
| The same at 3 to 4 km (m) | 260 | 398 | 698 | 436 |

- The highest finished cell stands on 63.6 km of crust, at 4.4 km in the simulated surface. The texture lifts it to 7.2 km, and erosion lowers it to 6.7 km.
- **Caveat:** ETOPO1 is sampled at 0.5°, close to the cell size, which may smooth Earth's relief a little.
- **Proposal:** a separate change that sets the strength of the ridge texture in `terrain.rs` from Earth's cell-to-cell relief at each height. The part at 2 to 4 km is already too rough in the simulated surface, which that change cannot mend.

## Method of sections 1 to 3
- Scratch builds on master 2dac2a8, R9 de057e0 and #43 6632080, with the option chosen at run time. Draft mesh.
- The criteria were written before the runs. Clean separate builds reproduced six runs of the main batch byte for byte.
- One follow-up set of six runs was discarded because it had used the wrong binary.
