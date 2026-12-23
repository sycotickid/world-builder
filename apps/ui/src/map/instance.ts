import type { Map as MlMap } from "maplibre-gl";
import { wrapLon } from "../lib/geo";
import { frameBox } from "./flatMaps";
import { fromMap, isFlat, shownProjection, toMap } from "./mapCoords";

let current: MlMap | null = null;

/** The single MapLibre instance (set by MapView once the style has loaded). */
export function getMap(): MlMap | null {
  return current;
}

export function setMapInstance(m: MlMap | null): void {
  current = m;
}

/** Edges of the view, unwrapped: west < east, which may lie beyond ±180. */
function viewEdges(): { west: number; south: number; east: number; north: number } | null {
  const b = current?.getBounds();
  if (!b) return null;
  const [west, south] = fromMap({ lng: b.getWest(), lat: b.getSouth() });
  const [east, north] = fromMap({ lng: b.getEast(), lat: b.getNorth() });
  return { west, south: Math.max(-90, south), east, north: Math.min(90, north) };
}

const round3 = (v: number) => Math.round(v * 1000) / 1000;

/** True `[lon, lat]` at the middle of the map. */
export function viewCenter(): [number, number] | null {
  return current ? fromMap(current.getCenter()) : null;
}

/**
 * The view as `[west, south, east, north]`: west in [-180, 180) and east = west + the view's width,
 * so a view across the antimeridian keeps its true extent (east may exceed 180).
 */
export function viewBounds(): [number, number, number, number] | null {
  const b = viewEdges();
  if (!b) return null;
  // Wrapped after rounding, which can turn 179.9999 into 180.
  const west = round3(wrapLon(round3(b.west)));
  return [west, round3(b.south), round3(west + Math.min(360, b.east - b.west)), round3(b.north)];
}

/**
 * The view as an export crop: `viewBounds`, which may cross the antimeridian (the export dialog then
 * offers the parts on each side), or -180 to 180 where the whole world is in view.
 */
export function viewCrop(): [number, number, number, number] | null {
  const view = viewBounds();
  if (!view) return null;
  const [west, south, east, north] = view;
  return east - west > 359.99 ? [-180, south, 180, north] : view;
}

export function flyTo(lon: number, lat: number, zoom?: number): void {
  current?.flyTo({ center: toMap([lon, lat]), zoom: Math.max(zoom ?? 4, current.getZoom()), essential: true });
}

/** Frames `[west, south, east, north]` in the view. */
export function fitBounds(bounds: [number, number, number, number], maxZoom?: number): void {
  if (!current) return;
  const projection = shownProjection();
  if (isFlat(projection)) {
    const box = current.getContainer();
    const { lng, mapLat, zoom } = frameBox(projection, { width: box.clientWidth, height: box.clientHeight }, bounds, 40, maxZoom);
    current.flyTo({ center: [lng, mapLat], zoom, bearing: 0, pitch: 0, essential: true });
    return;
  }
  current.fitBounds(
    [
      [bounds[0], bounds[1]],
      [bounds[2], bounds[3]],
    ],
    { padding: 40, essential: true, ...(maxZoom === undefined ? {} : { maxZoom }) },
  );
}
