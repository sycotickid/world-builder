import type { Map as MlMap } from "maplibre-gl";
import { act } from "react";
import { createRoot } from "react-dom/client";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { useStore } from "../store";
import { summary } from "../test/fakeEngine";
import { DetailSync } from "./sync";

(globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;

const mocks = vi.hoisted(() => ({
  status: { version: 1, pending: 5 },
  replacing: false,
}));
vi.mock("../engine", async (original) => {
  const actual = await original<typeof import("../engine")>();
  return { ...actual, engine: { ...actual.engine, detailStatus: async () => ({ ...mocks.status, regions: [] }), detailClear: async () => undefined } };
});
vi.mock("./buffered", async (original) => ({ ...(await original<typeof import("./buffered")>()), isReplacing: () => mocks.replacing }));

beforeEach(() => vi.useFakeTimers());
afterEach(() => vi.useRealTimers());

it("asks for newer detail tiles only once the previous ones have loaded", async () => {
  useStore.setState({ world: summary("w1"), detailRelief: true, detailVersion: 0 });
  const map = { getZoom: () => 8, on: () => undefined, off: () => undefined } as unknown as MlMap;
  const root = createRoot(document.createElement("div"));
  const pass = (milliseconds: number) => act(async () => void (await vi.advanceTimersByTimeAsync(milliseconds)));
  mocks.replacing = true;
  await act(async () => root.render(<DetailSync map={map} />));
  await pass(20_000);
  expect(useStore.getState().detailPending).toBe(5);
  expect(useStore.getState().detailVersion).toBe(0);
  mocks.replacing = false;
  await pass(6000);
  expect(useStore.getState().detailVersion).toBe(1);
  await act(async () => root.unmount());
});
