import { beforeEach, describe, expect, it } from "vitest";
import { useStore } from "../../store";
import { buildRequest } from "./actions";

const initial = useStore.getState().exportDraft;

describe("buildRequest", () => {
  beforeEach(() => useStore.setState({ exportDraft: { ...initial }, branchId: 2, scrubMyr: 40 }));

  it("keeps heightmap options and drops unrelated ones", () => {
    useStore.getState().setExport({ kind: "heightmapPng16", outPath: "a.png", layer: "satellite", stepM: 250, title: "T" });
    const r = buildRequest();
    expect(r).toMatchObject({ kind: "heightmapPng16", projection: "equirectangular", normalize: true, includeBathymetry: true, outPath: "a.png" });
    expect(r.layer).toBeUndefined();
    expect(r.stepM).toBeUndefined();
    expect(r.title).toBeUndefined();
    expect(r.branchId).toBeUndefined();
  });

  it("cube maps always use cube faces", () => {
    useStore.getState().setExport({ kind: "cubeMap", projection: "mercator" });
    expect(buildRequest().projection).toBe("cubeFaces");
  });

  it("orthographic gets a centre; azimuthal also a radius", () => {
    useStore.getState().setExport({ kind: "colorMap", projection: "orthographic", centerLat: 10, centerLon: 20 });
    expect(buildRequest()).toMatchObject({ centerLat: 10, centerLon: 20 });
    expect(buildRequest().radiusDeg).toBeUndefined();
    useStore.getState().setExport({ projection: "azimuthalEquidistant", radiusDeg: 15 });
    expect(buildRequest().radiusDeg).toBe(15);
  });

  it("sends a crop only where it applies", () => {
    const crop: [number, number, number, number] = [0, 0, 10, 10];
    useStore.getState().setExport({ kind: "poster", projection: "robinson", crop });
    expect(buildRequest().crop).toBeUndefined();
    expect(useStore.getState().exportDraft.crop).toEqual(crop);
    useStore.getState().setExport({ projection: "equirectangular" });
    expect(buildRequest().crop).toEqual(crop);
    useStore.getState().setExport({ kind: "vectorGeoJson", projection: "orthographic" });
    expect(buildRequest().crop).toEqual(crop);
    useStore.getState().setExport({ kind: "historyAnimation", projection: "equirectangular" });
    expect(buildRequest().crop).toBeUndefined();
  });

  it("history kinds default to the current branch and scrub time", () => {
    useStore.getState().setExport({ kind: "historyAnimation" });
    expect(buildRequest()).toMatchObject({ branchId: 2, fromMyr: 40, toMyr: 40 });
    useStore.getState().setExport({ kind: "historyFrame", branchId: 1, fromMyr: 5 });
    const r = buildRequest();
    expect(r).toMatchObject({ branchId: 1, fromMyr: 5 });
    expect(r.toMyr).toBeUndefined();
  });
});
