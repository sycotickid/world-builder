import { tileQuery } from "@terraforge/engine-api";
import type { Map as MlMap } from "maplibre-gl";
import { afterEach, describe, expect, it, vi } from "vitest";
import { currentLayer, dropOtherGrids, swapSource } from "./buffered";

class FakeMap {
  sources = new Set<string>();
  layers = new Set<string>();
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
  on = () => this;
  off = () => this;
}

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
    const add = (key: string, grid: "mercator" | "equirectangular") =>
      swapSource(map, key, `${key}-${grid}`, { grid, source: () => ({ type: "raster" }) as never, layer: (source, id) => ({ id, type: "raster", source }) as never })!;
    const old = add("base", "mercator");
    const kept = add("overlay", "equirectangular");
    fake.addSource("terrain-dem");
    fake.setTerrain({ source: "terrain-dem" });
    dropOtherGrids(map, "equirectangular");
    expect([...fake.sources]).toEqual([kept.src]);
    expect(fake.layers.has(old.layer!)).toBe(false);
    expect(fake.terrain).toBeNull();
    expect(currentLayer(map, "base")).toBeNull();
    expect(currentLayer(map, "overlay")).toBe(kept.layer);
  });
});
