import { act } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterEach, beforeEach, describe, expect, it } from "vitest";
import { setEngine } from "../../engine";
import { useStore } from "../../store";
import { TestEngine } from "../../test/fakeEngine";
import { LayersPanel } from "./LayersPanel";

(globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;

describe("choice of map", () => {
  let root: Root;
  let host: HTMLElement;
  beforeEach(async () => {
    setEngine(new TestEngine());
    useStore.setState({ projection: "globe", flatProjection: "equirectangular" });
    host = document.body.appendChild(document.createElement("div"));
    root = createRoot(host);
    await act(async () => root.render(<LayersPanel />));
  });
  afterEach(async () => {
    await act(async () => root.unmount());
    host.remove();
    useStore.setState({ projection: "globe", flatProjection: "equirectangular" });
  });
  const button = (name: string) => [...host.querySelectorAll("button")].find((element) => element.textContent === name);
  const press = (name: string) => act(async () => button(name)!.click());

  it("offers the two 2D maps only once 2D map is chosen, starting with equirectangular", async () => {
    expect(button("Globe")).toBeDefined();
    expect(button("Equirectangular")).toBeUndefined();
    await press("2D map");
    expect(useStore.getState().projection).toBe("equirectangular");
    expect(button("Mercator")).toBeDefined();
    await press("Mercator");
    expect(useStore.getState().projection).toBe("mercator");
  });

  it("returns from the globe to the 2D map used last", async () => {
    await press("2D map");
    await press("Mercator");
    await press("Globe");
    expect(useStore.getState().projection).toBe("globe");
    await press("2D map");
    expect(useStore.getState().projection).toBe("mercator");
  });
});
