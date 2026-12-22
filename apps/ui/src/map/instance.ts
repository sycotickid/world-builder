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
/**
 * The view as `[west, south, east, north]`: west in [-180, 180) and east = west + the view's width,
 * so a view across the antimeridian keeps its true extent (east may exceed 180).
 */
export function viewBounds(): [number, number, number, number] | null {
  const b = current?.getBounds();
  if (!b) return null;
  const r = (v: number) => Math.round(v * 1000) / 1000;
  const span = Math.min(360, b.getEast() - b.getWest());
  const west = ((((b.getWest() + 180) % 360) + 360) % 360) - 180;
  return [r(west), r(Math.max(-90, b.getSouth())), r(west + span), r(Math.min(90, b.getNorth()))];
}

/** The view clamped to [-180, 180] longitude, for export crops (which cannot cross the antimeridian). */
export function viewCrop(): [number, number, number, number] | null {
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
