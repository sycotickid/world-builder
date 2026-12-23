import type { Map as MlMap } from "maplibre-gl";
import { act } from "react";
import { createRoot } from "react-dom/client";
import { expect, it, vi } from "vitest";
import { setEngine } from "../engine";
import { useStore } from "../store";
import { TestEngine } from "../test/fakeEngine";

it("shows one copy of the world on the flat map, and copies only on the globe", async () => {
  setEngine(new TestEngine());
  const { ViewSync } = await import("./sync");
  const calls: string[] = [];
  const map = {
    setRenderWorldCopies: vi.fn((on: boolean) => calls.push(`copies ${on}`)),
    setProjection: vi.fn((p: { type: string }) => calls.push(p.type)),
  } as unknown as MlMap;
  act(() => useStore.getState().setMap({ projection: "globe" }));
  const root = createRoot(document.createElement("div"));
  act(() => root.render(<ViewSync map={map} />));
  act(() => useStore.getState().setMap({ projection: "mercator" }));
  act(() => useStore.getState().setMap({ projection: "globe" }));
  expect(calls).toEqual(["copies true", "globe", "copies false", "mercator", "copies true", "globe"]);
  act(() => root.unmount());
});
