import { act } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterEach, beforeEach, describe, expect, it } from "vitest";
import { useStore } from "../../store";
import { buildRequest } from "./actions";
import { ExportPanel } from "./ExportPanel";

(globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;

const initial = useStore.getState().exportDraft;
const crop: [number, number, number, number] = [10, -20, 40, 5];
let container: HTMLDivElement;
let root: Root;

function cropToggle(): HTMLInputElement {
  const label = Array.from(container.querySelectorAll("label.toggle")).find((l) => l.textContent?.includes("Crop to current map view"));
  const input = label?.querySelector("input");
  if (!input) throw new Error("The crop toggle is not rendered.");
  return input;
}

function projectionSelect(): HTMLSelectElement {
  const select = Array.from(container.querySelectorAll("select")).find((s) => Array.from(s.options).some((o) => o.value === "orthographic"));
  if (!select) throw new Error("The projection select is not rendered.");
  return select;
}

function chooseProjection(projection: string): void {
  act(() => {
    const select = projectionSelect();
    select.value = projection;
    select.dispatchEvent(new Event("change", { bubbles: true }));
  });
}

describe("ExportPanel crop control", () => {
  beforeEach(() => {
    useStore.setState({ exportDraft: { ...initial, kind: "poster", projection: "equirectangular", crop, outPath: "poster.svg" } });
    container = document.createElement("div");
    document.body.append(container);
    root = createRoot(container);
    act(() => root.render(<ExportPanel />));
  });

  afterEach(() => {
    act(() => root.unmount());
    container.remove();
  });

  it("is enabled and shows the bounds for a projection that supports cropping", () => {
    expect(cropToggle().disabled).toBe(false);
    expect(cropToggle().checked).toBe(true);
    expect(container.textContent).toContain("W 10° S -20° E 40° N 5°");
    expect(buildRequest().crop).toEqual(crop);
  });

  it("is disabled with an explanation for a globe projection and the crop is not sent", () => {
    chooseProjection("orthographic");
    expect(cropToggle().disabled).toBe(true);
    expect(cropToggle().checked).toBe(false);
    expect(container.textContent).toContain("Cropping isn't available in the Orthographic projection. Choose Equirectangular or Mercator to crop; your crop is kept.");
    expect(container.textContent).not.toContain("W 10°");
    expect(buildRequest().crop).toBeUndefined();
  });

  it("keeps the crop across projection switches and restores it", () => {
    chooseProjection("azimuthalEquidistant");
    expect(useStore.getState().exportDraft.crop).toEqual(crop);
    chooseProjection("mercator");
    expect(cropToggle().disabled).toBe(false);
    expect(cropToggle().checked).toBe(true);
    expect(container.textContent).toContain("W 10° S -20° E 40° N 5°");
    expect(buildRequest()).toMatchObject({ projection: "mercator", crop });
  });
});
