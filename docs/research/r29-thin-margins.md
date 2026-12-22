# R29: wide, thin continental margins

Status: research PR, never merged by an agent; the owner reviews. Branch
`feature/r29-thin-margins`, engine tag `0.16.7-r29` on master 0.16.7 (5490528).

## 1. Question

A gap of 0.4–0.8 km remains between the model's mean ocean depth and Earth's (4.39 km vs 3.69 km at
400 Myr, 8 seeds). R8 and R24 traced part of it to continental margins: rifted margins are too
narrow and too thick, so too little of the ocean lies on continental crust (Earth 17 %, Cogley
1984) and the continental slopes and rises are missing. This note sets what passive margins should
look like, finds why the model's margins are thick, changes the mechanism, and measures the effect
on margins, shelves, ocean depth and hypsometry.

## 2. What passive margins look like (primary literature)

### 2.1 Crustal structure across a rifted margin
Seismic refraction and drilling on the archetypal Atlantic margins (Iberia–Newfoundland,
mid-Norway–East Greenland, Angola–Brazil) show the same seaward succession of domains
(Péron-Pinvidic, Manatschal & Osmundsen 2013, *Mar. Petrol. Geol.* 43:21,
doi:10.1016/j.marpetgeo.2013.02.002; Sutra et al. 2013, *G³* 14:2575, doi:10.1002/ggge.20135):

| Domain | Crust thickness | Width | β (vs ≈ 35 km) |
|---|---|---|---|
| Proximal (rift basins, little thinning) | ≈ 30–35 km | 50–200 km | 1.0–1.2 |
| Necking zone | thins abruptly from ≈ 30–35 to ≈ 10 km | 50–100 km | 1.2–3.5 |
| Hyperextended (hyperthinned) | < 10 km, brittle throughout | 30–150 km | > 3.5 |
| Exhumed mantle / outer domain (magma-poor) | 0 (serpentinized mantle) | 0–150 km | ∞ |
| Magma-rich equivalent | 15–20 km of igneous crust (SDRs, high-velocity lower crust) | 50–150 km | – |

- Total width of thinned continental crust: ≈ 100–400 km per margin; conjugate pairs are often
  asymmetric (one wide, one narrow), which rift migration explains (Brune et al. 2014, *Nat.
  Commun.* 5:4014, doi:10.1038/ncomms5014).
- Iberia's hyperextended crust and exhumed mantle have stayed in place, continental, for
  ≈ 120 Myr since breakup (Whitmarsh, Manatschal & Minshull 2001, *Nature* 413:150,
  doi:10.1038/35093085). Thin stretched crust does not turn into ocean floor after rifting ends.
- Present-day passive margins total ≈ 105 000 km in length (Bradley 2008, *Earth-Sci. Rev.*
  91:1, doi:10.1016/j.earscirev.2008.08.001). At 100–400 km of thinned crust each, they cover
  ≈ 2–8 % of Earth's surface.
- Average continental crust is ≈ 41 km thick (shields and platforms 41–42 km, orogens 46 km,
  extended crust ≈ 30 km; Christensen & Mooney 1995, *JGR* 100:9761, doi:10.1029/95JB00259).

### 2.2 Subsidence through time (McKenzie 1978)
- Uniform stretching by β thins crust and lithosphere by 1/β (McKenzie 1978, *EPSL* 40:25,
  doi:10.1016/0012-821X(78)90071-7). The initial, fault-controlled subsidence depends on the
  crust/lithosphere ratio: for tc = 35 km, a = 125 km, β = 2 it is ≈ 2 km water-loaded.
- The hot lithosphere then cools: `S(t) = E₀ (β/π) sin(π/β) (1 − e^(−t/τ))`, with
  E₀ ≈ 3.2 km water-loaded and τ = a²/(π²κ) ≈ 50–63 Myr. β = 2 adds ≈ 2 km over 100–200 Myr; as
  β → ∞ it tends to E₀, the same as the ridge-to-old-floor subsidence of GDH1 (≈ 3 km), so the
  continental and oceanic thermal models meet at the continent–ocean transition.
- Sediment loading amplifies both by 2–3× (Steckler & Watts 1978, *EPSL* 41:1,
  doi:10.1016/0012-821X(78)90036-5): Atlantic margins carry 10–15 km of sediment on their
  thinned crust.
- Rifting that lasts longer than ≈ 20 Myr does part of the thermal subsidence during rifting
  (Jarvis & McKenzie 1980, *EPSL* 48:42).

### 2.3 Shelf, slope and shelf break
- Shelves are prograding sediment wedges, planed by waves and bevelled by glacio-eustatic swings.
  The shelf break sits at a remarkably uniform ≈ 120–200 m, global mean ≈ 130–140 m (Shepard 1963,
  *Submarine Geology*; Harris et al. 2014, *Mar. Geol.* 352:4, doi:10.1016/j.margeo.2014.01.011).
- Shelf ≈ 9 % of the ocean floor, slope ≈ 9 %, rise ≈ 4 % (Harris et al. 2014; values from
  secondary summaries, not re-verified against the paper's tables). Mean shelf width on passive
  margins ≈ 88 km, active ≈ 31 km.
- The shelf break usually lies over the necking zone: the shelf is built on thinned crust whose
  subsidence the sediment fills. The slope and rise stand on the hyperextended domain and the
  continent–ocean transition.
- On ETOPO1 sampled to the model's Standard mesh (≈ 56 km cells), the scorecard's geomorphic shelf
  (reached from the coast through seafloor dipping less than 0.3°) is 10.3 % of the ocean and its
  break lies at a median 418 m. The mesh smears the break over the upper slope, so the model is
  compared with that in-process reference, not with 130 m.

### 2.4 Target profile in the scorecard's bands
Distance inboard of the continent–ocean boundary on passive margins, mixing magma-poor and
magma-rich margins:

| Band | Earth crust thickness |
|---|---|
| 0–100 km | ≈ 8–15 km |
| 100–200 km | ≈ 20–27 km |
| 200–400 km | ≈ 30–34 km |
| 400–800 km | ≈ 35–41 km |

Width of passive-margin crust thinner than 30 km: ≈ 100–400 km; thinner than 20 km: ≈ 50–150 km.

## 3. Why the model's margins are thick

Measured on master 0.16.7 (scorecard diagnostics added in this branch, 8 seeds, 400 Myr): passive
margins are 24.7 km thick within 100 km of the ocean crust and 28.3 km at 100–200 km. Not one
seed has crust thinner than 20 km (width 0.06 km). The thinned zone (< 30 km) is 145 km wide.
Three rules in `tectonics/sim.rs` cause this:

1. **The margin profile.** `margin_target` sets the outer three Draft cells (≈ 120 km each) to 22 /
   28 / 31.5 km (R24), and the 2-cell margin strip relaxes to it in both directions within 18 Myr.
   Whatever rifting does, a margin is at 22 km after a few tens of Myr. The profile has no
   hyperextended domain.
2. **Thinned crust becomes ocean floor.** Any continental cell thinner than 18 km turned into new
   (age 0) oceanic crust, whether it was an active rift or a stable margin. Hyperextended crust
   cannot exist. This is why R24's attempt at a 14 km outer cell drowned the continents: each
   outer cell became ocean, the next cell became the outer cell and thinned in turn.
3. **One profile for every coast.** Active margins, built by arcs and accretion, get the same
   stretched profile as rifted ones.

The rift itself (`advect` gap cells, `Rift` crust thinning 1.5 km/Myr and rupturing below 18 km)
is not the cause: rift crust reaches the margin, then the relaxation in (1) resets it.

## 4. Change (physical, not tuned)

`tectonics/sim.rs`:
1. **Rifted margins keep stretched crust.** `margin_target(hops, craton, rifted)`: on a rifted
   (passive) margin the outer three cells are 12 / 24 / 31 km (`RIFTED_MARGIN_KM`). These come from
   §2.1, not from the model's output: the outer cell averages the hyperextended domain and the
   outer necking zone (β ≈ 3), the second the inner necking zone (β ≈ 1.5), the third the proximal
   margin (β ≈ 1.15). The values were fixed before any measurement and not adjusted after.
2. **Active margins keep the old ramp** (22 / 28 / 31.5 km). A coast is rifted when no trench lies
   within an arc's reach (the subduction hop field is unset); subduction erosion grinds forearcs
   down to the active profile, as before.
3. **Only rifts rupture.** `ruptured(ct, thick)`: crust becomes ocean floor only when it is `Rift`
   crust thinner than 18 km (`RUPTURE_KM`). Stretched crust of a stable margin stays continental
   however thin.
4. The initial continents are former rifted margins, so `init` uses the rifted profile.

No thermal state is added: a stretched margin subsides to its final isostatic depth at once. R21's
McKenzie thermal term (β and rift age per cell) is the follow-up that would make young margins
shallow and let them sink over ≈ 100 Myr (§7).

## 5. Results (8 seeds, Standard; master 0.16.7 → branch 0.16.7-r29)

Scorecard (`examples/scorecard`, Standard mesh, seeds terraforge, alpha, kepler, beta, gamma,
delta, omega, zeta). Earth values marked "mesh" are ETOPO1 sampled to the same mesh; "est." are
estimates from Cogley's 17 % (§7.2). The margin rows use passive margins only (more than 300 km
from a convergent boundary).

**400 Myr** (8-seed mean; range in brackets)

| Metric | Earth | master 0.16.7 | branch 0.16.7-r29 |
|---|---|---|---|
| R7 aggregate | – | 0.849 (0.696–0.904) | 0.842 (0.695–0.928) |
| hard failures (sum) | – | 0 | 0 |
| Mean ocean depth (m) | 3689 | 4386 (4068–4729) | 4262 (3584–4802) |
| Ridge datum depth (m) | ≈ 2600 | 3541 (3196–3918) | 3320 (2570–3793) |
| Depth over oceanic crust (m) | ≈ 4150 (est.) | 4828 (4365–5269) | 4658 (3766–5273) |
| Depth over continental crust (m) | ≈ 1400 (est.) | 725 (594–821) | 961 (668–1173) |
| Ocean on continental crust (%) | 17 | 10.6 (6.6–19.1) | 10.5 (5.7–13.7) |
| W₁ ocean hypsometry (m) | 0 | 712 (383–1040) | 720 (489–1113) |
| Land (%) | 29.1 | 27.2 (19.9–29.6) | 27.5 (24.6–32.1) |
| Mean land (m) | 790 | 815 (492–1024) | 922 (676–1379) |
| Land ≥ 1 km (%) | 25.5 | 27.2 (15.4–40.2) | 32.1 (17.3–62.8) |
| W₁ land hypsometry (m) | 0 | 189 (81–299) | 234 (83–588) |
| Shelf 0 to −200 m (% of surface) | 4.3 (mesh) | 3.05 (2.05–6.01) | 2.40 (1.77–3.08) |
| Shelf to the break (% of ocean) | 10.3 (mesh) | 7.6 (5.6–12.7) | 6.3 (4.8–7.5) |
| Shelf-break depth, median (m) | 418 (mesh); ≈ 130–140 true | 333 (251–436) | 337 (287–376) |
| Passive shelf width (km) | 88 | 59 (42–103) | 46 (31–62) |
| Margin crust 0–100 km (km) | ≈ 8–15 | 24.6 (23.8–26.0) | 18.7 (17.2–21.7) |
| Margin crust 100–200 km (km) | ≈ 20–27 | 28.3 (27.6–29.8) | 24.6 (22.7–27.9) |
| Margin crust 200–400 km (km) | ≈ 30–34 | 34.5 (33.3–36.2) | 32.7 (30.3–36.4) |
| Margin crust 400–800 km (km) | ≈ 35–41 | 39.1 (36.7–42.0) | 38.3 (36.4–40.1) |
| Margin surface 0–100 km (m) | ≈ −2000 to −4000 (slope, rise) | -1174 (-1675–-638) | -1647 (-2261–-637) |
| Margin surface 100–200 km (m) | – | -346 (-714–26) | -615 (-976–40) |
| Margin surface 200–400 km (m) | – | 339 (-73–559) | 291 (-67–760) |
| Width of crust < 30 km (km) | ≈ 100–400 | 145 (121–166) | 183 (121–245) |
| Width of crust < 20 km (km) | ≈ 50–150 | 0 (0–0) | 52 (33–62) |
| Continental crust (% of surface) | 41 | 34.9 (34.2–35.2) | 34.8 (34.3–35.2) |

**2000 Myr** (8-seed mean; range in brackets)

| Metric | Earth | master 0.16.7 | branch 0.16.7-r29 |
|---|---|---|---|
| R7 aggregate | – | 0.822 (0.738–0.903) | 0.822 (0.779–0.883) |
| hard failures (sum) | – | 0 | 0 |
| Mean ocean depth (m) | 3689 | 4372 (3977–4632) | 4193 (3529–4702) |
| Ridge datum depth (m) | ≈ 2600 | 3542 (3092–3977) | 3370 (2609–3884) |
| Depth over oceanic crust (m) | ≈ 4150 (est.) | 4832 (4345–5259) | 4660 (3782–5245) |
| Depth over continental crust (m) | ≈ 1400 (est.) | 672 (626–785) | 842 (636–970) |
| Ocean on continental crust (%) | 17 | 10.9 (5.5–14.0) | 12.0 (7.2–17.2) |
| W₁ ocean hypsometry (m) | 0 | 687 (289–943) | 642 (398–1013) |
| Land (%) | 29.1 | 27.1 (24.6–31.1) | 26.2 (22.0–30.0) |
| Mean land (m) | 790 | 890 (689–1264) | 953 (688–1301) |
| Land ≥ 1 km (%) | 25.5 | 31.4 (23.3–57.8) | 35.0 (18.7–60.8) |
| W₁ land hypsometry (m) | 0 | 156 (46–473) | 245 (74–518) |
| Shelf 0 to −200 m (% of surface) | 4.3 (mesh) | 3.32 (1.82–4.18) | 3.20 (2.47–4.34) |
| Shelf to the break (% of ocean) | 10.3 (mesh) | 8.4 (4.6–9.8) | 8.1 (6.5–11.3) |
| Shelf-break depth, median (m) | 418 (mesh); ≈ 130–140 true | 298 (236–354) | 320 (272–404) |
| Passive shelf width (km) | 88 | 54 (32–69) | 52 (32–71) |
| Margin crust 0–100 km (km) | ≈ 8–15 | 25.0 (24.0–26.5) | 18.6 (17.8–19.7) |
| Margin crust 100–200 km (km) | ≈ 20–27 | 28.9 (27.8–31.0) | 24.4 (22.8–25.4) |
| Margin crust 200–400 km (km) | ≈ 30–34 | 35.3 (33.6–37.9) | 32.9 (30.4–35.4) |
| Margin crust 400–800 km (km) | ≈ 35–41 | 40.0 (38.1–41.4) | 39.2 (36.9–42.9) |
| Margin surface 0–100 km (m) | ≈ −2000 to −4000 (slope, rise) | -903 (-1282–-479) | -1454 (-1916–-569) |
| Margin surface 100–200 km (m) | – | -140 (-383–191) | -498 (-878–76) |
| Margin surface 200–400 km (m) | – | 490 (294–870) | 337 (-53–803) |
| Width of crust < 30 km (km) | ≈ 100–400 | 141 (102–166) | 175 (155–195) |
| Width of crust < 20 km (km) | ≈ 50–150 | 0 (0–0) | 51 (41–58) |
| Continental crust (% of surface) | 41 | 34.9 (34.3–35.1) | 34.8 (34.3–35.1) |

**Relief gate** (`PREVIEW_TERRAIN_ONLY=1 examples/preview`, [profile] and [synth] lines; record
only). Band: coast 0–100 km 250–350 m, land ≥ 2000 m ≤ 15 %, peaks 6–9 km.

| Seed | coast 0–100 km (m) | land ≥ 2000 m | peak (km) |
|---|---|---|---|
| terraforge | 253 → 227 | 8.9 → 6.7 % | 7.16 → 8.41 |
| alpha | 372 → 311 | 15.3 → 13.0 % | 9.71 → 8.41 |
| kepler | 216 → 305 | 8.4 → 10.4 % | 7.32 → 7.51 |
| beta | 302 → 321 | 10.3 → 13.4 % | 7.70 → 8.17 |

Coast band: 2 → 3 of 4 seeds pass (terraforge now misses low, alpha and kepler now pass); alpha's
peak returns inside 9 km; land ≥ 2000 m passes everywhere.

**Long runs** (`examples/longrun`, Draft, 3 Gyr, every 100 Myr, means over 1–3 Gyr, 8 seeds):

| | master | branch |
|---|---|---|
| core share (mean / worst at 1, 2, 3 Gyr) | 0.725 / 0.695 | 0.720 / 0.704 |
| thin-strip share (mean / worst) | 0.038 / 0.042 | 0.039 / 0.042 |
| fatness | 0.520 | 0.525 |
| land | 25.8 % | 25.8 % |
| mean land (m) | 971 | 1088 |
| land ≥ 1 km | 32.9 % | 38.1 % |
| mean ocean depth (m) | 4144 | 4019 |

Continental shape does not change across seeds. `tests/continent_shape.rs` (terraforge only)
fails on the branch: its core share at 3 Gyr is 0.698 against the 0.70 floor (master 0.712). On
master, five of eight seeds would fail the same floor (alpha 0.671, kepler 0.694, gamma 0.649,
omega 0.674, zeta 0.690), so this is the realization changing, not a trend. The test is left as it
is for the owner (§7.4).

## 6. Variants tried

All on master 0.16.7, Standard, 400 Myr (4 seeds terraforge, alpha, kepler, beta unless noted).

| Variant | aggregate | mean depth (m) | land % | notes |
|---|---|---|---|---|
| master | 0.841 | 4464 | 26.3 | 4-seed reference |
| E1: 12 / 24 / 31 km on every coast, only rifts rupture | 0.860 | 4340 | 24.7 | active margins stretched too; unphysical for Andean margins |
| E2: E1 + area regulator counts crust by thickness (volume-equivalent area) | 0.777 | 4350 | 24.5 | crust grows to 37.6 % after the start; the conserved water floods land (kepler 16.8 %, a hard failure) |
| E4: E2 + a stretched ring added outboard of the starting continents (≈ 40 % crust, Cogley's 41 %) | 0.693 | 4455 | 23.0 | every interior cell moves one hop inland on the ramp and stands higher, so sea level climbs: ridge datum 3.8–4.1 km |
| **E3 = this branch:** rifted 12 / 24 / 31 km, active 22 / 28 / 31.5 km, only rifts rupture | 0.877 | 4426 | 25.8 | 8-seed results in §5 |
| B (8 seeds): rifted 16 / 26 / 31 km | see §7.3 | | | the weaker-stretching option for the owner |

E2 and E4 test the idea from R24 §8 that Earth's 41 % crust fraction "works" once margins are thin
and wide. With the ocean's water volume fixed at the start, adding continental area later raises
sea level (E2), and adding it at the start lifts the interiors on the hop-based ramp (E4). Neither
lowers the ocean. Both are rejected.

## 7. Findings and open items

### 7.1 Margins
- The model now has a hyperextended domain: ≈ 50 km of passive-margin crust thinner than 20 km
  (Earth ≈ 50–150 km; master had none), and the thinned zone widens from ≈ 145 to 175–185 km
  (Earth 100–400 km). Within 100 km of the ocean crust the crust is 18.6 km (master 24.6–25.0;
  Earth ≈ 8–15). The Standard terrain interpolates the 120 km Draft cells, which averages the
  12 km outer cell with its 24 km neighbour, so the measured band stays above the input profile.
- Margins sink accordingly: the outer 100 km stands at −1.5 to −1.6 km (was −0.9 to −1.2 km);
  Earth's slopes and rises over the same crust lie at ≈ −2 to −4 km. Continental crust under
  water is still air-loaded (150 m per km of crust instead of ≈ 220 m per km water-loaded), and no
  thermal subsidence follows breakup (§7.5), so the margins are still too shallow.

### 7.2 Ocean depth: the margins are not where most of the gap is
- Mean ocean depth falls 124 m at 400 Myr and 179 m at 2000 Myr (3 Gyr Draft runs: 125 m), and
  the ridge datum rises 170–220 m. Depth over continental crust rises from ≈ 0.7 to 0.85–0.96 km
  (Earth ≈ 1.4 km, estimated: 12 % of the surface at a shelf, slope and rise mix). Ocean on
  continental crust stays ≈ 10.5–12 % (Earth 17 %): the crust share is pinned at 35 %.
- Earth's ocean over oceanic crust is ≈ (3.69 − 0.17 × 1.4) / 0.83 ≈ 4.15 km deep. The model's is
  4.66 km on the branch (4.83 on master). With Earth's continental share and depth but the model's
  oceanic depth, mean depth would still be ≈ 4.1–4.25 km. **Most of the gap is over oceanic crust,
  and it comes from the ridge datum:** ridges stand 3.3–3.5 km below sea level (Earth ≈ 2.6 km).
- The ridge datum is set by the starting basins: the water volume is fixed at the start, so mean
  depth ≈ volume / ocean area all run long (≈ 4.46 km already at 10 Myr on terraforge, ridge datum
  3.08 km). The starting shoreline cuts the continents where the 30 % of the surface above it
  ends; that line lies on crust ≈ 35.5 km thick, ≈ 480 m above the isostatic datum. Thin margins
  change the depth only where the starting shoreline lies on the outer margin (delta, omega): there
  the deeper outer cells hold the water, sea level stands ≈ 500 m lower on the datum
  (`ridge_diag` omega: −566 → −1072 m at 50 Myr), the ridges come up to ≈ 2.6 km, and the
  continents stand ≈ 1.3 km high (land ≥ 1 km ≈ 60 %).
- **The invariant is the land-to-ridge offset** (mean land + ridge depth): master 4.36 km,
  branch 4.24 km, Earth 3.39 km. Margins move the ≈ 0.9 km excess between "ocean too deep" and
  "land too high"; they cannot remove it. Candidates for the excess: continental freeboard
  (continental columns ≈ 0.9 km too buoyant relative to ridges, or the hop ramp too thick
  inland), the missing oceanic plateaus and seamounts, air-loading of submerged crust and
  sediment, and dynamic topography (R9, in progress). A follow-up should measure the offset
  directly at t = 0 against Earth's continental crust–elevation relation (Christensen & Mooney
  1995: 41 km average crust).

### 7.3 Owner decision: how far rifted margins are stretched
The profile values are from the literature, but the literature spans magma-poor margins (crust to
≈ 0, exhumed mantle) and magma-rich ones (15–20 km of igneous crust at the transition). Two
choices, 8 seeds, Standard:

| 8-seed mean (400 / 2000 Myr) | Earth | master | **A: 12 / 24 / 31 (branch)** | B: 16 / 26 / 31 |
|---|---|---|---|---|
| R7 aggregate | – | 0.849 / 0.822 | 0.842 / 0.822 | 0.875 / 0.823 |
| Mean ocean depth (m) | 3689 | 4386 / 4372 | 4262 / 4193 | 4290 / 4260 |
| Ridge datum (m) | ≈ 2600 | 3541 / 3542 | 3320 / 3370 | 3459 / 3418 |
| Depth over continental crust (m) | ≈ 1400 | 725 / 672 | 961 / 842 | 849 / 758 |
| Mean land (m) | 790 | 815 / 890 | 922 / 953 | 849 / 928 |
| Land ≥ 1 km (%) | 25.5 | 27.2 / 31.4 | 32.1 / 35.0 | 30.1 / 33.8 |
| Passive shelf width (km) | 88 | 59 / 54 | 46 / 52 | 51 / 53 |
| Shelf 0 to −200 m (% of surface) | 4.3 | 3.05 / 3.32 | 2.40 / 3.20 | 2.71 / 3.32 |
| Margin crust 0–100 km (km) | ≈ 8–15 | 24.6 / 25.0 | 18.7 / 18.6 | 21.5 / 21.3 |
| Crust < 20 km, width (km) | ≈ 50–150 | 0 / 0 | 52 / 51 | 30 / 31 |
| Relief gate: coast band passes (of 4) | – | 2 | 3 | 1 |
| Relief gate: coast 0–100 km (m), t / a / k / b | 250–350 | 253 / 372 / 216 / 302 | 227 / 311 / 305 / 321 | 247 / 247 / 229 / 275 |
| Relief gate: peaks (km), max | 6–9 | 9.71 | 8.41 | 8.15 |

No hard failures in any column.

- **A (this branch, 12 / 24 / 31 km, magma-poor):** margins closest to Earth's structure,
  deepest margins, larger drop in ocean depth and ridge datum; costs land height (+107 m mean land
  at 400 Myr, land ≥ 1 km 32 %), shelf width (46 km passive vs master 59) and the aggregate
  (−0.007 at 400 Myr, equal at 2000).
- **B (16 / 26 / 31 km, a magma-poor/magma-rich average):** half the structural change and a
  smaller depth gain; the best aggregate at 400 Myr (equal at 2000) and smaller land and shelf
  costs, but only one of four seeds inside the relief gate's coast band (terraforge and alpha
  247 m, just below).
- Neither reaches Earth's ocean depth (§7.2). Recommendation: **A**, because it is the physically
  better-constrained structure and its costs come from the land-to-ridge offset, which a
  freeboard follow-up should fix anyway; choose B if the aggregate and the land metrics matter
  more until then.

### 7.4 Owner decision: the continent-shape test
`tests/continent_shape.rs` fails on the branch by 0.002 (core share 0.698 < 0.70 on terraforge at
3 Gyr). Over 8 seeds the shape statistics do not change (§5), and master would fail the same
floor on five seeds. Options: keep the test and look for another fix, or lower `CORE_MIN` to the
8-seed worst case (≈ 0.65) or test several seeds' mean. The branch leaves the test unchanged.

### 7.5 Follow-ups
- **R21 McKenzie thermal subsidence:** record β and rift age per cell so young margins stand
  high (hot) and sink over ≈ 100 Myr; that would trap sediment on young margins and build wider
  shelves (shelves narrow on this branch because the thin margins are deep from the start).
- **Water-loaded isostasy for submerged continental crust and sediment** (220 m per km of crust,
  0.44 per metre of sediment, instead of the air-loaded 150 m and 0.30).
- **Freeboard / land-to-ridge offset** (§7.2): the largest remaining ocean-depth term.
- **Volume-conserving rift necking:** stretching that widens the margin as it thins it (area ×
  β) needs the area regulator to count crust volume; E2 and E4 show that it must come with a
  sea-level treatment that does not flood the land.
