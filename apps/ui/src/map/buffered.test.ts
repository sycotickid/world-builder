import { tileQuery } from "@terraforge/engine-api";
import type { Map as MlMap } from "maplibre-gl";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { currentLayer, dropOtherGrids, isReplacing, swapSource } from "./buffered";

class FakeMap {
  sources = new Set<string>();
  layers = new Set<string>();
  loading = new Set<string>();
  listeners = new Set<(event: { sourceId: string; tile?: object }) => void>();
  terrain: { source: string } | null = null;
  addSource = (id: string) => void this.sources.add(id);
  removeSource = (id: string) => {
    if (this.terrain?.source === id) throw new Error("source in use by terrain");
    this.sources.delete(id);
  };
  getSource = (id: string) => (this.sources.has(id) ? {} : undefined);
  addLayer = (layer: { id: string }) => void this.layers.add(layer.id);
  removeLayer = (id: string) => void this.layers.delete(id);
  getLayer = (id: string) => (this.layers.has(id) ? { id } : undefined);
  getTerrain = () => this.terrain;
  setTerrain = (terrain: { source: string } | null) => void (this.terrain = terrain);
  paused: string[] = [];
  style = { tileManagers: new Proxy({}, { get: (_target, id: string) => ({ pause: () => this.paused.push(id) }) }) };
  isSourceLoaded = (id: string) => !this.loading.has(id);
  on = (_type: string, listener: (event: { sourceId: string; tile?: object }) => void) => this.listeners.add(listener);
  off = (_type: string, listener: (event: { sourceId: string; tile?: object }) => void) => this.listeners.delete(listener);
  tileArrives = (sourceId: string) => this.listeners.forEach((listener) => listener({ sourceId, tile: {} }));
}

type Grid = "globe" | "mercator" | "equirectangular";

function show(fake: FakeMap, key: string, url: string, grid: Grid = "globe"): { src: string; layer: string | null } {
  return swapSource(fake as unknown as MlMap, key, url, {
    grid,
    source: () => ({ type: "raster" }) as never,
    layer: (source, id) => ({ id, type: "raster", source }) as never,
  })!;
}

describe("replacing tiles", () => {
  beforeEach(() => vi.useFakeTimers());
  afterEach(() => vi.useRealTimers());

  /** A loaded source and a newer one still loading. */
  function replacing(): { fake: FakeMap; old: string; next: string } {
    const fake = new FakeMap();
    const old = show(fake, "base", "v1").src;
    fake.tileArrives(old);
    const next = show(fake, "base", "v2").src;
    fake.loading.add(next);
    return { fake, old, next };
  }

  it("keeps the old tiles for as long as new ones keep arriving", () => {
    const { fake, old, next } = replacing();
    for (let second = 0; second < 600; second += 60) {
      vi.advanceTimersByTime(60_000);
      fake.tileArrives(next);
    }
    expect([...fake.sources]).toEqual([old, next]);
    expect(isReplacing(fake as unknown as MlMap)).toBe(true);
    fake.loading.clear();
    fake.tileArrives(next);
    expect([...fake.sources]).toEqual([next]);
    expect(isReplacing(fake as unknown as MlMap)).toBe(false);
    expect(fake.listeners.size).toBe(0);
  });

  it("removes the old tiles soon after the last new one failed, which fires no source event", () => {
    const { fake, next } = replacing();
    vi.advanceTimersByTime(20_000);
    fake.loading.clear();
    vi.advanceTimersByTime(1000);
    expect([...fake.sources]).toEqual([next]);
  });

  it("removes the old tiles once the new ones stop arriving for three minutes", () => {
    const { fake, old, next } = replacing();
    vi.advanceTimersByTime(179_000);
    expect([...fake.sources]).toEqual([old, next]);
    vi.advanceTimersByTime(3000);
    expect([...fake.sources]).toEqual([next]);
    expect(vi.getTimerCount()).toBe(0);
  });
});

describe("tiles of the two grids", () => {
  afterEach(() => vi.useRealTimers());

  it("names the grid of the 2D maps in the tile URL and leaves globe URLs unchanged", () => {
    expect(tileQuery()).toBe("");
    expect(tileQuery(undefined, "globe")).toBe("");
    expect(tileQuery(undefined, "mercator")).toBe("?grid=mercator");
    expect(tileQuery(undefined, "equirectangular")).toBe("?grid=equirectangular");
    expect(tileQuery({ on: true, version: 3 }, "equirectangular")).toBe("?detail=1&v=3&grid=equirectangular");
  });

  it("removes the sources of the other grid, and terrain, before the projection changes", () => {
    vi.useFakeTimers();
    const fake = new FakeMap();
    const map = fake as unknown as MlMap;
    const old = show(fake, "base", "old", "mercator");
    const kept = show(fake, "overlay", "kept", "equirectangular");
    fake.addSource("terrain-dem");
    fake.setTerrain({ source: "terrain-dem" });
    dropOtherGrids(map, "equirectangular");
    expect([...fake.sources]).toEqual([kept.src]);
    expect(fake.layers.has(old.layer!)).toBe(false);
    expect(fake.terrain).toBeNull();
    expect(currentLayer(map, "base")).toBeNull();
    expect(currentLayer(map, "overlay")).toBe(kept.layer);
  });

  it("keeps loaded tiles between the globe and Mercator until the new ones have loaded, but none still loading", () => {
    vi.useFakeTimers();
    const fake = new FakeMap();
    const map = fake as unknown as MlMap;
    const globe = show(fake, "base", "globe");
    const loading = show(fake, "overlay", "globe");
    fake.loading.add(loading.src);
    dropOtherGrids(map, "mercator");
    expect([...fake.sources]).toEqual([globe.src]);
    expect(fake.paused).toEqual([globe.src]);
    const mercator = show(fake, "base", "mercator", "mercator");
    fake.loading.add(mercator.src);
    fake.tileArrives(mercator.src);
    expect([...fake.layers]).toEqual([globe.layer, mercator.layer]);
    fake.loading.clear();
    fake.tileArrives(mercator.src);
    expect([...fake.sources]).toEqual([mercator.src]);
    expect(fake.listeners.size).toBe(0);
  });
});
