import { afterEach, expect, it, vi } from "vitest";
import type { Map as MlMap } from "maplibre-gl";
import { fitBounds, flyTo, setMapInstance, viewBounds, viewCenter, viewCrop } from "./instance";
import { fromMap, gridBounds, setShownProjection, toMap, toMapData } from "./mapCoords";
import { addLayerAt, refreshCoordinates, setGeoJson } from "./slots";

afterEach(() => {
  setShownProjection("globe");
  setMapInstance(null);
});

const at = ([lng, lat]: [number, number]) => ({ lng, lat });
const line: GeoJSON.Feature = { type: "Feature", properties: { a: 1 }, geometry: { type: "LineString", coordinates: [[170, 90], [190, -45, 7]] } };

it("converts positions both ways without touching longitude, near the poles and beyond 180°", () => {
  setShownProjection("equirectangular");
  for (const p of [[185, 89.9], [-540, -90], [12, 60]] as [number, number][]) {
    const back = fromMap(at(toMap(p)));
    expect(back[0]).toBe(p[0]);
    expect(back[1]).toBeCloseTo(p[1], 9);
  }
  expect(toMap([0, 60])[1]).not.toBeCloseTo(60, 0);
});

it("converts every kind of geometry, and copies nothing on Mercator rows", () => {
  expect(toMapData(line)).toBe(line);
  setShownProjection("equirectangular");
  const y = (lat: number) => toMap([0, lat])[1];
  expect(toMapData(line).geometry).toEqual({ type: "LineString", coordinates: [[170, y(90)], [190, y(-45), 7]] });
  const area: GeoJSON.MultiPolygon = { type: "MultiPolygon", coordinates: [[[[0, 0], [1, 10], [2, 0], [0, 0]]]] };
  const mixed: GeoJSON.GeometryCollection = { type: "GeometryCollection", geometries: [area, { type: "Point", coordinates: [3, 80] }] };
  const fc = toMapData<GeoJSON.FeatureCollection>({ type: "FeatureCollection", features: [{ type: "Feature", properties: {}, geometry: mixed }] });
  const [a, b] = (fc.features[0]!.geometry as GeoJSON.GeometryCollection).geometries as [GeoJSON.MultiPolygon, GeoJSON.Point];
  expect(a.coordinates[0]![0]![1]).toEqual([1, y(10)]);
  expect(b.coordinates).toEqual([3, y(80)]);
  expect(line.geometry).toEqual({ type: "LineString", coordinates: [[170, 90], [190, -45, 7]] });
});

it("limits tile requests to the rows between the poles", () => {
  expect(gridBounds("mercator")).toEqual({});
  const row = (lat: number) => (0.5 - Math.asinh(Math.tan((lat * Math.PI) / 180)) / (2 * Math.PI)) * 4;
  const [, south, , north] = gridBounds("equirectangular").bounds!;
  expect([Math.floor(row(north)), Math.ceil(row(south))]).toEqual([1, 3]);
});

it("redraws overlays in the new coordinates and keeps circles round when the projection changes", () => {
  const setData = vi.fn();
  const setPaintProperty = vi.fn();
  const layers = new Map<string, { type: string }>();
  const map = {
    getSource: () => ({ type: "geojson", setData }),
    getLayer: (id: string) => layers.get(id),
    getLayersOrder: () => [...layers.keys()],
    addLayer: (l: { id: string; type: string }) => layers.set(l.id, l),
    setPaintProperty,
  } as unknown as MlMap;
  setGeoJson(map, "ann", line);
  addLayerAt(map, { id: "pins", type: "circle", source: "ann" }, "symbol");
  addLayerAt(map, { id: "lines", type: "line", source: "ann" }, "line");
  expect(setPaintProperty.mock.calls).toEqual([["pins", "circle-pitch-alignment", "map"]]);
  setShownProjection("equirectangular");
  refreshCoordinates(map);
  expect(setData.mock.calls.map((c) => c[0])).toEqual([line, toMapData(line)]);
  expect(setPaintProperty.mock.lastCall).toEqual(["pins", "circle-pitch-alignment", "viewport"]);
});

it("reads and moves the view in true coordinates", () => {
  setShownProjection("equirectangular");
  const edges = { west: -200, south: -90, east: 160, north: 90 };
  const flown = vi.fn();
  setMapInstance({
    getBounds: () => ({ getWest: () => edges.west, getEast: () => edges.east, getSouth: () => toMap([0, edges.south])[1], getNorth: () => toMap([0, edges.north])[1] }),
    getCenter: () => at(toMap([-20, 72])),
    getZoom: () => 2,
    getContainer: () => ({ clientWidth: 1600, clientHeight: 800 }),
    flyTo: flown,
  } as unknown as MlMap);
  expect(viewCrop()).toEqual([-180, -90, 180, 90]);
  expect(viewBounds()).toEqual([160, -90, 520, 90]);
  Object.assign(edges, { west: 170, south: 60, east: 190, north: 75 });
  expect(viewBounds()).toEqual([170, 60, 190, 75]);
  expect(viewCrop()).toEqual([170, 60, 190, 75]);
  Object.assign(edges, { west: -540, east: -190 });
  expect(viewCrop()).toEqual([-180, 60, 170, 75]);
  Object.assign(edges, { west: 179.9998, east: 200 });
  expect(viewBounds()).toEqual([-180, 60, -160, 75]);
  Object.assign(edges, { west: 25, east: 385 });
  expect(viewCrop()).toEqual([-180, 60, 180, 75]);
  Object.assign(edges, { west: 170, south: 60, east: 190, north: 75 });
  expect(viewCenter()![1]).toBeCloseTo(72, 9);
  flyTo(30, 80);
  expect(flown.mock.lastCall![0]).toMatchObject({ center: toMap([30, 80]), zoom: 4 });
  fitBounds([170, 60, 190, 80]);
  const { center } = flown.mock.lastCall![0] as { center: [number, number] };
  expect(center[0]).toBe(180);
  expect(fromMap(at(center))[1]).toBeCloseTo(70, 6);
});
