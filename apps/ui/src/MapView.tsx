import maplibregl, { type Map as MlMap } from "maplibre-gl";
import { useEffect, useRef, useState } from "react";
import { engine } from "./engine";
import { useStore } from "./store";

const EMPTY_STYLE: maplibregl.StyleSpecification = {
  version: 8,
  projection: { type: "globe" },
  sources: {},
  layers: [{ id: "space", type: "background", paint: { "background-color": "#05060a" } }],
  sky: { "atmosphere-blend": ["interpolate", ["linear"], ["zoom"], 0, 1, 5, 1, 7, 0] },
};

/** Replaces a source (and re-adds the given layers) when its tile URL changes. */
function setRasterSource(map: MlMap, id: string, spec: maplibregl.SourceSpecification, layers: maplibregl.LayerSpecification[], before?: string) {
  for (const l of layers) if (map.getLayer(l.id)) map.removeLayer(l.id);
  if (map.getSource(id)) map.removeSource(id);
  map.addSource(id, spec);
  for (const l of layers) map.addLayer(l, before && map.getLayer(before) ? before : undefined);
}

export function MapView() {
  const container = useRef<HTMLDivElement>(null);
  const [map, setMap] = useState<MlMap | null>(null);
  const worldId = useStore((s) => s.worldId);
  const layer = useStore((s) => s.layer);
  const overlays = useStore((s) => s.overlays);

  useEffect(() => {
    if (!container.current) return;
    const m = new maplibregl.Map({
      container: container.current,
      style: EMPTY_STYLE,
      center: [0, 20],
      zoom: 1.6,
      attributionControl: false,
      maxPitch: 80,
    });
    m.addControl(new maplibregl.NavigationControl({ visualizePitch: true }), "top-right");
    m.addControl(new maplibregl.GlobeControl(), "top-right");
    m.addControl(new maplibregl.ScaleControl(), "bottom-right");
    m.on("load", () => setMap(m));
    return () => m.remove();
  }, []);

  // Base raster layer.
  useEffect(() => {
    if (!map) return;
    const tileLayer = worldId === "none" ? "test" : layer;
    setRasterSource(
      map,
      "base",
      { type: "raster", tiles: [engine.tileUrl(worldId, tileLayer)], tileSize: 256, maxzoom: 22 },
      [{ id: "base", type: "raster", source: "base", paint: { "raster-fade-duration": 0 } }],
      "hillshade",
    );
  }, [map, worldId, layer]);

  // Hillshade (bathymetric DEM) and 3D terrain (land DEM).
  useEffect(() => {
    if (!map) return;
    map.setTerrain(null);
    for (const id of ["hillshade"]) if (map.getLayer(id)) map.removeLayer(id);
    for (const id of ["dem", "dem-land"]) if (map.getSource(id)) map.removeSource(id);
    if (worldId === "none") return;
    const dem = (l: string): maplibregl.RasterDEMSourceSpecification => ({
      type: "raster-dem",
      tiles: [engine.tileUrl(worldId, l)],
      tileSize: 256,
      encoding: "terrarium",
      maxzoom: 12,
    });
    if (overlays.hillshade) {
      map.addSource("dem", dem("dem-bathy"));
      map.addLayer({
        id: "hillshade",
        type: "hillshade",
        source: "dem",
        paint: { "hillshade-exaggeration": 0.45, "hillshade-shadow-color": "#1a1410", "hillshade-highlight-color": "#fffaf0" },
      });
    }
    if (overlays.terrain3d) {
      map.addSource("dem-land", dem("dem"));
      map.setTerrain({ source: "dem-land", exaggeration: overlays.terrainExaggeration });
    }
  }, [map, worldId, overlays]);

  return <div ref={container} className="map" />;
}
