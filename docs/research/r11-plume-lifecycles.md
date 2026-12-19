# R11: plume lifecycles, generation zones and LIP cadence — design note

Status: implementation-ready design (Dec 2026). Branch `feature/r11-plume-lifecycles`,
`ENGINE_VERSION` 0.15.11. Effort S. It touches `tectonics/volcanism.rs` almost exclusively, so it
can run in parallel with everything else. Never merge; the owner reviews.

## 1. Problem
`tectonics/volcanism.rs::plumes(st)` builds the schedule from `st.hotspots` (`hotspot_count`,
≤ 64, placed at seed time in `init.rs`):
- 55 % of plumes are active before the history (born = −∞). The rest arrive at 30–370 Myr, each
  with a 4 Myr flood-basalt head (`HEAD_MYR`, `HEAD_R_KM = 1000`, `HEAD_RATE = 520 m/Myr`).
- Plumes never die. Strength is 0.5–1.5 (3×). Positions are uniform random and fixed.
- A 3 Gyr history therefore has ≈ 3–4 LIPs, all in the first 370 Myr, and the same hotspots for
  3 Gyr. Long histories get no traps or plateaus after 370 Myr, and the R13 carbon cycle (PR #2)
  gets no late LIP CO₂ pulses.

## 2. Physics
- **LIP cadence.** On average one LIP every ≈ 20 Myr; rate broadly constant back to 2.8 Ga, but
  clustered (most Phanerozoic LIPs formed at 150–50 Ma). Sources: Bryan & Ernst 2008, *Earth-Sci.
  Rev.* 86:175, [doi:10.1016/j.earscirev.2007.08.008](https://doi.org/10.1016/j.earscirev.2007.08.008)
  (definition: > 0.1 Mkm², > 0.1 Mkm³, > 75 % of the volume in 1–5 Myr pulses); Ernst 2014,
  *Large Igneous Provinces* (CUP); the ≈ 20 Myr figure is secondary (Nature news 2017; see
  volcanism.md §2.4).
- **Head size.** A plume head from the core–mantle boundary is ≈ 1000 km across and flattens to
  ≈ 2000 km beneath the lithosphere (Griffiths & Campbell 1990, *EPSL* 99:66). Volumes are
  10⁵–10⁷ km³ (Ontong Java at the top; Coffin & Eldholm 1994, *Rev. Geophys.* 32:1).
- **Tail flux.** 37 hotspots span ≈ 20× in buoyancy flux (Hawaii 8.7 Mg/s, Iceland 1.4 Mg/s,
  total ≈ 50 Mg/s; Sleep 1990, *JGR* 95:6715). One plume varies ≈ 20× over its life: Hawaii's
  supply was 0.010 km³/yr (Emperor, 45–80 Ma) and is 0.21 km³/yr today (Robinson & Eakins 2006,
  *JVGR*).
- **Counts.** 49 catalogued hotspots, 7 "primary" deep plumes (Courtillot et al. 2003, *EPSL*
  205:295). Target 7–15 active deep plumes.
- **Where.** Plume generation zones at the edges of the two antipodal LLSVPs (Burke et al. 2008,
  *EPSL* 265:49; Torsvik et al. 2010, *Nature* 466:352). Contested as a *unique* preference by
  Austermann et al. 2014 (GJI), so keep a random share.
- **Drift.** The Hawaiian plume moved south at ≈ 40–50 km/Myr until ≈ 47 Ma (O'Connor et al. 2013,
  *G³*). Typical drift is ≲ 1–2 cm/yr.
- **Lifetimes.** Hotspot tracks last ≈ 50–150 Myr, some > 100 Myr (Hawaii–Emperor ≥ 80 Myr;
  Kerguelen ≈ 120 Myr; Tristan ≈ 130 Myr since Paraná–Etendeka). Use 50–300 Myr, log-uniform.

## 3. Design (`crates/worldcore/src/tectonics/volcanism.rs`)

### 3.1 A pure, unbounded schedule
Keep the property that the schedule is a pure function of `st.dyn_seed` (no new state), so
history branches, checkpoints and `state_at` stay exact.

```rust
pub struct Plume {
    pub pos0: Vec3,        // site at birth (mantle frame)
    pub drift_axis: Vec3,  // slow drift
    pub drift_rad_per_myr: f64,
    pub born_myr: f64,     // -inf for the initial set
    pub life_myr: f64,
    pub strength: f64,     // log-uniform 0.2–4 (20×)
    pub index: u64,
}
```
- **Initial set:** `hotspot_count` plumes as today (positions from `init.rs`), born = −∞, each with
  a remaining life `u · life` so they die off through the run. No heads.
- **Births:** a Poisson process keyed **by plume index, not by step**, so the schedule does not
  depend on `dt` or quality:
  - `T_k = T_{k−1} + (−ln(1 − u_k)) · MEAN_INTERVAL_MYR`, with `MEAN_INTERVAL_MYR = 22`,
    `u_k = Key(dyn_seed).derive("plume-births").unit(k, 0, 0)`;
  - `ln` via `crate::math`.
  - To keep the count ≈ 7–15 at steady state: rate 1/22 × mean life ≈ 170 Myr ≈ 8, plus a decaying
    initial set.
- **Mantle heat and secular cooling:** thin the process (Lewis–Shedler). Accept birth k with
  probability `rate(t)/rate_max`, where `rate(t) = mantle_heat · vigour(t)` (the R17
  `secular::vigour` from PR #2 when that is merged; otherwise `mantle_heat` from the config, passed
  in `SimParams`). Thinning keeps the schedule a pure function of (seed, params, t).
- **Evaluation cost:** `plumes_active(st, p, t)` iterates k from 0 while `T_k ≤ t`, ≈ t/22 plumes
  (≈ 140 at 3 Gyr). It is called a few times per step; cache the vector per step in the caller if
  profiling shows it.

### 3.2 Positions: generation zones
- Two antipodal LLSVP centres `L, −L` from `Key(dyn_seed).derive("llsvp")`. When R19 lands, take
  them from its degree-2 upwellings instead (one function, `pgz_centres(st, t)`).
- 70 % of births: a point on the ring at angular radius `ρ = 28° ± 4°` around L or −L (random
  azimuth), jittered by ≤ 5°. 30 %: uniform on the sphere.
- Drift: a random axis and 0.2–1.5 cm/yr converted with `cm_per_yr_to_rad_per_myr`;
  `pos(t) = rotate(pos0, axis, ω · (t − born))`. Initial-set plumes drift from t = 0.

### 3.3 Flux through life
`envelope(age) = strength · smoothstep(0, 5, age) · (1 − smoothstep(0.6·life, life, age)) · pulse(age)`
- `pulse` is two hashed Gaussian bumps (amplitude 0.5–2, width 5–15 Myr) inside the life, which
  gives the ≈ 20× variation within one plume's life.
- **Head:** unchanged mechanics (`HEAD_MYR`, `HEAD_R_KM`, `HEAD_RATE`), scaled by `strength`
  (today it is scaled by 0.5–1.5). Head volume ≈ πR²/3 · 520 m/Myr · 4 Myr ≈ 2.2 × 10⁶ km³ at
  strength 1, so strengths 0.2–4 give 4 × 10⁵ – 9 × 10⁶ km³, inside the LIP range.
- **Tail:** `PLUME_RATE · envelope(age)`. The continental thickening in `sim.rs` (≈ l. 785,
  `active_hotspots`) uses the same envelope.

### 3.4 API compatibility
- `active_hotspots(st, t) -> Vec<Vec3>` keeps its signature (positions of plumes with
  envelope > 0.05). It is used by `sim.rs` (plume thickening) and `surface.rs::mantle_topo` (swells).
- Add `active_plumes(st, p, t) -> Vec<(Vec3, f64)>` with strength for R9's swell scaling.
- `Geology::hotspots` (finished map) = positions active at the end.
- Emit `EventKind::LargeIgneousProvince` (add the variant if it does not exist) at each head
  arrival, with lat/lon and plate. The chronicle and R13 can read it.

### 3.5 Config
No new user-facing fields. `hotspot_count` keeps its meaning (plumes active at the start). Mention
the new behaviour in SPEC §6.2 (volcanism) and the changelog.

## 4. Determinism
- Births use counter hashes keyed by plume index and channel; no RNG state; no dependence on `dt`.
- `crate::math` for `ln`, `exp` and rotations.
- Plume lists are built and iterated in index order. Head cells come from `cells_within` (already
  deterministic).
- Output changes: `ENGINE_VERSION` 0.15.11, re-bless goldens.

## 5. Metrics and targets
Add to `HistoryTrace` (from the event log and the schedule):

| Metric id | Target | Basis |
|---|---|---|
| `lip_per_100myr` | 3.5–6 | ≈ 1 per 20–25 Myr |
| `active_plumes_median` | 7–15 (× mantle_heat) | Courtillot 2003; Sleep 1990 |
| `lip_volume_span_decades` | ≥ 1.5 | 10⁵–10⁷ km³ |
| `pgz_head_share` | ≥ 0.6 | Torsvik 2010 |

Existing metrics: no scorecard metric should move beyond noise at 400 Myr (`landforms_labelled`
may gain traps/plateaus; check it stays 15–40).

## 6. Tests
- Schedule determinism: two calls give bitwise-equal lists; **dt independence**: the birth times
  and positions are identical for `dt = 1` and `dt = 2` histories.
- Over 3000 Myr: number of heads within the Poisson 99 % interval for rate 1/22 (≈ 110–165).
- Strength spread: max/min ≥ 15 over 200 draws.
- Active count at 1000, 2000, 3000 Myr in 5–18.
- The existing `plume_schedule_is_deterministic_and_staggered` and
  `magmatism_builds_piles_and_age_progressive_tracks` tests are updated, not deleted.
- Goldens; relief gate (volcanic peaks must stay ≤ 9 km).

## 7. Risks
- **R13 coupling (PR #2):** plume and flood-basalt CO₂ now arrives throughout the run. Recalibrate
  R13 `PLUME_REF`/outgassing references after both merge, and check that the CO₂ band (200–3000 ppm)
  holds.
- **Peaks:** strength 4 plumes build taller piles (`PILE_MAX = 7000` m caps them). Watch alpha's
  peak height (already near 9.9 km on the continent-fix branch).
- **Landform labels:** more traps and plateaus compete for the 30 labels.
- **Cost:** negligible, but `plumes()` is currently rebuilt on every call; a per-step cache avoids
  140 × k hash calls per lookup.
