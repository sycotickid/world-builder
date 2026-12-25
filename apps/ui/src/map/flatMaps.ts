/**
 * Geometry of the two 2D maps, free of MapLibre (see docs/design/2d-maps.md).
 *
 * MapLibre lays the world out as a Mercator square `512 · 2^zoom` px wide. Mercator uses that square
 * as it is. The equirectangular map uses the middle half of it with rows linear in latitude: a true
 * latitude is handed to MapLibre as the "map latitude" whose Mercator row is that linear row. While
 * zoomed out its rows are stretched so that the world fills the window's height as well.
 */

export type FlatProjection = "equirectangular" | "mercator";
export type MapProjection = "globe" | FlatProjection;

export interface Size {
  width: number;
  height: number;
}

/** Width in px of the world at zoom 0. */
const WORLD_PX = 512;
const DEG = Math.PI / 180;
const MAX_ZOOM = 22;
/** MapLibre's fixed field of view puts the camera this many window heights above the map. */
const CAMERA_HEIGHTS = 1.5;
/** Zoom levels over which the stretched equirectangular view eases to true proportions. */
const STRETCH_FADE_ZOOMS = 2;
/** Relative slack for comparisons at exactly full view. */
const SLACK = 1e-6;

/** Top and bottom of the world in the Mercator square. */
const ROWS = { mercator: [0, 1], equirectangular: [0.25, 0.75] } as const;

const clamp = (v: number, low: number, high: number) => Math.min(high, Math.max(low, v));
const worldPx = (zoom: number) => WORLD_PX * 2 ** zoom;

/** Row (0 north … 1 south) of a map latitude in the Mercator square, and back. */
export const rowOfMapLat = (lat: number) => 0.5 - Math.asinh(Math.tan(lat * DEG)) / (2 * Math.PI);
const mapLatOfRow = (row: number) => Math.atan(Math.sinh(Math.PI * (1 - 2 * row))) / DEG;

/** True latitude → the latitude MapLibre is given. */
export function toMapLat(projection: MapProjection, lat: number): number {
  return projection === "equirectangular" ? mapLatOfRow(0.5 - clamp(lat, -90, 90) / 360) : lat;
}

/** Latitude MapLibre reports → the true latitude. */
export function fromMapLat(projection: MapProjection, mapLat: number): number {
  return projection === "equirectangular" ? clamp((0.5 - rowOfMapLat(mapLat)) * 360, -90, 90) : mapLat;
}

/** Zoom at which the world is exactly as wide as the window. */
export const fullZoom = (size: Size) => Math.log2(Math.max(1, size.width) / WORLD_PX);

/** Vertical stretch of the equirectangular map: the window's shape at full view, 1 once zoomed in. */
export function rowStretch(size: Size, zoom: number): number {
  if (size.width <= 0 || size.height <= 0) return 1;
  const full = (2 * size.height) / size.width;
  const t = clamp((zoom - fullZoom(size)) / STRETCH_FADE_ZOOMS, 0, 1);
  return full + (1 - full) * t * t * (3 - 2 * t);
}

const stretchOf = (projection: FlatProjection, size: Size, zoom: number) => (projection === "equirectangular" ? rowStretch(size, zoom) : 1);

/** Width and height in px, along the map's own axes, of the box holding an untilted window. */
function footprint({ width, height }: Size, bearing: number): Size {
  const c = Math.abs(Math.cos(bearing * DEG));
  const s = Math.abs(Math.sin(bearing * DEG));
  return { width: width * c + height * s, height: width * s + height * c };
}

/** Smallest zoom from `from` up where `ok` holds, for conditions that keep holding once they do. */
function firstZoom(from: number, ok: (zoom: number) => boolean): number {
  if (ok(from)) return from;
  let low = from;
  let high = MAX_ZOOM;
  for (let i = 0; i < 40; i++) {
    const mid = (low + high) / 2;
    if (ok(mid)) high = mid;
    else low = mid;
  }
  return high;
}

/**
 * Nearest allowed view: the window never spans more than one world and never leaves its top or
 * bottom edge. Longitude is free, so the map revolves without end. Latitudes are map latitudes.
 */
export function limitView(projection: FlatProjection, size: Size, mapLat: number, zoom: number, bearing = 0): { mapLat: number; zoom: number } {
  const [top, bottom] = ROWS[projection];
  const need = footprint(size, bearing);
  const heightAt = (z: number) => need.height / stretchOf(projection, size, z) / worldPx(z);
  const limited = firstZoom(Math.max(zoom, fullZoom(size)), (z) => need.width <= worldPx(z) * (1 + SLACK) && heightAt(z) <= (bottom - top) * (1 + SLACK));
  const half = Math.min(heightAt(limited), bottom - top) / 2;
  const row = rowOfMapLat(mapLat);
  const inside = clamp(row, top + half, bottom - half);
  return { mapLat: inside === row ? mapLat : mapLatOfRow(inside), zoom: limited };
}

/** Steepest tilt (up to `limit` degrees) at which the far edge of the view still spans at most one world. */
export function maxTilt(size: Size, zoom: number, bearing: number, limit: number): number {
  const camera = CAMERA_HEIGHTS * size.height;
  const world = worldPx(zoom) * (1 + SLACK);
  const across = (tilt: number) => {
    const cos = Math.cos(tilt * DEG);
    const sin = Math.sin(tilt * DEG);
    // MapLibre stops drawing a little short of the horizon.
    const horizon = tilt > 0 ? camera * Math.min(0.85 / Math.tan(tilt * DEG), Math.tan((89.25 - tilt) * DEG)) : Infinity;
    const xs: number[] = [];
    for (const y of [-size.height / 2, Math.min(size.height / 2, horizon)]) {
      const ahead = (y * camera) / (camera * cos - y * sin);
      const aside = ((size.width / 2) * (camera + ahead * sin)) / camera;
      for (const u of [-aside, aside]) xs.push(u * Math.cos(bearing * DEG) + ahead * Math.sin(bearing * DEG));
    }
    return Math.max(...xs) - Math.min(...xs);
  };
  if (across(limit) <= world) return limit;
  let low = 0;
  let high = limit;
  for (let i = 0; i < 30; i++) {
    const mid = (low + high) / 2;
    if (across(mid) <= world) low = mid;
    else high = mid;
  }
  return low;
}

/** Center (map latitude) and zoom framing a true `[west, south, east, north]` box. */
export function frameBox(
  projection: FlatProjection,
  size: Size,
  [west, south, east, north]: readonly [number, number, number, number],
  padding: number,
  maxZoom = MAX_ZOOM,
): { lng: number; mapLat: number; zoom: number } {
  const topRow = rowOfMapLat(toMapLat(projection, north));
  const bottomRow = rowOfMapLat(toMapLat(projection, south));
  const room = { width: Math.max(1, size.width - 2 * padding), height: Math.max(1, size.height - 2 * padding) };
  const tooBig = (z: number) =>
    ((east - west) / 360) * worldPx(z) > room.width || (bottomRow - topRow) * worldPx(z) * stretchOf(projection, size, z) > room.height;
  const zoom = Math.max(fullZoom(size), Math.min(maxZoom, firstZoom(fullZoom(size), tooBig)));
  return { lng: (west + east) / 2, mapLat: mapLatOfRow((topRow + bottomRow) / 2), zoom };
}

/** Zoom of a globe about as large as the window. */
export const wholeGlobeZoom = (size: Size) => Math.log2((0.85 * Math.PI * Math.max(1, Math.min(size.width, size.height))) / WORLD_PX);
