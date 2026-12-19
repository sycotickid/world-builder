import { describe, expect, it } from "vitest";
import { centroid, haversineKm, pathLengthKm, sphericalAreaKm2, wrapLon } from "./geo";

describe("geo", () => {
  it("haversine: a quarter meridian on Earth", () => {
    expect(haversineKm([0, 0], [0, 90], 6371)).toBeCloseTo((Math.PI / 2) * 6371, 3);
  });
  it("path length sums segments", () => {
    expect(pathLengthKm([[0, 0], [10, 0], [20, 0]], 6371)).toBeCloseTo(haversineKm([0, 0], [20, 0], 6371), 6);
  });
  it("area of a lat/lon rectangle is R² Δλ (sin φ2 − sin φ1)", () => {
    const a = sphericalAreaKm2([[0, 10], [30, 10], [30, 40], [0, 40]], 2);
    const D = Math.PI / 180;
    expect(a).toBeCloseTo(4 * 30 * D * (Math.sin(40 * D) - Math.sin(10 * D)), 6);
  });
  it("wraps longitudes into [-180, 180)", () => {
    expect(wrapLon(190)).toBe(-170);
    expect(wrapLon(-190)).toBe(170);
    expect(wrapLon(180)).toBe(-180);
    expect(wrapLon(540)).toBe(-180);
    expect(wrapLon(12.5)).toBe(12.5);
  });
  it("centroid of a symmetric set", () => {
    const [lon, lat] = centroid([[-10, 0], [10, 0]]);
    expect(lon).toBeCloseTo(0, 6);
    expect(lat).toBeCloseTo(0, 6);
  });
});
