# How isostasy depends on gravity

**Recommendation:** count crust in true km and put gravity only on the thickness limits, set by force balance (option B below). Do it as a separate change after #43 and R9. Until then, leave the engine as it is; nothing here blocks either PR.

**Decision:** option B becomes a follow-up after R9 (#11) and #43. The engine is unchanged by this note.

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
- **Tests that encode load units would fail** and need the owner's decision: groups in `sim.rs`, `volcanism.rs`, `units.rs` and `surface.rs`.
- **`terrain.rs` still assumes heights go with 1/g.** I did not change or test that, nor any finished world.
- **Earth gravity:** the scratch versions of B and C matched A in every printed figure, but on one seed at 200 Myr. The golden tests were not run.

## Method
- Scratch builds on master 2dac2a8, R9 de057e0 and #43 6632080, with the option chosen at run time. Draft mesh.
- The criteria were written before the runs. Clean separate builds reproduced six runs of the main batch byte for byte.
- One follow-up set of six runs was discarded because it had used the wrong binary.
