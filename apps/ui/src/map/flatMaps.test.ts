import { describe, expect, it } from "vitest";
import { type FlatProjection, frameBox, fromMapLat, fullZoom, limitView, maxTilt, rowOfMapLat, rowStretch, type Size, toMapLat } from "./flatMaps";

const EQ = "equirectangular";
const worldPx = (zoom: number) => 512 * 2 ** zoom;
const rowOf = (projection: FlatProjection, lat: number) => rowOfMapLat(toMapLat(projection, lat));

/** Screen y (from the window's top) of a true latitude in an upright view centered on `mapLat`. */
function screenY(projection: FlatProjection, size: Size, view: { mapLat: number; zoom: number }, lat: number): number {
  const s = projection === EQ ? rowStretch(size, view.zoom) : 1;
  return size.height / 2 + (rowOf(projection, lat) - rowOfMapLat(view.mapLat)) * worldPx(view.zoom) * s;
}

describe("latitudes", () => {
  it("round-trips from pole to pole", () => {
    for (const lat of [-90, -89.99, -60, -1e-6, 0, 33.3, 85.06, 90]) expect(fromMapLat(EQ, toMapLat(EQ, lat))).toBeCloseTo(lat, 9);
  });

  it("puts equal steps of latitude on equal rows, poles at a quarter and three quarters", () => {
    expect([90, 45, 0, -45, -90].map((lat) => rowOf(EQ, lat)).map((r) => +r.toFixed(12))).toEqual([0.25, 0.375, 0.5, 0.625, 0.75]);
  });

  it("holds latitudes beyond a pole at the pole, and leaves the other projections alone", () => {
    expect(toMapLat(EQ, 95)).toBe(toMapLat(EQ, 90));
    expect(fromMapLat(EQ, 80)).toBe(90);
    for (const p of ["mercator", "globe"] as const) expect([toMapLat(p, 84), fromMapLat(p, 84)]).toEqual([84, 84]);
  });
});

describe("full view", () => {
  const sizes: Size[] = [
    { width: 1600, height: 800 },
    { width: 1400, height: 1000 },
    { width: 1890, height: 700 },
    { width: 640, height: 400 },
  ];

  it("fills the window with the equirectangular world, pole to pole, in every shape", () => {
    for (const size of sizes) {
      const view = limitView(EQ, size, 40, -2);
      expect(worldPx(view.zoom)).toBeCloseTo(size.width, 6);
      expect(screenY(EQ, size, view, 90)).toBeCloseTo(0, 6);
      expect(screenY(EQ, size, view, -90)).toBeCloseTo(size.height, 6);
    }
  });

  it("fills the square with the Mercator world", () => {
    const size = { width: 690, height: 690 };
    const view = limitView("mercator", size, -40, -2);
    expect(worldPx(view.zoom)).toBeCloseTo(690, 6);
    expect(screenY("mercator", size, view, 85.0511288)).toBeCloseTo(0, 3);
    expect(screenY("mercator", size, view, -85.0511288)).toBeCloseTo(690, 3);
  });
});

describe("stretch", () => {
  const tall = { width: 1400, height: 1000 };
  const wide = { width: 2700, height: 1000 };

  it("eases from the window's shape to true proportions", () => {
    expect(rowStretch(tall, fullZoom(tall))).toBeCloseTo(2 / 1.4);
    expect(rowStretch(wide, fullZoom(wide))).toBeCloseTo(2 / 2.7);
    for (const size of [tall, wide]) {
      const steps = Array.from({ length: 30 }, (_, i) => Math.abs(rowStretch(size, fullZoom(size) + i / 10) - 1));
      for (let i = 1; i < steps.length; i++) expect(steps[i]!).toBeLessThanOrEqual(steps[i - 1]!);
      expect(steps[1]! / steps[0]!).toBeGreaterThan(0.98);
      expect(rowStretch(size, fullZoom(size) + 2)).toBe(1);
      expect(rowStretch(size, 9)).toBe(1);
    }
  });

  it("never lets the world grow shorter while zooming in", () => {
    for (const size of [tall, wide]) {
      const height = (z: number) => (worldPx(z) / 2) * rowStretch(size, z);
      for (let z = fullZoom(size); z < 6; z += 0.05) expect(height(z + 0.05)).toBeGreaterThan(height(z));
    }
  });
});

describe("limits", () => {
  const size = { width: 1600, height: 700 };

  it("stops at the poles at any zoom and leaves views inside alone", () => {
    for (const zoom of [2, 3.3, 7]) {
      expect(screenY(EQ, size, limitView(EQ, size, 89, zoom), 90)).toBeCloseTo(0, 5);
      expect(screenY(EQ, size, limitView(EQ, size, -89, zoom), -90)).toBeCloseTo(700, 5);
    }
    expect(limitView(EQ, size, 30, 7)).toEqual({ mapLat: 30, zoom: 7 });
  });

  it("zooms in on a turned map until the window's corners lie in one world", () => {
    for (const [projection, box] of [[EQ, size], ["mercator", { width: 700, height: 700 }]] as const)
      for (const bearing of [10, 45, 90, 135, -160]) {
        const { zoom, mapLat } = limitView(projection, box, 0, -2, bearing);
        const c = Math.abs(Math.cos((bearing * Math.PI) / 180));
        const s = Math.abs(Math.sin((bearing * Math.PI) / 180));
        const across = (box.width * c + box.height * s) / worldPx(zoom);
        const down = (box.width * s + box.height * c) / worldPx(zoom) / (projection === EQ ? 2 * rowStretch(box, zoom) * 0.25 : 1);
        expect(across).toBeLessThanOrEqual(1.00001);
        expect(down).toBeLessThanOrEqual(1.00001);
        expect(Math.max(across, down)).toBeGreaterThan(0.999);
        expect(mapLat).toBeCloseTo(0);
      }
  });

  it("allows no tilt at full view, more with zoom, and never a view wider than the world", () => {
    const full = fullZoom(size);
    expect(maxTilt(size, full, 0, 80)).toBeLessThan(0.1);
    const tilts = [0.5, 1, 2, 4].map((dz) => maxTilt(size, full + dz, 0, 80));
    for (let i = 1; i < tilts.length; i++) expect(tilts[i]!).toBeGreaterThan(tilts[i - 1]!);
    expect(maxTilt(size, 12, 30, 80)).toBe(80);
    // Far edge of a tilted view: a point `ahead` of the center is (camera + ahead·sin) / camera times as wide.
    const tilt = (tilts[1]! * Math.PI) / 180;
    const camera = 1.5 * size.height;
    const ahead = (350 * camera) / (camera * Math.cos(tilt) - 350 * Math.sin(tilt));
    expect((size.width * (camera + ahead * Math.sin(tilt))) / camera / worldPx(full + 1)).toBeCloseTo(1, 3);
  });
});

describe("frameBox", () => {
  const size = { width: 1600, height: 1000 };
  it("fits a box inside the padding, also across 180° and at a pole", () => {
    for (const box of [[170, -10, 190, 5], [20, 80, 60, 90], [0, -60, 3, 60]] as const) {
      const { lng, mapLat, zoom } = frameBox(EQ, size, box, 40);
      expect(lng).toBe((box[0] + box[2]) / 2);
      const width = ((box[2] - box[0]) / 360) * worldPx(zoom);
      const top = screenY(EQ, size, { mapLat, zoom }, box[3]);
      const height = screenY(EQ, size, { mapLat, zoom }, box[1]) - top;
      expect(top).toBeCloseTo((1000 - height) / 2);
      expect(Math.max(width / 1520, height / 920)).toBeCloseTo(1, 4);
    }
    expect(frameBox(EQ, size, [0, 0, 1, 1], 40, 6).zoom).toBe(6);
    expect(frameBox(EQ, size, [-180, -90, 180, 90], 40).zoom).toBeCloseTo(fullZoom(size));
  });
});
