# R20: thin-plate flexure with a variable elastic thickness — design note

Status: implementation-ready design (Dec 2026). Branch `feature/r20-flexure`, `ENGINE_VERSION`
0.15.20. Effort L, priority P2. Do it last in this batch: it replaces the load smoothing in
`surface.rs::equilibrium`, which R9 also edits. Never merge; the owner reviews.

## 1. Problem
`surface.rs::equilibrium` approximates flexure by:
- a "load" = continental surface above 1100 m, smoothed by 4 neighbour-averaging passes, with
  `FLEX = 0.25` of the smoothed-minus-local deficit expressed as depression beside the load;
- volcanic piles smoothed the same way and compensated by `VOLC_COMP = 0.85`.
The width of the depression is set by the pass count and the mesh spacing, not by the lithosphere.
Foreland basins, peripheral bulges, island moats and the difference between stiff cratons and weak
orogens are therefore not physical.

## 2. Physics
- **Thin elastic plate** (Turcotte & Schubert, *Geodynamics*; Watts 2001, *Isostasy and Flexure of
  the Lithosphere*, CUP):
  `∇²(D ∇²w) + (ρm − ρ_infill)·g·w = q`, with flexural rigidity `D = E·Te³ / (12(1 − ν²))`,
  E ≈ 70 GPa, ν = 0.25.
- **Flexural parameter** α = (4D/(Δρ g))^(1/4). Computed for this note (Δρ g ≈ 8.8 × 10³ N/m³,
  sediment infill):

  | Te (km) | D (N·m) | α (km) |
  |---|---|---|
  | 10 | 6.4 × 10²¹ | ≈ 41 |
  | 25 | 1.0 × 10²³ | ≈ 82 |
  | 50 | 8.0 × 10²³ | ≈ 138 |
  | 80 | 3.3 × 10²⁴ | ≈ 196 |

  For a continuous plate the deflection first crosses zero at 3πα/4 ≈ 2.4 α and the forebulge
  peaks at πα ≈ 3.1 α from the load (Turcotte & Schubert), so ≈ 100–600 km for Te 10–80 km.
  Foreland basins are 100–300 km wide (DeCelles & Giles 1996, *Basin Res.* 8:105).
- **Te values.**
  - Oceanic: Te follows the 450 °C isotherm (300–600 °C range), Te ≈ 2.7·√age km at loading
    (Watts 2001).
  - Continental: 10–20 km for hot orogens and rifts, 30–50 km for stable platforms, 60–100 km for
    cratons (Burov & Diament 1995, *JGR* 100:3905; Pérez-Gussinyé & Watts 2005, *Nature* 436:381).

## 3. Resolution check (decides the design)
The history runs on the Draft mesh (≈ 110 km spacing). α is 0.4–1.8 cells. A flexural profile
needs α ≳ 1.5 Δx to be resolved, so on the history mesh flexure is only meaningful on cratons and
old oceanic plates; elsewhere it collapses to Airy. Consequences:
- The history solve is worth doing for stiff plates (foreland basins against cratons, bulges
  outboard of trenches, sag basins) and should **floor** α at 1.5 Δx where Te is smaller, i.e.
  accept that weak lithosphere is "Airy at mesh scale".
- Narrow loads (volcanic edifices, ≈ 50–100 km across) stay sub-grid: keep a sub-grid
  compensation share for piles narrower than α (the role `VOLC_COMP` plays today), computed from
  α instead of a constant.
- On Phase F (Standard, ≈ 55 km) α is 0.8–3.6 cells: a second, optional solve there would sharpen
  foreland basins in the finished map. Leave it out of this PR.

## 4. Design

### 4.1 New module `crates/worldcore/src/tectonics/flexure.rs`
- **Load** per cell, in Airy-equivalent terms so D → 0 reproduces today's local isostasy:
  `q_c = g·[ρc·ΔH_c + ρv·pile_c + ρs·sed_c]` where ΔH is the crust thickness anomaly relative to
  the reference column (the same anomaly `isostasy()` uses).
- **Solve** `L_D w + Δρ_c g w = q`, with `L_D w = ∇·∇(D ∇²w)` discretised as two applications of the
  finite-volume Laplacian on the Voronoi mesh: `(∇²f)_i = (1/A_i) Σ_j (ℓ_ij / d_ij)(f_j − f_i)`,
  where ℓ_ij is the Voronoi edge length and d_ij the centre distance (the mesh already provides
  circumcentres; `scorecard.rs` uses them for coastline length). D is applied cell-wise between the
  two Laplacians. The operator is symmetric positive definite.
- **Infill:** Δρ = ρm − ρs (2400) on continental cells, ρm − ρw (1030) on oceanic cells.
- **Surface:** `h_c = local_airy_c + (w_airy_c − w_c)` where `w_airy = q/(Δρ g)` is the local
  Airy deflection. As D → 0, `w → w_airy` and today's local equilibrium returns exactly.
- **Te field** from crust type and age: oceanic `2.7·√age` km (clamped 5–40); continental 40 km,
  craton 80, orogen and arc 15, rift 10; reduce by 30 % where `blanket` > 0.5 (warm mantle).
  Floor so α ≥ 1.5·Δx (see §3).
- **Solver:** preconditioned conjugate gradient, Jacobi preconditioner, **fixed 60 iterations**,
  f64, warm-started from the previous solve's w (stored in `SimState::flex_w`, cloned with
  checkpoints). Run every 5 history steps (≈ 10 Myr), reuse w in between.
- Replace `FLEX`, the 4-pass smoothing and `VOLC_COMP` in `equilibrium()`. Keep `VOLC_LIFT`.

### 4.2 Cost
Each CG iteration is two Laplacian applications (≈ 7 neighbours × 40 k cells) plus dot products:
≈ 10⁶ flops → 60 iterations ≈ 6 × 10⁷ flops, ≈ 20–50 ms per solve at Draft. Every 5 steps over a
400 Myr history (200 steps) adds ≈ 1–2 s; check against the history-stage budget.

## 5. Determinism
- Dot products and norms are summed sequentially in cell order (or with a fixed chunking whose
  partial sums are combined in chunk order); never rayon's float `sum()`.
- Fixed iteration count, so the result is a fixed function of the inputs. The warm start is part of
  the state, so it is reproducible across branches and checkpoints.
- No randomness. `crate::math` only (`sqrt`, powers via multiplication).
- Output changes: `ENGINE_VERSION` 0.15.20, re-bless goldens.

## 6. Metrics and targets
- New diagnostic `foreland_basin_width_km`: for convergent continental boundaries, distance from
  the belt crest to the forebulge (first local maximum of h outboard) along 20 sampled transects;
  target median 150–400 km on cratonic forelands.
- Scorecard: `relief_1km_pct`, `w1_land_m`, `land_above_*km_pct` stay within ±10 %; volcanic peaks
  stay 6–9 km (relief gate); `landforms_labelled` stays in band.
- Seamount moats: oceanic islands keep ≥ 70 % of their pile height above the surrounding floor.

## 7. Tests
- **Analytic line load:** on a synthetic uniform-Te plate (Te = 80 km so α ≈ 2 cells) a narrow
  ridge load gives w(x) ∝ e^(−x/α)(cos x/α + sin x/α) — check the first zero crossing and forebulge
  positions within one cell.
- **Airy limit:** with Te → 0 the surface equals today's `local_eq` to < 1 m.
- **Symmetry/determinism:** two runs bitwise equal; solve residual decreases monotonically.
- Goldens, relief gate, scorecard at 400 Myr.

## 8. Risks
- **Mesh resolution** (§3): most of the expected realism (foreland basins in front of young
  orogens) sits on weak lithosphere that Draft cannot resolve. Results may look like today's
  smoothing with more cost. Measure before tuning.
- **Coastal relief** near orogens changes (deeper forelands may flood). Relief gate.
- **Interplay with R9** (`equilibrium` edits) and R21 (thermal subsidence adds loads): take R20
  last and rebase onto whichever of them the owner has merged.
