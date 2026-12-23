import { afterEach, describe, expect, it } from "vitest";
import type { Map as MlMap } from "maplibre-gl";
import { useStore } from "../store";
import { attachInteractions, mapShortcutTarget } from "./interactions";
import { setShownProjection, toMap } from "./mapCoords";

describe("map keyboard shortcuts (Delete/Backspace/Escape)", () => {
  const container = document.createElement("div");
  const canvas = document.createElement("canvas");
  container.appendChild(canvas);
  document.body.appendChild(container);
  const map = { getContainer: () => container };
  afterEach(() => document.querySelectorAll(".modal-backdrop, select, button, input").forEach((n) => n.remove()));

  it("act on the body and the map canvas", () => {
    expect(mapShortcutTarget(document.body, map)).toBe(true);
    expect(mapShortcutTarget(canvas, map)).toBe(true);
  });
  it("ignore form controls and buttons", () => {
    for (const tag of ["select", "button", "input"]) {
      const el = document.createElement(tag);
      document.body.appendChild(el);
      expect(mapShortcutTarget(el, map)).toBe(false);
    }
  });
  it("ignore everything while a modal is open", () => {
    const m = document.createElement("div");
    m.className = "modal-backdrop";
    document.body.appendChild(m);
    expect(mapShortcutTarget(document.body, map)).toBe(false);
  });
});

describe("map clicks", () => {
  const handlers = new Map<string, (event: unknown) => void>();
  const map = {
    on: (type: string, handler: unknown) => typeof handler === "function" && handlers.set(type, handler as (event: unknown) => void),
    off: () => undefined,
    getContainer: () => document.body,
    getCanvas: () => document.body,
  } as unknown as MlMap;
  const click = (lon: number, lat: number) => {
    const at = toMap([lon, lat]);
    handlers.get("click")!({ lngLat: { lng: at[0], lat: at[1] }, point: { x: 0, y: 0 } });
  };
  afterEach(() => {
    setShownProjection("globe");
    useStore.setState({ tool: "inspect", draft: [], measure: [] });
  });

  it("draw lines the short way across 180° at true latitudes, however far the map has revolved", () => {
    const stop = attachInteractions(map);
    setShownProjection("equirectangular");
    useStore.setState({ tool: "line", draft: [] });
    click(170, 80);
    click(-170, 89);
    click(-160 + 720, -89);
    const expected = [[170, 80], [190, 89], [200, -89]];
    useStore.getState().draft.forEach((point, index) => {
      expect(point[0]).toBeCloseTo(expected[index]![0]!, 6);
      expect(point[1]).toBeCloseTo(expected[index]![1]!, 6);
    });
    expect(useStore.getState().draft).toHaveLength(3);
    stop();
  });

  it("measure from a place, not from a turn of the map", () => {
    const stop = attachInteractions(map);
    setShownProjection("mercator");
    useStore.setState({ tool: "measure-line", measure: [] });
    click(530, 10);
    expect(useStore.getState().measure[0]![0]).toBeCloseTo(170, 6);
    stop();
  });
});
