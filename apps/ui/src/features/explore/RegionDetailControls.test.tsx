import type { DetailRegion, DetailRegionPlan, DetailStatus } from "@terraforge/engine-api";
import type { Map as MlMap } from "maplibre-gl";
import { act } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { setEngine } from "../../engine";
import { setMapInstance } from "../../map/instance";
import { boxRing } from "../../map/regionSync";
import { useStore } from "../../store";
import { flush, summary, TestEngine } from "../../test/fakeEngine";
import { ExportRegionDetail } from "../export/ExportRegionDetail";
import { boundsOf, planSummary, regionCovering } from "./regionDetail";
import { RegionDetailControls } from "./RegionDetailControls";

(globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;

const view: [number, number, number, number] = [146.6, 47.5, 147.8, 48.3];

function plan(over: Partial<DetailRegionPlan> = {}): DetailRegionPlan {
  return { widthKm: 90, heightKm: 89, maxKm: 200, resM: 62.5, patches: [0, 1, 6, 30], cached: 2, estimateSeconds: 125, bytes: 30 * 2359296, refused: null, ...over };
}

function region(over: Partial<DetailRegion> = {}): DetailRegion {
  return { id: 7, worldId: "w1", bounds: view, resM: 62.5, state: "solving", total: 37, done: 0, ...over };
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
  useStore.setState({ world: summary("w1", ["terrain", "hydrology"]), detailRegions: [], regionCandidate: null, tool: "inspect" });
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

  it("only lists the current world's regions", () => {
    useStore.setState({ detailRegions: [region({ worldId: "other" })] });
    act(() => root.render(<RegionDetailControls />));
    expect(container.textContent).not.toContain("Solving");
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

  it("generates high detail for the export crop", async () => {
    act(() => root.render(<ExportRegionDetail bounds={crop} />));
    expect(container.textContent).toContain("exported from 250 m relief");
    await click("Generate high detail for this area");
    expect(eng.detailRegionGenerate).toHaveBeenCalledWith("w1", crop);
    expect(container.textContent).toContain("Solving high detail 0/37");
  });

  it("says when a ready region covers the crop", () => {
    useStore.setState({ detailRegions: [region({ state: "ready" })] });
    act(() => root.render(<ExportRegionDetail bounds={crop} />));
    expect(container.textContent).toContain("High detail (62.5 m) is ready for this area.");
  });
});

describe("region helpers", () => {
  it("orders drawn corners and closes outlines", () => {
    expect(boundsOf([10, 5], [8, 7])).toEqual([8, 5, 10, 7]);
    const ring = boxRing([0, 0, 2, 1], 4);
    expect(ring[0]).toEqual([0, 0]);
    expect(ring[ring.length - 1]).toEqual([0, 0]);
    expect(ring).toHaveLength(17);
  });

  it("summarizes plans and finds covering regions", () => {
    expect(planSummary(plan({ patches: [0, 0, 0, 0] }))).toBe("90 × 89 km at 62.5 m: already solved, ready at once.");
    expect(regionCovering([region()], "w1", [146.7, 47.6, 147.0, 48.0])?.id).toBe(7);
    expect(regionCovering([region()], "w1", [140, 47.6, 147.0, 48.0])).toBeNull();
    expect(regionCovering([region()], "w2", [146.7, 47.6, 147.0, 48.0])).toBeNull();
  });
});
