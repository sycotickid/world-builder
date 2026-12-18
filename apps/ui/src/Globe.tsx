import maplibregl from "maplibre-gl";
import { useEffect, useRef } from "react";

interface GlobeProps {
  /** XYZ raster tile template served by the engine. */
  tileUrl: string;
}

export function Globe({ tileUrl }: GlobeProps) {
  const container = useRef<HTMLDivElement>(null);

  useEffect(() => {
    if (!container.current) return;
    const map = new maplibregl.Map({
      container: container.current,
      center: [0, 20],
      zoom: 1.6,
      attributionControl: false,
      style: {
        version: 8,
        projection: { type: "globe" },
        sources: {
          world: { type: "raster", tiles: [tileUrl], tileSize: 256, maxzoom: 22 },
        },
        layers: [
          { id: "space", type: "background", paint: { "background-color": "#05060a" } },
          { id: "world", type: "raster", source: "world" },
        ],
        sky: { "atmosphere-blend": ["interpolate", ["linear"], ["zoom"], 0, 1, 5, 1, 7, 0] },
      },
    });
    map.addControl(new maplibregl.NavigationControl({ visualizePitch: true }), "top-right");
    map.addControl(new maplibregl.GlobeControl(), "top-right");
    map.addControl(new maplibregl.ScaleControl(), "bottom-left");
    return () => map.remove();
  }, [tileUrl]);

  return <div ref={container} className="globe" />;
}
