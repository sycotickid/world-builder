import type { Map as MlMap, MapMouseEvent } from "maplibre-gl";
import { useEffect } from "react";
import { boundsOf, proposeRegion } from "../features/explore/regionDetail";
import { store, useStore } from "../store";
import type { Bounds } from "../store/types";
import { addLayerAt, ensureGeoJson, setGeoJson } from "./slots";

const SOURCE = "detail-regions";

/** Closed outline of a lat/lon box, densified so it follows parallels and meridians on the globe. */
export function boxRing(b: Bounds, steps = 16): [number, number][] {
  const [w, s, e, n] = b;
  const ring: [number, number][] = [];
  for (let i = 0; i < steps; i++) ring.push([w + ((e - w) * i) / steps, s]);
  for (let i = 0; i < steps; i++) ring.push([e, s + ((n - s) * i) / steps]);
  for (let i = 0; i < steps; i++) ring.push([e - ((e - w) * i) / steps, n]);
  for (let i = 0; i < steps; i++) ring.push([w, n - ((n - s) * i) / steps]);
  ring.push([w, s]);
  return ring;
}

function outline(b: Bounds, kind: string): GeoJSON.Feature {
  return { type: "Feature", properties: { kind }, geometry: { type: "LineString", coordinates: boxRing(b) } };
}

/**
 * High-detail areas on the map: dashed outlines of the current world's regions (solid once
 * ready), the proposed area, and the rectangle being dragged with the "detail-area" tool.
 * Drawing: press, drag and release; the area is then proposed to the engine for an estimate.
 */
export function RegionSync({ map }: { map: MlMap }) {
  const worldId = useStore((s) => s.world?.id);
  const regions = useStore((s) => s.detailRegions);
  const candidate = useStore((s) => s.regionCandidate);
  const drag = useStore((s) => s.regionDrag);
  const tool = useStore((s) => s.tool);

  useEffect(() => {
    ensureGeoJson(map, SOURCE);
    addLayerAt(
      map,
      {
        id: "detail-regions-ready",
        type: "line",
        source: SOURCE,
        filter: ["==", ["get", "kind"], "ready"],
        paint: { "line-color": "#f4d35e", "line-width": 2 },
      },
      "line",
    );
    addLayerAt(
      map,
      {
        id: "detail-regions-pending",
        type: "line",
        source: SOURCE,
        filter: ["!=", ["get", "kind"], "ready"],
        paint: { "line-color": ["match", ["get", "kind"], "candidate", "#ffffff", "#f4a259"], "line-width": 2, "line-dasharray": [3, 2] },
      },
      "line",
    );
  }, [map]);

  useEffect(() => {
    const features: GeoJSON.Feature[] = regions.filter((r) => r.worldId === worldId).map((r) => outline(r.bounds, r.state === "ready" ? "ready" : "solving"));
    if (candidate) features.push(outline(candidate.bounds, "candidate"));
    if (drag) features.push(outline(drag, "candidate"));
    setGeoJson(map, SOURCE, { type: "FeatureCollection", features });
  }, [map, worldId, regions, candidate, drag]);

  useEffect(() => {
    if (tool !== "detail-area") return;
    let start: [number, number] | null = null;
    const down = (e: MapMouseEvent) => {
      e.preventDefault();
      start = [e.lngLat.lng, e.lngLat.lat];
      map.dragPan.disable();
    };
    const move = (e: MapMouseEvent) => {
      if (!start) return;
      store().setMap({ regionDrag: boundsOf(start, [e.lngLat.lng, e.lngLat.lat]) });
    };
    const up = (e: MapMouseEvent) => {
      if (!start) return;
      const b = boundsOf(start, [e.lngLat.lng, e.lngLat.lat]);
      start = null;
      map.dragPan.enable();
      const s = store();
      s.setMap({ regionDrag: null });
      s.setTool("inspect");
      if (b[2] > b[0] && b[3] > b[1]) void proposeRegion(b);
    };
    map.on("mousedown", down);
    map.on("mousemove", move);
    map.on("mouseup", up);
    return () => {
      map.off("mousedown", down);
      map.off("mousemove", move);
      map.off("mouseup", up);
      map.dragPan.enable();
      store().setMap({ regionDrag: null });
    };
  }, [map, tool]);

  return null;
}
