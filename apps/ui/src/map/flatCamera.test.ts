import type { Map as MlMap } from "maplibre-gl";
import { afterEach, expect, it } from "vitest";
import { applyProjection } from "./flatCamera";
import { fullZoom, maxTilt, type Size } from "./flatMaps";
import { fromMap, setShownProjection, toMap } from "./mapCoords";

afterEach(() => setShownProjection("globe"));

/** The camera part of a MapLibre map, with its constrain rules. */
class FakeMap {
  center = { lng: 0, lat: 20 };
  zoom = 1.6;
  bearing = 0;
  maxPitch = 80;
  minZoom = -2;
  projection = "globe";
  transform = new (class {
    _calcMatrices(): void {}
  })();
  listeners = new Map<string, Set<() => void>>();
  limit: ((c: { lng: number; lat: number }, z: number) => { center: { lng: number; lat: number }; zoom: number }) | null = null;
  constructor(public size: Size) {}
  stop() {}
  getContainer = () => ({ clientWidth: this.size.width, clientHeight: this.size.height });
  getCenter = () => ({ ...this.center });
  getZoom = () => this.zoom;
  getMaxZoom = () => 22;
  getBearing = () => this.bearing;
  getLayersOrder = () => [];
  terrain: { source: string } | null = null;
  /** Projections shown when terrain with tiles of the other grid went away. */
  terrainRemovedDuring: string[] = [];
  getTerrain = () => this.terrain;
  setTerrain = (terrain: { source: string } | null) => (this.terrainRemovedDuring.push(this.projection), void (this.terrain = terrain));
  removeSource = () => undefined;
  setMinZoom = (z: number | null) => void (this.minZoom = z ?? -2);
  setMaxPitch = (p: number) => void (this.maxPitch = p);
  setProjection = (p: { type: string }) => void (this.projection = p.type);
  /** Setting the same function again does nothing, as in MapLibre. */
  setTransformConstrain = (f: FakeMap["limit"]) => {
    if (f === this.limit) return;
    this.limit = f;
    this.move();
  };
  on = (type: string, f: () => void) => void (this.listeners.get(type) ?? this.listeners.set(type, new Set()).get(type)!).add(f);
  off = (type: string, f: () => void) => void this.listeners.get(type)?.delete(f);
  fire = (type: string) => this.listeners.get(type)?.forEach((f) => f());
  resize = () => (this.move(), this.fire("resize"));
  jumpTo = (o: { center?: [number, number]; zoom?: number }) => {
    if (o.center) this.center = { lng: o.center[0], lat: o.center[1] };
    if (o.zoom !== undefined) this.zoom = o.zoom;
    this.move();
  };
  move() {
    if (this.limit) Object.assign(this, this.limit(this.center, this.zoom));
  }
  show = (projection: Parameters<typeof applyProjection>[1], before: Size | null = this.size) => applyProjection(this as unknown as MlMap, projection, before);
}

it("shows the whole world after switching from a whole globe, and frees the globe again", () => {
  const map = new FakeMap({ width: 1500, height: 800 });
  const stop = map.show("equirectangular");
  expect([map.projection, map.zoom, map.maxPitch]).toEqual(["mercator", fullZoom(map.size), 0]);
  expect(map.center.lat).toBeCloseTo(0);
  stop();
  map.size = { width: 800, height: 800 };
  const stopMercator = map.show("mercator", { width: 1500, height: 800 });
  expect(map.zoom).toBeCloseTo(fullZoom(map.size));
  stopMercator();
  map.show("globe");
  expect([map.projection, map.limit, map.maxPitch, map.minZoom]).toEqual(["globe", null, 80, -2]);
  expect([...map.listeners.values()].every((l) => l.size === 0)).toBe(true);
});

it("keeps the place and zoom of a closer view, whatever the projection", () => {
  const map = new FakeMap({ width: 1500, height: 800 });
  map.jumpTo({ center: [140, 62], zoom: 6 });
  for (const projection of ["equirectangular", "mercator", "equirectangular", "globe"] as const) {
    map.show(projection)();
    expect(map.zoom).toBe(6);
    expect(fromMap(map.center)[0]).toBe(140);
    expect(fromMap(map.center)[1]).toBeCloseTo(62, 6);
  }
});

it("follows the window: a full view stays full both ways, a closer one keeps its zoom", () => {
  const map = new FakeMap({ width: 1000, height: 600 });
  map.show("equirectangular");
  for (const width of [1400, 700, 1000]) {
    map.size = { width, height: 600 };
    map.resize();
    expect(map.zoom).toBeCloseTo(fullZoom(map.size), 9);
    expect(map.minZoom).toBeCloseTo(fullZoom(map.size), 9);
  }
  map.jumpTo({ zoom: 5 });
  map.size = { width: 700, height: 600 };
  map.resize();
  expect(map.zoom).toBe(5);
});

it("leaves longitude free, stops at the poles, and limits turning and tilting to one world", () => {
  const map = new FakeMap({ width: 1600, height: 800 });
  map.show("equirectangular");
  map.jumpTo({ center: toMap([725, 89]), zoom: fullZoom(map.size) + 1 });
  expect(map.center.lng).toBe(725);
  expect(fromMap(map.center)[1]).toBeCloseTo(45, 6);
  map.fire("zoom");
  expect(map.maxPitch).toBe(Math.floor(maxTilt(map.size, map.zoom, 0, 80)));
  expect(map.maxPitch).toBeGreaterThan(0);
  map.jumpTo({ zoom: 0 });
  map.bearing = 90;
  map.fire("rotate");
  expect(map.zoom).toBeGreaterThan(fullZoom(map.size) + 0.9);
});

it("removes tiles of the other grid before the projection changes, and only then", () => {
  const map = new FakeMap({ width: 1600, height: 800 });
  map.terrain = { source: "dem" };
  map.show("globe")();
  expect(map.terrainRemovedDuring).toEqual([]);
  for (const projection of ["mercator", "equirectangular", "mercator", "globe"] as const) {
    map.terrain = { source: "dem" };
    map.show(projection)();
    expect(map.terrain).toBeNull();
  }
  expect(map.terrainRemovedDuring).toEqual(["globe", "mercator", "mercator", "mercator"]);
});

it("goes back to the asked zoom when a turned view turns back", () => {
  const map = new FakeMap({ width: 1600, height: 800 });
  map.show("equirectangular");
  const full = fullZoom(map.size);
  map.bearing = 60;
  map.fire("rotate");
  expect(map.zoom).toBeGreaterThan(full + 0.5);
  map.jumpTo({ center: [10, 0] });
  map.bearing = 0;
  map.fire("rotate");
  expect(map.zoom).toBeCloseTo(full, 6);
  map.bearing = 60;
  map.fire("rotate");
  map.jumpTo({ zoom: 5 });
  map.bearing = 0;
  map.fire("rotate");
  expect(map.zoom).toBe(5);
});

/** Turns the wheel to `target` as MapLibre does: asks for the allowed target, then moves there in steps that end a rounding error off. */
function wheelTo(map: FakeMap, target: number): void {
  const start = map.zoom;
  const allowed = map.limit!(map.center, target).zoom;
  for (const part of [0.25, 0.5, 0.75, 1]) map.jumpTo({ zoom: start + (allowed - start) * part + 1e-12 });
}

function turnTo(map: FakeMap, bearing: number): void {
  map.bearing = bearing;
  map.fire("rotate");
}

it("goes back to the full view when the wheel zoomed a turned view out to its limit", () => {
  const map = new FakeMap({ width: 1600, height: 800 });
  map.show("equirectangular");
  map.jumpTo({ zoom: 5 });
  turnTo(map, 60);
  wheelTo(map, 0);
  expect(map.zoom).toBeGreaterThan(fullZoom(map.size) + 0.5);
  turnTo(map, 0);
  expect(map.zoom).toBeCloseTo(fullZoom(map.size), 6);
  map.jumpTo({ zoom: 5 });
  turnTo(map, 60);
  wheelTo(map, 4);
  turnTo(map, 0);
  expect(map.zoom).toBeCloseTo(4, 6);
});

it("remembers the asked zoom of a turned view when switching between the 2D maps", () => {
  const map = new FakeMap({ width: 1600, height: 800 });
  const full = fullZoom(map.size);
  let stop = map.show("equirectangular");
  for (const asked of [full, full + 0.1]) {
    map.jumpTo({ zoom: asked });
    for (const projection of ["mercator", "equirectangular"] as const) {
      turnTo(map, 60);
      expect(map.zoom).toBeGreaterThan(asked + 0.05);
      stop();
      stop = map.show(projection);
      turnTo(map, 0);
      expect(map.zoom).toBeCloseTo(asked, 6);
    }
  }
});
