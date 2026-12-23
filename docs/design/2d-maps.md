# 2D maps: equirectangular and Mercator

The map view offers "Globe | 2D map", and for the 2D map "Equirectangular | Mercator" (equirectangular first). Settings saved when Mercator was the only flat map keep working.

## What each map does

| | Equirectangular | Mercator |
|---|---|---|
| Latitudes | 90° N to 90° S | 85.05° N to 85.05° S (where the square ends) |
| Natural shape | 2:1 | 1:1 |
| Shape on screen | Fills the map area between 1.4:1 and 2.7:1; quiet margins beyond | The largest square that fits, centered, quiet margins |
| Fully zoomed out | The whole world once | The whole world once |
| East and west | Revolves without end | Revolves without end |
| North and south | Stops at the poles | Stops at the edges |

The same place never shows twice at once. Zooming out stops when the world is as wide as the map, and a turned or tilted view is held to a zoom and tilt at which one world still covers its far edge.

The map's box is plain CSS (container queries on `.map-area`), so it follows window resizes, the side panel, the timeline and the chronicle. Controls and the scale bar sit on the map itself.

## Trial: can MapLibre draw an equirectangular map?

MapLibre GL 5.24.2 has two projections, Mercator and globe, and no public way to add one. Options considered:

| Option | Finding |
|---|---|
| A custom projection through MapLibre internals, with today's Mercator tiles | The transform and projection classes are not exported: about 1000 lines to copy and keep in step. Mercator tiles stop at 85.05°, so the polar 5° would be missing or smeared. |
| Another map library for this view | Every layer, tool and label would exist twice. |
| **Keep MapLibre in Mercator, give it tiles and coordinates whose rows are linear in latitude** | Works with public APIs only. **Chosen.** |

That alone gives a 2:1 map. Filling windows of other shapes also needs taller or shorter rows, for which MapLibre has no setting:

| Option | Finding |
|---|---|
| Scale the canvas with CSS | Distorts labels and symbols; clicks land in the wrong place. |
| Render tiles for each window shape | Every tile again on each resize and each zoom step of the fade. |
| Patch the `maplibre-gl` package | Works, but every upgrade needs the patch redone by hand. |
| **Scale the camera matrices at run time** | One small hook (`map/stretch.ts`). No new tiles; labels keep their shape; picking stays exact. **Chosen.** |

## Approach

### Map latitudes

A true latitude φ is handed to MapLibre as the *map latitude* whose Mercator row is `0.5 − φ/360`. The poles land at ±66.513°, so the world takes up the middle half (rows 0.25 to 0.75) of MapLibre's square.

- `map/flatMaps.ts` holds the maths, free of MapLibre.
- `map/mapCoords.ts` is the one place where coordinates are converted (`toMap`, `fromMap`, `toMapData`). Everything outside `apps/ui/src/map` works in true longitude and latitude.
- `map/slots.ts` keeps the true GeoJSON of every source and converts it again when the projection changes.
- The engine renders tiles with the same rows for `?grid=equirectangular` (`worldcore::tile::TileGrid`): rasters, DEM and river tiles, with or without detail erosion. Without it, tiles are byte for byte what they were, so goldens and the engine version are unchanged.
- The Mercator map asks for `?grid=mercator`. The globe's tiles blend into one color per pole from 80.5° on, which gives the globe clean pole caps (SPEC §7.4) but would show as smeared bands along the top and bottom of a flat map. The Mercator grid has the same rows without that blend.
- MapLibre shades slopes and scales 3D terrain by the cosine of the latitude it knows. DEM tiles of the equirectangular grid therefore carry heights × sech φ (φ in radians), which cancels it.
- Each projection has its own tiles, so tiled sources of the other grids are handled *before* `setProjection`: MapLibre's image queue stalls when a source disappears just after it started reloading.
  - The globe and Mercator have the same rows, so between them loaded tiles stay on screen until the new ones have loaded. They are paused, which keeps them from reloading or asking for more.
  - Sources that are still loading are removed, and so is everything on a switch to or from equirectangular, whose rows differ. That map fills in as its tiles arrive. A picture of the last frame could cover the gap, but it would show the old projection while clicks and labels already belong to the new one.

### Stretch

At full view rows are scaled by `2 · height / width`. This eases (smoothstep) to 1 over two zoom levels, so shapes have their true equirectangular proportions once zoomed in.

`installStretch` wraps `_calcMatrices` of MapLibre's Mercator transform and scales the rows about the center in every matrix, forward and inverse. Drawing, tile choice, `project`, `unproject` and picking all read those matrices, so they agree. Lines are widened in map space, so `installEvenLineWidths` adds one factor to the line vertex shaders to take the stretch out again. Circles use viewport alignment.

These are MapLibre internals. `stretch.test.ts` checks the installed version for the names and shader patterns used, and `maplibre-gl` is pinned to that exact version, so an upgrade is a deliberate step that these tests guard.

### Limits

`map/flatCamera.ts` sets the limits through `setTransformConstrain`, `setMinZoom` and `setMaxPitch`. World copies stay on, which is what makes the map revolve. Turning a zoomed-out map zooms it in as far as needed; turning it back restores the zoom that was asked for. That zoom also survives a switch to the other 2D map. Zooming a turned map out to its limit asks for the whole world, because the wheel cannot ask for more. Switching between maps keeps the place, and a full view stays full, also when the window changes size.

### Longitudes

Clicks are wrapped to ±180°. While drawing or measuring, each new point continues from the one before, so a line crosses 180° the short way. The export crop is the view with its true extent. An export crop cannot cross 180°, so for a view that does, the export dialog offers the parts on each side. A view showing the whole world gives −180° to 180°, wherever it is centered.

### Scale bar

MapLibre's scale bar assumes Earth's radius and Mercator rows. `map/scaleBar.ts` measures along the middle of the map with the planet's own radius.

## Known limits

- An equirectangular map widens places near the poles; that is the projection. East–west slopes there are shaded as drawn, so weaker than on the globe.
- Between full view and two zoom levels in, the equirectangular map's proportions change slightly with zoom in windows that are not 2:1.
- Fully zoomed out a 2D map cannot be tilted, or turned without zooming in, because the view would then show some places twice. When tilted, background can show beyond the poles.
- With 3D terrain on, heights are scaled exactly at the center of the view only: MapLibre uses the ground scale of the center latitude for the whole view.
- With 3D terrain on, lines keep the stretch in their width while zoomed out.
