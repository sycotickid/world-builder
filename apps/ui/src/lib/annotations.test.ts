import { describe, expect, it } from "vitest";
import { annProps, applyOverrides, labelKey, translateGeometry } from "./annotations";

const fc = (features: GeoJSON.Feature[]): GeoJSON.FeatureCollection => ({ type: "FeatureCollection", features });
const label = (id: string, text: string, coords: [number, number] = [0, 0]): GeoJSON.Feature => ({ type: "Feature", geometry: { type: "Point", coordinates: coords }, properties: { id, text, kind: "range" } });
const override = (o: Record<string, unknown>, coords: [number, number] | null = null): GeoJSON.Feature => ({
  type: "Feature",
  geometry: coords ? { type: "Point", coordinates: coords } : (null as unknown as GeoJSON.Geometry),
  properties: { id: `o-${String(o["key"])}`, override: o },
});

describe("annotations", () => {
  it("labelKey prefers id, else kind:text", () => {
    expect(labelKey(label("x1", "Alps"))).toBe("x1");
    expect(labelKey({ type: "Feature", geometry: null as unknown as GeoJSON.Geometry, properties: { kind: "sea", text: "Mare" } })).toBe("sea:Mare");
  });
  it("applyOverrides hides, renames and moves", () => {
    const labels = fc([label("a", "A"), label("b", "B"), label("c", "C")]);
    const anns = fc([override({ key: "a", hidden: true }), override({ key: "b", text: "Bee" }), override({ key: "c", moved: true }, [5, 6])]);
    const out = applyOverrides(labels, anns);
    expect(out.features.map((f) => f.properties?.["text"])).toEqual(["Bee", "C"]);
    expect((out.features[1]!.geometry as GeoJSON.Point).coordinates).toEqual([5, 6]);
    expect(out.features[0]!.properties?.["key"]).toBe("b");
  });
  it("annProps ignores overrides and malformed features", () => {
    expect(annProps(override({ key: "a" }))).toBeNull();
    expect(annProps({ type: "Feature", geometry: null as unknown as GeoJSON.Geometry, properties: { id: "p", annType: "pin" } })?.id).toBe("p");
  });
  it("translateGeometry moves points exactly and lines by their centroid, clamping latitude", () => {
    expect(translateGeometry({ type: "Point", coordinates: [1, 1] }, [10, 20])).toEqual({ type: "Point", coordinates: [10, 20] });
    const line = translateGeometry({ type: "LineString", coordinates: [[0, 0], [2, 0]] }, [11, 0]) as GeoJSON.LineString;
    expect(line.coordinates).toEqual([[10, 0], [12, 0]]);
    const high = translateGeometry({ type: "LineString", coordinates: [[0, 80], [0, 88]] }, [0, 89]) as GeoJSON.LineString;
    expect(high.coordinates[1]![1]).toBe(89.9);
  });
});
