# 21: The missing SPEC layers: wind and currents, slope, watersheds, boundaries

**Perspectives:** CEO (proof of the simulation), Customer (Dev, Ana), Producer, PM R2-P10
**Impact:** high · **Effort:** M (6–9 days for all four) · **Tier:** Next

## Problem
SPEC §7.2 promises layers the app doesn't have. `apps/ui/src/lib/layers.ts` lists Terrain (hypsometric, steps), Geology (plates, crust, crust age), Climate (temperature, precipitation, insolation, Köppen, aridity, ice), Life, People and Debug. Missing:

| SPEC §7.2 | In the engine? | In the app? |
|---|---|---|
| Animated wind streamlines, jet streams | `windMonthly`, jets (§6.6) | no |
| Ocean currents | `oceanCurrent` field (§3.3), SST anomalies | no |
| Slope | derivable from DEM | no |
| Watersheds | `hydro.flow_to`, basins | no |
| Boundary types, hotspots | tectonic history | no (plates only) |
| Wetlands, floodplains | §6.7 derived | partly (vector toggles) |

These are the layers that *explain* the world: why the west coast is mild (a warm current), why the desert is there (a rain shadow under the trades), where the rivers drain. They are also the most shareable visuals for a simulation product (animated wind over a globe), and the Debug group still takes their place in the menu (round 1, proposal 07).

## Proposal
1. **Wind** (Climate group): animated particle streamlines on the globe and flat map, per month or annual, with jet streams drawn as bold ribbons. Toggle "Animate" (off under reduced motion; static arrows instead).
2. **Ocean currents** (Climate group): the same renderer over the sea, coloured warm/cold by the SST anomaly so warm boundary currents and cold upwelling show at a glance.
3. **Slope** (Terrain group): degrees, with a legend (0–2° flat, 2–8°, 8–16°, 16–30°, > 30°); detail-aware at deep zoom like elevation.
4. **Watersheds** (Water group): drainage basins as flat colours with basin outlines, largest basins labelled by their trunk river; endorheic basins hatched. Clicking a basin in inspect mode outlines it and shows area, mean runoff and outlet.
5. **Boundaries and hotspots** (Geology group): boundary type (convergent / divergent / transform) as coloured seams over plates, and hotspot markers.
6. Move the **Debug** group behind `?debug` (round 1, proposal 07).

```
Layers ▸ Climate
  ○ Temperature      ○ Precipitation   ○ Insolation
  ● Wind  [Jul ▾] [▶ animate]           ○ Ocean currents
  ○ Köppen  ○ Aridity  ○ Snow & ice
Legend ┌ Wind · July ───────────────┐
       │ ─── 2   ─── 8   ━━━ 15 m/s │
       │ ━━━ jet stream             │
       └────────────────────────────┘
```

## Implementation steps
1. **Vector field export (host, 2 days).** New `EngineAPI.vectorField(worldId, kind: "wind" | "current", month | "annual")` in `packages/engine-api/src/index.ts`, implemented in `crates/worldhost/src/api.rs`: return a regular lat/lon grid (for example 1° = 360 × 180 × 2 f32, about 0.5 MB) as raw bytes (desktop `Response`, web transferable). Pure function of the world; no engine output change.
2. **Particle renderer (UI, 3 days).** `apps/ui/src/map/flowLayer.ts`: a MapLibre custom layer (WebGL) advecting ~8–16 k particles on the GPU with a fading trail; projection-aware via MapLibre's custom-layer matrix (works on globe and mercator). Static arrow fallback for reduced motion and for exports.
3. **Slope (1 day).** New raster layer id `slope` in `worldcore::render` (pure function of the DEM sampler, including the detail cascade at deep zoom) and an entry in `LAYER_GROUPS`.
4. **Watersheds (2 days).** Render basin id → colour from `hydro.flow_to` roots (stable hash colour), outline where neighbours differ, hatch endorheic. Inspector: `CellInfo.basin { id, areaKm2, outlet, endorheic }`.
5. **Boundaries/hotspots (1 day).** Boundary type is already known per frame for history frames; render seams coloured by type and hotspot points as a GeoJSON source.
6. **Legends.** Each new layer gets a legend entry (proposal 03); the categorical ones register class lists.
7. **Exports.** Poster and colour-map exports gain these layers (static arrows for wind/currents). History animation export can include wind.
8. **SPEC.** Mark each §7.2 row as built as it lands.

## Acceptance criteria
- Every row in SPEC §7.2 has a working layer or an explicit "not yet" note in the SPEC.
- Wind animates at 60 fps on a mid-range laptop on the globe, and stops under `prefers-reduced-motion`.
- Watersheds and slope are byte-identical across reloads and between desktop and web (tile parity).
