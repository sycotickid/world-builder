import type { Map as MlMap } from "maplibre-gl";

let current: MlMap | null = null;

/** The single MapLibre instance (set by MapView once the style has loaded). */
export function getMap(): MlMap | null {
  return current;
}

export function setMapInstance(m: MlMap | null): void {
  current = m;
}

/** Current view bounds as [west, south, east, north]. */
export function viewBounds(): [number, number, number, number] | null {
  const b = current?.getBounds();
  if (!b) return null;
  const r = (v: number) => Math.round(v * 1000) / 1000;
  return [r(Math.max(-180, b.getWest())), r(Math.max(-90, b.getSouth())), r(Math.min(180, b.getEast())), r(Math.min(90, b.getNorth()))];
}

export function flyTo(lon: number, lat: number, zoom?: number): void {
  current?.flyTo({ center: [lon, lat], zoom: Math.max(zoom ?? 4, current.getZoom()), essential: true });
}

/** Frames `[west, south, east, north]` in the view. */
export function fitBounds(bounds: [number, number, number, number]): void {
  current?.fitBounds(
    [
      [bounds[0], bounds[1]],
      [bounds[2], bounds[3]],
    ],
    { padding: 40, essential: true },
  );
}
