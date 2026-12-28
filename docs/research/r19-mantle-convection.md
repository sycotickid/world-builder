# R19: degree-1 / degree-2 mantle mode for an emergent supercontinent cycle — design note

Status: implementation-ready design (Dec 2026). Branch `feature/r19-mantle-modes`,
`ENGINE_VERSION` 0.15.19. Effort M. It should come **after** R9 (swell field interface), R10
(kinematics diagnostics and speed caps) and R11 (plume generation zones), because it replaces
pieces of all three. Never merge; the owner reviews.

**R28 has replaced the Gathering phase and the switch between phases** (§3.1–3.3) with a one-sided flow of 5 cm/yr, stronger than the 1–3 cm/yr
asked here. Still open: the two-sided flow after assembly, the next supercontinent about 90° away (R28 gives a median of 120°), and §3.4. The reasons are in
`r28-continent-regathering.md` §5.3.

## 1. Problem
- Plate kinematics (`tectonics/sim.rs::update_kinematics`) add a per-plate "mantle drive": an
  Ornstein–Uhlenbeck random walk (`tau_d = 70 Myr`), redrawn at random reorganisations
  (`dt/110·√mh` global, `dt/300` per plate). Nothing gathers continents, so assemblies are chance
  events and dispersed fragments keep drifting.
- Dynamic topography (`surface.rs::blobs`) is 20 random blobs unrelated to the plates or to the
  plumes.
- Plume sites (`init.rs` hotspots) are random; R11 adds generation zones around seed-time LLSVP
  centres.
- The scorecard shows the consequence on some seeds: `crust_largest_share` 0.25 on kepler (a
  fragmented world), 0.94–0.99 on alpha and beta (one block holding almost everything) at 400 Myr.
  There is no cycle metric yet.

## 2. Physics
- **Mode switching.** Without a supercontinent, 3-D spherical convection with continents tends to
  **degree 1**: one upwelling hemisphere and one downwelling hemisphere, which gathers continents
  over the downwelling. Once a supercontinent exists, return flow under it gives **degree 2**: two
  antipodal upwellings (one under the supercontinent), which break it up. Zhong, Zhang, Li &
  Roberts 2007, *EPSL* 261:551,
  [doi:10.1016/j.epsl.2007.07.049](https://doi.org/10.1016/j.epsl.2007.07.049). Today's African
  and Pacific LLSVPs are read as the degree-2 legacy of Pangea.
- **Orthoversion.** Successive supercontinent centres (Nuna → Rodinia → Pangea) lie ≈ 88° and 87°
  apart: the successor forms in the subduction girdle around the predecessor's centroid. Mitchell,
  Kilian & Evans 2012, *Nature* 482:208,
  [doi:10.1038/nature10800](https://doi.org/10.1038/nature10800).
- **Period and tenure.** Cycle ≈ 400–700 Myr (estimates range from 300–500 to 500–700 Myr;
  Nance, Murphy & Santosh 2014, *Gondwana Res.* 25:4; tectonics.md §2.7). Pangea stayed assembled
  ≈ 100–150 Myr.
- **Insulation.** A supercontinent warms the mantle beneath by ≈ 100 K over ~100 Myr (Gurnis
  1988, *Nature* 332:695; Coltice et al. 2007, *Geology* 35:391 *(verify)*), which drives the
  degree-2 upwelling and the breakup.
- **Basal traction.** Plates are dragged toward downwellings by the large-scale flow; slab pull
  stays the main driver (Forsyth & Uyeda 1975), so the mantle term should be a bias of the order of
  1–3 cm/yr, as the current OU drive is.

## 3. Design

### 3.1 New module `crates/worldcore/src/tectonics/mantle.rs`
```rust
pub enum MantleMode { Gathering, Assembled, Dispersing }
pub struct MantleState {
    pub mode: MantleMode,
    pub since_myr: f64,       // time the mode started
    pub down: Vec3,           // degree-1 downwelling pole (Gathering)
    pub up: Vec3,             // degree-2 upwelling axis (Assembled / Dispersing)
    pub a1: f64, pub a2: f64, // amplitudes, relaxed toward their targets
    pub last_centroid: Option<Vec3>,
}
```
Stored as a field of `SimState` (cloned into checkpoints with the rest; no serialization needed,
since histories are recomputed). Initialised in `init.rs` from `Key(seed).derive("mantle")`.

Potential (dimensionless) at unit vector p:
`Φ(p) = a1 · (p · down) + a2 · P₂(p · up)` with `P₂(x) = (3x² − 1)/2`.
- Gathering: a1 → 1, a2 → 0. Downwelling where `p·down = 1`.
- Assembled: a1 → 0, a2 → −1 (upwellings at ±up, the ring at 90° is the downwelling girdle).
- Dispersing: a2 → −1, a1 ramps up toward the next `down`.
Amplitudes relax with τ = 60 Myr (`1 − e^(−dt/60)` via `crate::math`).

### 3.2 State machine (evaluated each step, cheap)
Inputs: the largest continental block's share of continental area and its centroid. Use the
continent-fix `tectonics/shape.rs` (`ShapeMetrics::largest_share`, fragments) or a connected
component pass over continental crust (labels in cell-id order).
- **Gathering → Assembled** when largest share ≥ 0.70 for ≥ 40 Myr. Set `up` = block centroid.
  Record `last_centroid`. Emit `EventKind::SupercontinentAssembled`.
- **Assembled → Dispersing** after an incubation of 80 + 60·u Myr (u from the hash keyed by the
  cycle index), the thermal-blanketing delay. While Dispersing the rift hazard in
  `rift_continent`/`plate_events` is multiplied by `1 + 2·max(0, P₂(p·up))` evaluated at the
  candidate block centroid (rifts open over the upwelling), on top of the continent fix's
  craton-aware block rifting.
- **Dispersing → Gathering** when largest share < 0.45 for ≥ 60 Myr. New `down` = the point on the
  girdle 90° from `last_centroid` that is closest to the area-weighted centroid of all continental
  crust projected onto that girdle (deterministic; falls back to a hashed girdle point if the
  projection is degenerate). This gives orthoversion by construction of the flow, while the actual
  assembly site still emerges from plate motions.

### 3.3 Plate drive (replaces the OU drive in `update_kinematics`)
Surface traction τ(p) = −∇ₛΦ (toward downwellings):
- degree 1: `∇ₛ(p·d) = d − (p·d)p`;
- degree 2: `∇ₛP₂(p·u) = 3(p·u)(u − (p·u)p)`.
Per plate, accumulate `T_p = Σ_c a_c · (p_c × τ(p_c))` in the existing per-cell loop (cell order),
then `drive_p = K_MANTLE · mh · T_p / drag_p`, with `K_MANTLE` set so a mid-sized plate gets
1.5–3 cm/yr (today's drive draws `cm(1.5 + 3u)·mh`). Keep a small OU residual (σ halved) so plates
are not perfectly deterministic followers. Random reorganisations become rarer (`dt/300`
global) because R10 triggers and mode switches now supply reorganisations; tag mode switches as
`Reorganisation` events.

### 3.4 Dynamic topography and plumes
- R9's `mantle_swell(st, t, p)` gains a long-wavelength term `A_DYN · (−Φ(p))` with A_DYN ≈ 600 m
  on ocean, through R9's lithosphere filter and mean removal. Keep R9's reduced blobs as the
  ~10³ km residual (Hoggard 2016), with amplitudes reduced by ≈ 30 % so the total stays within
  ±1 km.
- R11's `pgz_centres(st, t)` returns `±up` once the first assembly has happened (seed-time centres
  before that). New plumes then cluster around the latest degree-2 upwellings, as LLSVP margins.
- Blanketing (`update_blanket`) stays; it is the per-cell thermal memory under the supercontinent.

## 4. Determinism
- Mode thresholds use fixed-order area sums; labels in cell-id order; ties by cell id.
- Random parts (initial `down`, incubation delay, girdle fallback) are counter hashes keyed by the
  cycle index, never by step, so changing `dt` changes when a threshold is crossed only through the
  state itself.
- `crate::math` only (`P₂`, cross products, exp). Output changes: `ENGINE_VERSION` 0.15.19,
  re-bless goldens.

## 5. Metrics and targets
New history metrics in `HistoryTrace` (3000 Myr Draft runs):

| Metric id | Target |
|---|---|
| `supercontinent_count` (largest share ≥ 0.70 episodes, ≥ 40 Myr long) | 3–6 per 3 Gyr |
| `supercontinent_period_myr` (mean gap between assembly starts) | 400–700 |
| `supercontinent_tenure_myr` | 80–200 |
| `orthoversion_deg` (angle between successive centroids) | 90 ± 30 |

Existing metrics: `crust_largest_share` at a random end time ranges 0.3–0.95 (good band) on ≥ 3 of
4 seeds; `crust_fragments` 4–25; continent-health hard gates unchanged.

## 6. Tests
- Unit: traction of the degree-1 field points toward `down` everywhere except the poles;
  degree-2 traction converges on the girdle.
- Unit: the state machine on a scripted largest-share series switches modes at the right times.
- Ignored long tests (Draft, 3000 Myr, 2 seeds, ≈ 60 s each like `continent_shape`): §5 targets;
  `continent_shape` assertions still hold.
- Goldens, relief gate, 400 Myr scorecard.

## 7. Risks
- **Over-gathering:** a strong degree-1 bias can pin all continents in one block (alpha/beta
  already sit at 0.94–0.99). Start with K_MANTLE at the low end and tune on 4 seeds.
- **Collision thickening:** more collisions mean more thick belts; R6 (orogenic collapse) and the
  continent fix's idle-belt collapse must keep up. Check thickness clipping at 80 km.
- **Conflicts:** edits `update_kinematics` (R10), `surface.rs` swells (R9), plume sites (R11) and
  the rift hazard (continent fix). Stack the branch on R9/R10/R11 if they are still open, with the
  PR base set to the dependency branch, so the diff stays reviewable.
- **Same cycle on every seed:** randomise the thresholds ±10 % and the incubation per seed.
