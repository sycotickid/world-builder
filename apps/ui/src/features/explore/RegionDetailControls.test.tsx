import type { DetailRegion, DetailRegionPlan, DetailStatus } from "@terraforge/engine-api";
import type { Map as MlMap } from "maplibre-gl";
import { act } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { setEngine } from "../../engine";
import { setMapInstance, viewBounds } from "../../map/instance";
import { boxRing, RegionSync } from "../../map/regionSync";
import { useStore } from "../../store";
import { flush, summary, TestEngine } from "../../test/fakeEngine";
import { ExportPanel } from "../export/ExportPanel";
import { ExportRegionDetail } from "../export/ExportRegionDetail";
import { detailEstimate, exportPixelKm, REGION_MAX_PIXEL_KM } from "../export/kinds";
import { areaDetail, boundsOf, boxSizeKm, coveredShare, exportRegion, normalizeBounds, planSummary, regionExportSize } from "./regionDetail";
import { RegionDetailControls } from "./RegionDetailControls";

(globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;

const view: [number, number, number, number] = [146.6, 47.5, 147.8, 48.3];

function plan(over: Partial<DetailRegionPlan> = {}): DetailRegionPlan {
  return { widthKm: 90, heightKm: 89, level: 3, resM: 62.5, options: [], stored: false, flat: false, patches: [0, 1, 6, 30], cached: 2, estimateSeconds: 125, bytes: 30 * 2359296, benefit: 1, refused: null, ...over };
}

function region(over: Partial<DetailRegion> = {}): DetailRegion {
  return { id: 7, worldId: "w1", bounds: view, level: 3, resM: 62.5, stored: false, storedBytes: 0, state: "solving", total: 37, done: 0, widthKm: 90, heightKm: 89, benefit: 1, ...over };
}

class RegionEngine extends TestEngine {
  regions: DetailRegion[] = [];
  detailRegionPlan = vi.fn(async (_world: string, _bounds: [number, number, number, number]) => plan());
  detailRegionGenerate = vi.fn(async (worldId: string, bounds: [number, number, number, number]) => {
    const r = region({ worldId, bounds });
    this.regions = [r];
    return r;
  });
  detailRegionRemove = vi.fn(async (id: number) => {
    const had = this.regions.some((r) => r.id === id);
    this.regions = this.regions.filter((r) => r.id !== id);
    return had;
  });
  detailStatus = vi.fn(async (): Promise<DetailStatus> => ({ version: 1, pending: 0, patches: 0, bytes: 0, solved: 0, lastBatchMs: 0, maxLevel: 2, regions: this.regions }));
}

let eng: RegionEngine;
let container: HTMLDivElement;
let root: Root;

function button(text: string): HTMLButtonElement {
  const b = Array.from(container.querySelectorAll("button")).find((x) => x.textContent?.trim() === text);
  if (!b) throw new Error(`No button "${text}" in: ${container.textContent}`);
  return b;
}

async function click(text: string): Promise<void> {
  await act(async () => {
    button(text).click();
    await flush();
  });
}

beforeEach(() => {
  eng = new RegionEngine();
  setEngine(eng);
  setMapInstance({
    getBounds: () => ({ getWest: () => view[0], getSouth: () => view[1], getEast: () => view[2], getNorth: () => view[3] }),
    fitBounds: vi.fn(),
  } as unknown as MlMap);
  useStore.setState({ world: summary("w1", ["terrain", "hydrology"]), detailRegions: [], regionCandidate: null, regionDrag: null, tool: "inspect", detailRelief: true, exportResult: null });
  container = document.createElement("div");
  document.body.append(container);
  root = createRoot(container);
});

afterEach(() => {
  act(() => root.unmount());
  container.remove();
  setMapInstance(null);
});

describe("high-detail area flow", () => {
  it("plans the current view, generates it, shows progress, then removes it", async () => {
    act(() => root.render(<RegionDetailControls />));
    await click("Generate high detail for this area");
    expect(eng.detailRegionPlan).toHaveBeenCalledWith("w1", view);
    expect(container.textContent).toContain("90 × 89 km at 62.5 m: 37 patches to solve, about 2 min, 68 MB.");

    await click("Generate");
    expect(eng.detailRegionGenerate).toHaveBeenCalledWith("w1", view);
    expect(useStore.getState().regionCandidate).toBeNull();
    expect(container.textContent).toContain("Solving 0/37 · 62.5 m");
    expect(container.querySelector('[role="progressbar"]')?.getAttribute("aria-valuenow")).toBe("0");

    act(() => useStore.setState({ detailRegions: [region({ done: 20 })] }));
    expect(container.textContent).toContain("Solving 20/37");
    expect(container.querySelector('[role="progressbar"]')?.getAttribute("aria-valuenow")).toBe("54");

    act(() => useStore.setState({ detailRegions: [region({ state: "ready", done: 37 })] }));
    expect(container.textContent).toContain("High detail ready · 62.5 m");
    expect(container.querySelector('[role="progressbar"]')).toBeNull();

    await click("Remove");
    expect(eng.detailRegionRemove).toHaveBeenCalledWith(7);
    expect(useStore.getState().detailRegions).toEqual([]);
    expect(container.textContent).not.toContain("High detail ready");
  });

  it("announces a solving area's progress in the list", () => {
    useStore.setState({ detailRegions: [region({ done: 4 })] });
    act(() => root.render(<RegionDetailControls />));
    expect(container.querySelector('.region-list [role="status"]')?.textContent).toContain("4 of 37 patches solved");
  });

  it("cancels a region that is still solving", async () => {
    useStore.setState({ detailRegions: [region({ done: 3 })] });
    act(() => root.render(<RegionDetailControls />));
    await click("Cancel");
    expect(eng.detailRegionRemove).toHaveBeenCalledWith(7);
    expect(useStore.getState().detailRegions).toEqual([]);
  });

  it("shows the engine's refusal and keeps Generate disabled", async () => {
    eng.detailRegionPlan.mockResolvedValueOnce(plan({ widthKm: 400, refused: "The area is 400 km across; high detail covers at most 200 km. Zoom in further." }));
    act(() => root.render(<RegionDetailControls />));
    await click("Generate high detail for this area");
    expect(container.textContent).toContain("high detail covers at most 200 km");
    expect(button("Generate").disabled).toBe(true);
    await click("Discard");
    expect(useStore.getState().regionCandidate).toBeNull();
  });

  const gb = 1 << 30;
  const continent = plan({
    widthKm: 5000,
    heightKm: 4000,
    level: 1,
    resM: 1000,
    patches: [42, 212, 0, 0],
    estimateSeconds: 553,
    bytes: 0.36 * gb,
    stored: true,
    benefit: 0.23,
    options: [
      { level: 0, resM: 4000, patches: [36, 0, 0, 0], cached: 0, estimateSeconds: 40, bytes: 30 << 20, stored: true },
      { level: 1, resM: 1000, patches: [42, 212, 0, 0], cached: 0, estimateSeconds: 553, bytes: 0.36 * gb, stored: true },
      { level: 2, resM: 250, patches: [46, 231, 2279, 0], cached: 0, estimateSeconds: 6838, bytes: 3.7 * gb, stored: true },
      { level: 3, resM: 62.5, patches: [0, 0, 0, 31299], cached: 0, estimateSeconds: 90000, bytes: 48 * gb, stored: true, refused: "Needs about 48.0 GB of disk; 12.1 GB is available for detailed areas." },
    ],
  });

  it("offers a continent at every resolution that fits, and generates the picked one", async () => {
    eng.detailRegionPlan.mockResolvedValueOnce(continent);
    act(() => root.render(<RegionDetailControls />));
    await click("Generate high detail for this area");
    expect(container.textContent).toContain("5,000 × 4,000 km at 1 km: 254 patches to solve, about 9 min, 369 MB on disk.");
    expect(container.textContent).toContain("reshapes only about 23% of it");
    expect(container.textContent).toContain("250 m: about 1.9 h, 3.7 GB on disk");
    expect(container.textContent).toContain("62.5 m: Needs about 48.0 GB of disk");
    const radios = [...container.querySelectorAll<HTMLInputElement>('input[type="radio"]')];
    expect(radios.map((radio) => [radio.checked, radio.disabled])).toEqual([
      [false, false],
      [true, false],
      [false, false],
      [false, true],
    ]);
    await act(async () => radios[2]!.click());
    expect(container.textContent).toContain("5,000 × 4,000 km at 250 m: 2556 patches to solve, about 1.9 h, 3.7 GB on disk.");
    await click("Generate");
    expect(eng.detailRegionGenerate).toHaveBeenCalledWith("w1", view, 2);
  });

  it("leads from flat land to the nearest rugged or high land", async () => {
    const nearest: [number, number, number, number] = [100, 20, 102, 21];
    eng.detailRegionPlan.mockResolvedValueOnce(plan({ flat: true, refused: "None of this area is rugged or high land", benefit: 0, nearest: { bounds: nearest, distanceKm: 1234 } }));
    act(() => root.render(<RegionDetailControls />));
    await click("Generate high detail for this area");
    expect(container.textContent).toContain("too flat or under water");
    expect(container.querySelector(".region-candidate .error")).toBeNull();
    expect(() => button("Generate")).toThrow();
    await click("Go to the nearest rugged or high land (1,234 km away)");
    expect(eng.detailRegionPlan).toHaveBeenLastCalledWith("w1", nearest);
    expect(button("Generate").disabled).toBe(false);
  });

  it("pauses, explains a full disk, and resumes", async () => {
    const pause = vi.fn(async (_id: number, _paused: boolean) => true);
    (eng as { detailRegionPause?: typeof pause }).detailRegionPause = pause;
    eng.regions = [region({ state: "paused", done: 5, error: "The disk is too full to go on." })];
    useStore.setState({ detailRegions: [region({ done: 5 })] });
    act(() => root.render(<RegionDetailControls />));
    await click("Pause");
    expect(pause).toHaveBeenCalledWith(7, true);
    expect(container.textContent).toContain("Paused 5/37");
    expect(container.textContent).toContain("The disk is too full to go on.");
    await click("Resume");
    expect(pause).toHaveBeenCalledWith(7, false);
  });

  it("asks to generate areas of another version again, and shows the space areas use", async () => {
    useStore.setState({ detailRegions: [region({ state: "outdated" }), region({ id: 8, worldId: "", state: "saved", resM: 1000, storedBytes: 2 * gb })] });
    act(() => root.render(<RegionDetailControls />));
    expect(container.textContent).toContain("Made by another version of the app: generate it again");
    expect(container.textContent).toContain("Another world: High detail saved · 1 km · 90 × 89 km · 2.0 GB");
    await click("Generate again");
    await click("Generate");
    expect(eng.detailRegionRemove).toHaveBeenCalledWith(7);
  });

  it("says what an area waits for and which world it belongs to", async () => {
    useStore.setState({
      detailRegions: [region({ state: "queued", waiting: "Waits for another area to finish." }), region({ id: 8, worldId: "", state: "saved", worldLabel: "seed atlas, 120 million years", waiting: undefined })],
    });
    act(() => root.render(<RegionDetailControls />));
    expect(container.textContent).toContain("Waits for another area to finish.");
    expect(container.textContent).toContain("Another world (seed atlas, 120 million years): High detail saved");
  });

  it("lists other worlds' regions, which share the memory budget, so they can be removed", async () => {
    useStore.setState({ detailRegions: [region({ worldId: "other" })] });
    act(() => root.render(<RegionDetailControls />));
    expect(container.textContent).toContain("Another world: Solving 0/37");
    await click("Cancel");
    expect(eng.detailRegionRemove).toHaveBeenCalledWith(7);
  });

  it("shows a failed region with its reason", () => {
    useStore.setState({ detailRegions: [region({ state: "failed", error: "Solving failed: out of memory" })] });
    act(() => root.render(<RegionDetailControls />));
    expect(container.textContent).toContain("Solving failed: out of memory");
    expect(button("Remove")).toBeTruthy();
  });

  it("starts a region once even when Generate is pressed twice", async () => {
    let release: (r: DetailRegion) => void = () => {};
    eng.detailRegionGenerate.mockImplementationOnce(() => new Promise((resolve) => (release = resolve)));
    act(() => root.render(<RegionDetailControls />));
    await click("Generate high detail for this area");
    await click("Generate");
    expect(button("Starting…").disabled).toBe(true);
    await act(async () => {
      button("Starting…").click();
      await flush();
    });
    expect(eng.detailRegionGenerate).toHaveBeenCalledTimes(1);
    await act(async () => {
      release(region());
      await flush();
    });
    expect(useStore.getState().regionCandidate).toBeNull();
  });

  it("keeps the controls, and Cancel, with detail relief off", () => {
    useStore.setState({ detailRelief: false, detailRegions: [region({ done: 3 })] });
    act(() => root.render(<RegionDetailControls />));
    expect(container.textContent).toContain("Turn on Detailed mountains");
    expect(button("Cancel")).toBeTruthy();
  });

  it("exports a ready area: crop, detail erosion and 62.5 m pixels preset on the Export tab", async () => {
    useStore.setState({ detailRegions: [region({ state: "ready", done: 37 })] });
    useStore.getState().setExport({ kind: "stepMapPng", projection: "robinson", width: 4096, height: 2048, detailErosion: false });
    act(() => root.render(<RegionDetailControls />));
    await click("Export this area");
    const d = useStore.getState().exportDraft;
    expect(useStore.getState().tab).toBe("export");
    expect(d.kind).toBe("heightmapPng16");
    expect(d.projection).toBe("equirectangular");
    expect(d.crop).toEqual(view);
    expect(d.detailErosion).toBe(true);
    expect({ width: d.width, height: d.height }).toEqual(regionExportSize(view, 6371));
  });

  it("toggles the draw tool", async () => {
    act(() => root.render(<RegionDetailControls />));
    await click("Draw area");
    expect(useStore.getState().tool).toBe("detail-area");
    expect(container.textContent).toContain("Drag a rectangle on the map.");
    await click("Drawing… (Esc)");
    expect(useStore.getState().tool).toBe("inspect");
  });
});

describe("export dialog high-detail row", () => {
  const crop: [number, number, number, number] = [147.0, 47.8, 147.4, 48.0];
  const fine = { kind: "heightmapPng16" as const, projection: "equirectangular" as const, crop, width: 512, height: 360, detailErosion: true };

  it("generates high detail for the export crop and shows its progress", async () => {
    useStore.getState().setExport(fine);
    act(() => root.render(<ExportRegionDetail />));
    expect(container.textContent).toContain("exported from 250 m relief");
    await click("Generate high detail for this area");
    expect(eng.detailRegionGenerate).toHaveBeenCalledWith("w1", crop);
    expect(container.textContent).toContain("High detail is still solving here (0/37)");
    expect(container.textContent).toContain("wait until it is ready");
  });

  it("shows a refusal for the crop", async () => {
    eng.detailRegionPlan.mockResolvedValueOnce(plan({ refused: "At most 8 high-detail areas are kept. Remove one first." }));
    useStore.getState().setExport(fine);
    act(() => root.render(<ExportRegionDetail />));
    await click("Generate high detail for this area");
    expect(container.textContent).toContain("Remove one first.");
    expect(eng.detailRegionGenerate).not.toHaveBeenCalled();
  });

  it("turns detail erosion on for a ready area instead of exporting it interpolated", async () => {
    useStore.setState({ detailRegions: [region({ state: "ready" })] });
    useStore.getState().setExport({ ...fine, detailErosion: false });
    act(() => root.render(<ExportRegionDetail />));
    expect(container.textContent).toContain("Detail erosion is off");
    await click("Use high detail");
    expect(useStore.getState().exportDraft.detailErosion).toBe(true);
    expect(container.textContent).toContain("The high-detail area covers the whole image: 62.5 m detail erosion.");
  });

  it("offers the pixel size the 62.5 m detail needs", async () => {
    useStore.setState({ detailRegions: [region({ state: "ready" })] });
    useStore.getState().setExport({ ...fine, width: 64, height: 32 });
    act(() => root.render(<ExportRegionDetail />));
    expect(container.textContent).toContain("the 62.5 m detail is not used");
    const size = regionExportSize(crop, 6371);
    await click(`Set ${size.width} × ${size.height} px`);
    expect(useStore.getState().exportDraft.width).toBe(size.width);
    expect(container.textContent).toContain("covers the whole image");
  });

  it("offers to export just the high-detail area when the crop is too wide for 62.5 m pixels", async () => {
    const wide: [number, number, number, number] = [140, 40, 152, 50];
    useStore.setState({ detailRegions: [region({ state: "ready" })] });
    useStore.getState().setExport({ ...fine, crop: wide, width: 4096, height: 4096 });
    act(() => root.render(<ExportRegionDetail />));
    expect(container.textContent).toContain("this crop is too wide");
    expect(container.textContent).not.toContain("Set ");
    await click("Export just the high-detail area (90 × 89 km)");
    expect(useStore.getState().exportDraft.crop).toEqual(view);
    expect(exportPixelKm(useStore.getState().exportDraft, 6371)).toBeLessThanOrEqual(REGION_MAX_PIXEL_KM);
  });

  it("says what the file contains where detail erosion leaves low land and water plain", () => {
    useStore.getState().setExport(fine);
    useStore.setState({ exportResult: { files: ["h.png"], millis: 10, detail: { km: 0.0625, levels: [{ km: 0.0625, share: 0.6 }, { km: null, share: 0.4 }] } } });
    act(() => root.render(<ExportPanel />));
    expect(container.textContent).toContain("Relief in the file: 62.5 m detail erosion over 60%, no detail erosion (low relief or water) over 40%.");
    act(() => useStore.setState({ exportResult: { files: ["h.png"], millis: 10, detail: { km: null, levels: [{ km: null, share: 1 }] } } }));
    expect(container.textContent).toContain("Relief in the file: no detail erosion (low relief or water).");
  });

  it("sizes the export of an area by its resolution", () => {
    const box: [number, number, number, number] = [-25, -18, 20, 18];
    const pixel = (resM: number) => exportPixelKm({ projection: "equirectangular", crop: box, ...regionExportSize(box, 6371, resM) }, 6371);
    expect(pixel(4000)).toBeCloseTo(2.5, 2);
    expect(pixel(1000)).toBeCloseTo(0.8, 2);
    expect(pixel(250)).toBeCloseTo(0.25, 2);
    expect(regionExportSize(box, 6371, 62.5).width).toBe(65536);
    expect(pixel(62.5)).toBeLessThanOrEqual(REGION_MAX_PIXEL_KM);
    useStore.setState({ detailRegions: [region({ state: "ready", resM: 1000, level: 1, bounds: box })] });
    useStore.getState().setExport({ ...fine, crop: box, width: 4096, height: 3277 });
    act(() => root.render(<ExportRegionDetail />));
    expect(container.textContent).toContain("the 1 km detail is not used (it needs ≤ 900 m per pixel)");
  });

  it("does not count what an area has solved in the export's time", () => {
    const at = (share: number) => detailEstimate({ projection: "equirectangular", crop: [0, 0, 40, 40], width: 5000, height: 5000 }, false, 6371, share).text;
    expect(at(0)).toContain("up to ~");
    expect(at(1)).toContain("already solved by the high-detail area");
  });

  it("offers finer detail where a coarser area covers a sharp export", () => {
    useStore.setState({ detailRegions: [region({ state: "ready", resM: 1000, level: 1 })] });
    useStore.getState().setExport(fine);
    act(() => root.render(<ExportRegionDetail />));
    expect(container.textContent).toContain("has 1 km detail: it is exported from 250 m relief, interpolated");
    expect(button("Generate high detail for this area")).toBeTruthy();
  });

  it("states partial coverage, offers to generate the whole crop, and names kinds that ignore detail relief", async () => {
    useStore.setState({ detailRegions: [region({ state: "ready", bounds: [147.0, 47.8, 147.2, 48.0] })] });
    useStore.getState().setExport(fine);
    act(() => root.render(<ExportRegionDetail />));
    expect(container.textContent).toContain("covers about 50% of the image (62.5 m detail erosion); the rest gets 250 m");
    await click("Generate high detail for this area");
    expect(eng.detailRegionGenerate).toHaveBeenCalledWith("w1", crop);
    act(() => useStore.setState({ detailRegions: [region({ state: "ready", bounds: [147.0, 47.8, 147.2, 48.0] })] }));
    act(() => useStore.getState().setExport({ kind: "poster" }));
    expect(container.textContent).toContain("does not use detail relief");
  });

  it("names kinds without detail relief even when they cannot be cropped", () => {
    useStore.setState({ detailRegions: [region({ state: "ready" })] });
    for (const kind of ["terrainTiles", "cubeMap"] as const) {
      useStore.getState().setExport({ kind, crop: undefined });
      act(() => root.render(<ExportRegionDetail />));
      expect(container.textContent).toContain("does not use detail relief, so high-detail areas are not in this file");
    }
  });

  it("reports detail only for colour maps with relief in them, and adds hillshade to export one", async () => {
    useStore.setState({ detailRegions: [region({ state: "ready" })] });
    useStore.getState().setExport({ ...fine, kind: "colorMap", layer: "biome", hillshade: false });
    act(() => root.render(<ExportRegionDetail />));
    expect(container.textContent).toContain("This layer has no relief in it");
    await click("Blend hillshade");
    expect(useStore.getState().exportDraft.hillshade).toBe(true);
    expect(container.textContent).toContain("The high-detail area covers the whole image: 62.5 m detail erosion.");
    act(() => useStore.getState().setExport({ hillshade: false, layer: "satellite" }));
    expect(container.textContent).toContain("The high-detail area covers the whole image: 62.5 m detail erosion.");
    act(() => useStore.getState().setExport({ layer: "temperature:annual", crop: undefined, projection: "azimuthalEquidistant" }));
    await click("Export high-detail area 1 (90 × 89 km)");
    expect(useStore.getState().exportDraft).toMatchObject({ kind: "colorMap", layer: "temperature:annual", hillshade: true, crop: view });
  });

  it("lists ready areas to export when nothing is cropped", async () => {
    useStore.setState({ detailRegions: [region({ state: "ready" })] });
    useStore.getState().setExport({ ...fine, crop: undefined, projection: "azimuthalEquidistant" });
    act(() => root.render(<ExportRegionDetail />));
    expect(container.textContent).toContain("sharpen only an export cropped to them");
    await click("Export high-detail area 1 (90 × 89 km)");
    expect(useStore.getState().exportDraft.crop).toEqual(view);
    expect(useStore.getState().exportDraft.projection).toBe("equirectangular");
  });

  it("turns Export off for a crop across the antimeridian and offers each side", async () => {
    useStore.getState().setExport({ ...fine, crop: [179.8, 10, 180.2, 10.2], outPath: "/tmp/h.png" });
    act(() => root.render(<ExportPanel />));
    expect(container.textContent).toContain("Export is off: the crop crosses the 180° meridian");
    expect(button("Export").disabled).toBe(true);
    await click("Crop to the part east of 180°");
    expect(useStore.getState().exportDraft.crop).toEqual([-180, 10, -179.8, 10.2]);
    expect(button("Export").disabled).toBe(false);
  });

  it("offers both sides, at their full height, when the crop comes from a view across the antimeridian", async () => {
    setMapInstance({ getBounds: () => ({ getWest: () => 530, getSouth: () => -90, getEast: () => 560, getNorth: () => 90 }) } as unknown as MlMap);
    useStore.getState().setExport({ ...fine, crop: undefined, outPath: "/tmp/h.png" });
    act(() => root.render(<ExportPanel />));
    const toggle = [...container.querySelectorAll("label")].find((label) => label.textContent?.includes("Crop to current map view"))!;
    await act(async () => toggle.querySelector("input")!.click());
    expect(useStore.getState().exportDraft.crop).toEqual([170, -90, 200, 90]);
    expect(button("Export").disabled).toBe(true);
    await click("Crop to the part west of 180°");
    expect(useStore.getState().exportDraft.crop).toEqual([170, -90, 180, 90]);
    expect(button("Export").disabled).toBe(false);
    await act(async () => useStore.getState().setExport({ crop: [170, -90, 200, 90] }));
    await click("Crop to the part east of 180°");
    expect(useStore.getState().exportDraft.crop).toEqual([-180, -90, -160, 90]);
  });

  it("exports an area across the antimeridian as its two sides", async () => {
    const across: [number, number, number, number] = [179.8, 10, 180.2, 10.2];
    useStore.setState({ detailRegions: [region({ state: "ready", bounds: across })] });
    act(() => root.render(<RegionDetailControls />));
    expect(container.textContent).not.toContain("Export this area");
    await click("Export the part west of 180°");
    expect(useStore.getState().exportDraft.crop).toEqual([179.8, 10, 180, 10.2]);
    await click("Export the part east of 180°");
    expect(useStore.getState().exportDraft.crop).toEqual([-180, 10, -179.8, 10.2]);
    useStore.getState().setExport({ crop: undefined, projection: "azimuthalEquidistant" });
    act(() => root.render(<ExportRegionDetail />));
    expect(container.textContent).toContain("Export high-detail area 1 west of 180°");
    expect(container.textContent).toContain("Export high-detail area 1 east of 180°");
  });

  it("says what the exported file contains", () => {
    useStore.getState().setExport(fine);
    useStore.setState({ exportResult: { files: ["h.png", "h.json"], millis: 1200, detail: { km: 0.25, levels: [{ km: 0.0625, share: 0.8 }, { km: 0.25, share: 0.2 }] } } });
    act(() => root.render(<ExportPanel />));
    expect(container.textContent).toContain("Relief in the file: 62.5 m detail erosion over 80%, 250 m detail erosion over 20%.");
  });
});

describe("map drawing and polling", () => {
  function fakeMap() {
    const canvas = document.createElement("div");
    document.body.append(canvas);
    canvas.getBoundingClientRect = () => ({ left: 0, top: 0, width: 400, height: 300, right: 400, bottom: 300, x: 0, y: 0, toJSON: () => ({}) });
    const setData = vi.fn();
    const map = {
      getLayer: () => undefined,
      addLayer: vi.fn(),
      getSource: () => ({ type: "geojson", setData }),
      addSource: vi.fn(),
      getCanvasContainer: () => canvas,
      unproject: ([x, y]: [number, number]) => ({ lng: 140 + x / 100, lat: 50 - y / 100 }),
      dragPan: { disable: vi.fn(), enable: vi.fn() },
      touchZoomRotate: { disable: vi.fn(), enable: vi.fn() },
    };
    return { map: map as unknown as MlMap, canvas, setData };
  }
  const pointer = (type: string, x: number, y: number) => {
    const e = new MouseEvent(type, { clientX: x, clientY: y, bubbles: true, button: 0 });
    Object.defineProperty(e, "pointerId", { value: 1 });
    return e;
  };

  it("draws a rectangle with the pointer, shows it live and proposes it on release", async () => {
    const { map, canvas } = fakeMap();
    useStore.setState({ tool: "detail-area" });
    act(() => root.render(<RegionSync map={map} />));
    expect(map.dragPan.disable).toHaveBeenCalled();
    act(() => {
      canvas.dispatchEvent(pointer("pointerdown", 100, 100));
      canvas.dispatchEvent(pointer("pointermove", 200, 150));
    });
    expect(useStore.getState().regionDrag).toEqual([141, 48.5, 142, 49]);
    await act(async () => {
      canvas.dispatchEvent(pointer("pointerup", 300, 200));
      await flush();
    });
    expect(useStore.getState().tool).toBe("inspect");
    expect(eng.detailRegionPlan).toHaveBeenCalledWith("w1", [141, 48, 143, 49]);
    expect(map.dragPan.enable).toHaveBeenCalled();
    canvas.remove();
  });

  it("keeps the click that ends a drawing from the map, but not a later click", async () => {
    vi.useFakeTimers();
    try {
      const { map, canvas } = fakeMap();
      const surface = document.createElement("canvas");
      canvas.append(surface);
      const mapClick = vi.fn();
      canvas.addEventListener("click", mapClick);
      useStore.setState({ tool: "detail-area" });
      act(() => root.render(<RegionSync map={map} />));
      await act(async () => {
        surface.dispatchEvent(pointer("pointerdown", 100, 100));
        surface.dispatchEvent(pointer("pointerup", 300, 200));
        surface.dispatchEvent(new MouseEvent("click", { bubbles: true, clientX: 300, clientY: 200 }));
        await Promise.resolve();
      });
      expect(useStore.getState().tool).toBe("inspect");
      expect(mapClick).not.toHaveBeenCalled();
      act(() => {
        vi.advanceTimersByTime(1000);
      });
      surface.dispatchEvent(new MouseEvent("click", { bubbles: true, clientX: 10, clientY: 10 }));
      expect(mapClick).toHaveBeenCalledTimes(1);
      act(() => useStore.setState({ tool: "detail-area" }));
      act(() => useStore.setState({ tool: "inspect" }));
      surface.dispatchEvent(new MouseEvent("click", { bubbles: true, clientX: 10, clientY: 10 }));
      expect(mapClick).toHaveBeenCalledTimes(2);
      canvas.remove();
    } finally {
      vi.useRealTimers();
    }
  });

  it("stops the browser's touch panning while drawing and restores it afterwards", () => {
    const { map, canvas } = fakeMap();
    canvas.style.touchAction = "pan-x pan-y";
    act(() => root.render(<RegionSync map={map} />));
    act(() => useStore.setState({ tool: "detail-area" }));
    expect(canvas.style.touchAction).toBe("none");
    act(() => useStore.setState({ tool: "inspect" }));
    expect(canvas.style.touchAction).toBe("pan-x pan-y");
    canvas.remove();
  });

  it("polls one request at a time", async () => {
    vi.useFakeTimers();
    try {
      const { map, canvas } = fakeMap();
      let answer: (status: DetailStatus) => void = () => {};
      eng.regions = [region()];
      useStore.setState({ detailRegions: [region()] });
      act(() => root.render(<RegionSync map={map} />));
      await act(async () => {
        await Promise.resolve();
      });
      eng.detailStatus.mockClear();
      eng.detailStatus.mockImplementationOnce(() => new Promise((resolve) => (answer = resolve)));
      await act(async () => {
        vi.advanceTimersByTime(3500);
        await Promise.resolve();
      });
      expect(eng.detailStatus).toHaveBeenCalledTimes(1);
      await act(async () => {
        answer({ version: 1, pending: 0, patches: 0, bytes: 0, solved: 0, lastBatchMs: 0, maxLevel: 2, regions: [region({ done: 3 })] });
        await vi.advanceTimersByTimeAsync(1000);
      });
      expect(eng.detailStatus).toHaveBeenCalledTimes(2);
      canvas.remove();
    } finally {
      vi.useRealTimers();
    }
  });

  it("re-reads the areas when another world opens, so areas of an unloaded world show as lost", async () => {
    const { map, canvas } = fakeMap();
    const dropped = "Dropped: the world was unloaded to free memory. Open it again and generate this area again.";
    useStore.setState({ detailRegions: [region({ state: "ready" })] });
    act(() => root.render(<RegionSync map={map} />));
    eng.detailStatus.mockResolvedValue({ version: 1, pending: 0, patches: 0, bytes: 0, solved: 0, lastBatchMs: 0, maxLevel: 2, regions: [region({ state: "failed", error: dropped })] });
    await act(async () => {
      useStore.setState({ world: summary("w2", ["terrain", "hydrology"]) });
      await Promise.resolve();
      await Promise.resolve();
    });
    expect(useStore.getState().detailRegions[0]?.error).toBe(dropped);
    act(() => root.render(<RegionDetailControls />));
    expect(container.textContent).toContain(`Another world: ${dropped}`);
    canvas.remove();
  });

  it("generates a dropped area again over its bounds and replaces the failed row", async () => {
    const dropped = region({ id: 4, state: "failed", error: "Dropped: the world was unloaded to free memory. Open it again and generate this area again." });
    eng.regions = [dropped];
    useStore.setState({ detailRegions: [dropped] });
    act(() => root.render(<RegionDetailControls />));
    await click("Generate again");
    expect(useStore.getState().regionCandidate?.bounds).toEqual(view);
    await click("Generate");
    await flush();
    const regions = useStore.getState().detailRegions;
    expect(regions.some((r) => r.id === 4)).toBe(false);
    expect(regions.filter((r) => r.state !== "failed")).toHaveLength(1);
    expect(eng.detailRegionRemove).toHaveBeenCalledWith(4);
  });

  it("outlines failed areas apart from solving ones", () => {
    const { map, canvas, setData } = fakeMap();
    useStore.setState({ detailRegions: [region({ id: 1, state: "failed", error: "Solving failed: boom" }), region({ id: 2 }), region({ id: 3, state: "ready" })] });
    act(() => root.render(<RegionSync map={map} />));
    const data = setData.mock.calls.at(-1)?.[0] as GeoJSON.FeatureCollection;
    expect(data.features.map((f) => f.properties?.kind)).toEqual(["failed", "solving", "ready"]);
    canvas.remove();
  });

  it("cancels drawing with Esc wherever the focus is", () => {
    const { map, canvas } = fakeMap();
    useStore.setState({ tool: "detail-area" });
    act(() => root.render(<RegionSync map={map} />));
    const focused = document.createElement("button");
    document.body.append(focused);
    focused.focus();
    act(() => {
      canvas.dispatchEvent(pointer("pointerdown", 100, 100));
      focused.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true }));
    });
    expect(useStore.getState().tool).toBe("inspect");
    expect(useStore.getState().regionDrag).toBeNull();
    focused.remove();
    canvas.remove();
  });

  it("polls a solving region with detail relief off, and drops a stale proposal on a world change", async () => {
    vi.useFakeTimers();
    try {
      const { map, canvas } = fakeMap();
      eng.regions = [region({ done: 5 })];
      useStore.setState({ detailRelief: false, detailRegions: [region()], regionCandidate: { bounds: view, plan: plan(), error: null } });
      act(() => root.render(<RegionSync map={map} />));
      await act(async () => {
        vi.advanceTimersByTime(1100);
        await Promise.resolve();
      });
      expect(eng.detailStatus).toHaveBeenCalled();
      await act(async () => {
        await vi.runOnlyPendingTimersAsync();
      });
      expect(useStore.getState().detailRegions[0]?.done).toBe(5);
      act(() => useStore.setState({ world: summary("w2", ["terrain"]) }));
      expect(useStore.getState().regionCandidate).toBeNull();
      canvas.remove();
    } finally {
      vi.useRealTimers();
    }
  });
});

describe("region helpers", () => {
  it("orders drawn corners, handles the antimeridian and closes outlines", () => {
    expect(boundsOf([10, 5], [8, 7])).toEqual([8, 5, 10, 7]);
    expect(boundsOf([179, 5], [-179, 7])).toEqual([179, 5, 181, 7]);
    expect(boundsOf([170, 5], [190, 7])).toEqual([170, 5, 190, 7]);
    expect(boundsOf([-190, 5], [-170, 7])).toEqual([170, 5, 190, 7]);
    expect(normalizeBounds([175, 89.95, -175, 80])).toEqual([175, 80, 185, 89.9]);
    const ring = boxRing([0, 0, 2, 1], 4);
    expect(ring[0]).toEqual([0, 0]);
    expect(ring[ring.length - 1]).toEqual([0, 0]);
    expect(ring).toHaveLength(17);
  });

  it("keeps the view's true extent across the antimeridian", () => {
    setMapInstance({ getBounds: () => ({ getWest: () => 170, getSouth: () => -5, getEast: () => 190, getNorth: () => 5 }) } as unknown as MlMap);
    expect(viewBounds()).toEqual([170, -5, 190, 5]);
    setMapInstance({ getBounds: () => ({ getWest: () => -190, getSouth: () => -5, getEast: () => -170, getNorth: () => 5 }) } as unknown as MlMap);
    expect(viewBounds()).toEqual([170, -5, 190, 5]);
  });

  it("summarizes plans and measures coverage", () => {
    expect(planSummary(plan({ patches: [0, 0, 0, 0] }))).toBe("90 × 89 km at 62.5 m: already solved, ready at once. Detail erosion reshapes all of it: it is rugged or high land throughout.");
    expect(planSummary(plan({ benefit: 0.12 }))).toContain("Detail erosion reshapes only about 12% of it: it changes rugged and high land only, and low land and water keep their plain surface.");
    expect(coveredShare([region()], [146.7, 47.6, 147.0, 48.0])).toBe(1);
    expect(coveredShare([region()], [146.0, 47.6, 147.2, 48.0])).toBeCloseTo(0.5, 1);
    expect(coveredShare([region({ bounds: [179, 0, 181, 2] })], [-180, 0, -179, 2])).toBe(1);
    expect(areaDetail([region({ state: "ready" })], "w2", view).ready).toBe(0);
    expect(areaDetail([region()], "w1", view).solving).toHaveLength(1);
    const size = regionExportSize([147, 47.8, 147.4, 48], 6371);
    expect(size.width).toBe(Math.ceil((0.4 * ((Math.PI * 6371) / 180) * Math.cos((47.9 * Math.PI) / 180)) / 0.0625));
  });

  it("measures areas and export pixels on the world's own radius", async () => {
    const box: [number, number, number, number] = [147, 47.8, 147.4, 48];
    for (const scale of [0.5, 1.5, 2]) {
      const radiusKm = 6371 * scale;
      useStore.setState({ world: { ...summary("w1", ["terrain", "hydrology"]), radiusKm }, detailRegions: [region({ state: "ready", bounds: box })], exportDraft: { ...useStore.getState().exportDraft, kind: "heightmapPng16", projection: "equirectangular", crop: undefined } });
      expect(boxSizeKm(box, radiusKm).widthKm).toBeCloseTo(boxSizeKm(box, 6371).widthKm * scale, 6);
      exportRegion(useStore.getState().detailRegions[0]!);
      const d = useStore.getState().exportDraft;
      expect(exportPixelKm(d, radiusKm)).toBeLessThanOrEqual(REGION_MAX_PIXEL_KM);
      expect(exportPixelKm(d, radiusKm)).toBeGreaterThan(0.06);
      expect(d.width).toBe(regionExportSize(box, radiusKm).width);
      act(() => root.render(<ExportRegionDetail />));
      expect(container.textContent).toContain("The high-detail area covers the whole image");
      expect(container.textContent).not.toContain("is not used");
    }
  });
});
