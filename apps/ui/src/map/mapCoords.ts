/**
 * The one place where true coordinates become the ones MapLibre is given, and back. Everything
 * outside `apps/ui/src/map` works in true longitude and latitude; anything read from or handed to
 * the MapLibre map passes through here (docs/design/2d-maps.md).
 */
import type { TileGrid } from "@terraforge/engine-api";
import { type FlatProjection, fromMapLat, type MapProjection, toMapLat } from "./flatMaps";

type LonLat = [number, number];

let shown: MapProjection = "globe";

/** The projection the map is drawn in. It follows the store once the map has switched. */
export const shownProjection = (): MapProjection => shown;
export function setShownProjection(projection: MapProjection): void {
  shown = projection;
}

export const isFlat = (projection: MapProjection): projection is FlatProjection => projection !== "globe";

/** The tiles a projection draws. */
export const tileGrid = (projection: MapProjection): TileGrid => projection;

/** Whether tiles of two grids cover the same places (the globe and Mercator differ only near the poles). */
export const sameRows = (a: TileGrid, b: TileGrid): boolean => (a === "equirectangular") === (b === "equirectangular");

/** Source limits keeping MapLibre from asking for tiles beyond the poles (a hair inside them). */
export function gridBounds(grid: TileGrid): { bounds?: [number, number, number, number] } {
  if (grid !== "equirectangular") return {};
  const pole = toMapLat("equirectangular", 90) - 1e-4;
  return { bounds: [-180, -pole, 180, pole] };
}

/** True `[lon, lat]` → what MapLibre is given. */
export const toMap = ([lon, lat]: readonly [number, number]): LonLat => [lon, toMapLat(shown, lat)];

/** A MapLibre position → true `[lon, lat]`. */
export const fromMap = (at: { lng: number; lat: number }): LonLat => [at.lng, fromMapLat(shown, at.lat)];

type Coordinates = GeoJSON.Position | Coordinates[];

function convert(c: Coordinates): Coordinates {
  if (typeof c[0] === "number") {
    const [lon, lat, ...rest] = c as GeoJSON.Position;
    return [...toMap([lon!, lat!]), ...rest];
  }
  return (c as Coordinates[]).map(convert);
}

function convertGeometry<G extends GeoJSON.Geometry | null>(g: G): G {
  if (!g) return g;
  if (g.type === "GeometryCollection") return { ...g, geometries: g.geometries.map(convertGeometry) };
  return { ...g, coordinates: convert(g.coordinates as Coordinates) } as G;
}

/** GeoJSON in true coordinates → what MapLibre is given (the same object where nothing changes). */
export function toMapData<T extends GeoJSON.FeatureCollection | GeoJSON.Feature>(data: T): T {
  if (shown !== "equirectangular") return data;
  if (data.type === "Feature") return { ...data, geometry: convertGeometry(data.geometry) };
  return { ...data, features: data.features.map((f) => ({ ...f, geometry: convertGeometry(f.geometry) })) };
}
