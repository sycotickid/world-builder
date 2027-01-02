import type { DetailRegion } from "@terraforge/engine-api";
import type { Map as MlMap } from "maplibre-gl";
import { useEffect } from "react";
import { boundsOf, proposeRegion, refreshRegions } from "../features/explore/regionDetail";
import { store, useStore } from "../store";
import type { Bounds } from "../store/types";
import { fromMap } from "./mapCoords";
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

function outlineKind(state: DetailRegion["state"]): "ready" | "failed" | "solving" {
  if (state === "ready") return "ready";
  return state === "failed" || state === "outdated" ? "failed" : "solving";
}

/** Status poll while a region is solving (independent of the detail-relief setting and zoom). */
const REGION_POLL_MILLISECONDS = 1000;

/** How long after a drawing ends its trailing click is swallowed. */
const DRAW_CLICK_MILLISECONDS = 300;

/**
 * Swallows the click the browser sends after a mouse drag ends (before MapLibre's handler sees
 * it, which would inspect the point and leave the Layers panel). The listener lapses after a
 * moment, so a later genuine click still reaches the map when no trailing click comes.
 */
function swallowNextClick(target: HTMLElement): void {
  const swallow = (e: MouseEvent) => {
    e.stopImmediatePropagation();
    e.preventDefault();
    lapse();
  };
  const lapse = () => {
    window.clearTimeout(timer);
    target.removeEventListener("click", swallow, true);
  };
  target.addEventListener("click", swallow, true);
  const timer = window.setTimeout(lapse, DRAW_CLICK_MILLISECONDS);
}

/**
 * High-detail areas on the map: dashed outlines of the current world's regions (solid once
 * ready, dotted red when solving failed), the proposed area, and the rectangle being dragged with the "detail-area" tool.
 * Drawing: press, drag and release (mouse, pen or touch); the area is then proposed to the
 * engine for an estimate. Esc cancels the drawing wherever the focus is.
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
        filter: ["match", ["get", "kind"], ["candidate", "solving"], true, false],
        paint: { "line-color": ["match", ["get", "kind"], "candidate", "#ffffff", "#f4a259"], "line-width": 2, "line-dasharray": [3, 2] },
      },
      "line",
    );
    addLayerAt(
      map,
      {
        id: "detail-regions-failed",
        type: "line",
        source: SOURCE,
        filter: ["==", ["get", "kind"], "failed"],
        paint: { "line-color": "#e5534b", "line-width": 2, "line-dasharray": [1, 2] },
      },
      "line",
    );
  }, [map]);

  useEffect(() => {
    const features: GeoJSON.Feature[] = regions.filter((r) => r.worldId === worldId).map((r) => outline(r.bounds, outlineKind(r.state)));
    if (candidate) features.push(outline(candidate.bounds, "candidate"));
    if (drag) features.push(outline(drag, "candidate"));
    setGeoJson(map, SOURCE, { type: "FeatureCollection", features });
  }, [map, worldId, regions, candidate, drag]);

  const solving = regions.some((r) => r.state === "queued" || r.state === "solving");
  useEffect(() => {
    if (!solving) return;
    let inFlight = false;
    const poll = async () => {
      if (inFlight) return;
      inFlight = true;
      try {
        await refreshRegions();
      } finally {
        inFlight = false;
      }
    };
    const timer = window.setInterval(() => void poll(), REGION_POLL_MILLISECONDS);
    return () => window.clearInterval(timer);
  }, [solving]);

  useEffect(() => {
    const s = store();
    if (s.regionCandidate) s.setMap({ regionCandidate: null });
    // Opening or finishing a world brings its saved areas back, and can unload another one.
    if (worldId) void refreshRegions();
  }, [worldId]);

  useEffect(() => {
    if (tool !== "detail-area") return;
    const canvas = map.getCanvasContainer();
    let start: [number, number] | null = null;
    let pointer: number | null = null;
    const at = (e: PointerEvent): [number, number] => {
      const rect = canvas.getBoundingClientRect();
      const [lon, lat] = fromMap(map.unproject([e.clientX - rect.left, e.clientY - rect.top]));
      return [lon, Math.max(-89.9, Math.min(89.9, lat))];
    };
    const stop = () => {
      start = null;
      if (pointer !== null && canvas.hasPointerCapture?.(pointer)) canvas.releasePointerCapture(pointer);
      pointer = null;
      store().setMap({ regionDrag: null });
    };
    const down = (e: PointerEvent) => {
      if (e.button !== 0) return;
      e.preventDefault();
      e.stopPropagation();
      start = at(e);
      pointer = e.pointerId;
      canvas.setPointerCapture?.(e.pointerId);
    };
    const move = (e: PointerEvent) => {
      if (!start || e.pointerId !== pointer) return;
      store().setMap({ regionDrag: boundsOf(start, at(e)) });
    };
    const up = (e: PointerEvent) => {
      if (!start || e.pointerId !== pointer) return;
      const b = boundsOf(start, at(e));
      stop();
      swallowNextClick(canvas);
      store().setTool("inspect");
      if (b[2] > b[0] && b[3] > b[1]) void proposeRegion(b);
    };
    const key = (e: KeyboardEvent) => {
      if (e.key !== "Escape") return;
      e.preventDefault();
      stop();
      store().setTool("inspect");
    };
    map.dragPan.disable();
    map.touchZoomRotate.disable();
    const touchAction = canvas.style.touchAction;
    canvas.style.touchAction = "none";
    canvas.addEventListener("pointerdown", down, true);
    canvas.addEventListener("pointermove", move);
    canvas.addEventListener("pointerup", up);
    canvas.addEventListener("pointercancel", stop);
    window.addEventListener("keydown", key, true);
    return () => {
      canvas.removeEventListener("pointerdown", down, true);
      canvas.removeEventListener("pointermove", move);
      canvas.removeEventListener("pointerup", up);
      canvas.removeEventListener("pointercancel", stop);
      window.removeEventListener("keydown", key, true);
      map.dragPan.enable();
      map.touchZoomRotate.enable();
      canvas.style.touchAction = touchAction;
      store().setMap({ regionDrag: null });
    };
  }, [map, tool]);

  return null;
}
