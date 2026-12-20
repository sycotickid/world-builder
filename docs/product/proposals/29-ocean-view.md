# 29: An ocean view worth looking at

**Perspectives:** Marketing (the globe's other 70 %), Customer (map-makers, TTRPG sailors), PM · **Impact:** medium · **Effort:** S–M (3–5 days) · **Tier:** Later, with the ocean research release

## Problem
Oceans cover about 70 % of every world, and the ocean PRs (#6 shelves and sediment, #16 seafloor age, #12 plate speeds) make their floor realistic. The app shows oceans only as the dark end of "Hypsometric tint" and as "Crust age", with no legend, no shelf edge and no depth in plain words. The inspector does not name the feature under the cursor (shelf, slope, abyssal plain, trench, ridge). The research work is invisible.

## Users
Map-makers who want coastlines with shallow seas, TTRPG players planning sea routes, educators showing ridges and trenches.

## Sketch
- **Bathymetry look** for the elevation layer: shelf (0 to −130 m) in pale blue with a crisp shelf-break line, slope, abyss, trenches darkest, ridges picked out. One legend ([03](03-map-legend.md)) with named bands.
- **Seafloor age** as a renamed, legended "Crust age" over oceans: Myr bands, ridges young and bright, old basins dark.
- **Inspector**: "Continental shelf, 85 m deep" / "Abyssal plain, 4.9 km, seafloor 120 Myr old" / "Trench, 7.2 km".
- **Sea-level control** stays out of scope (it is a simulation input); show the history's sea level in [28](28-planet-vital-signs.md).

## Effort
S–M: a palette and legend (1–2 days), a feature classifier from depth, slope and boundary type (1–2 days, display-only), inspector rows and tests (1 day). No engine change, so no version bump.

## Risks
- Until #6 lands, shelves are not well formed and the view would show their absence; ship with release B.
- The classifier must be a pure function of the world to keep tiles deterministic and web/desktop parity intact.
- Ocean depth is still about 1 km too deep on all seeds; labels like "4.9 km" make that visible to experts.
