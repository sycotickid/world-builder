/** UI-02 regressions: annotation edits are saved to the world they were made on. */
import type { Annotations } from "@terraforge/engine-api";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { setEngine } from "../../engine";
import { useStore } from "../../store";
import { deferred, flush, summary, TestEngine } from "../../test/fakeEngine";
import { installWorldSubscriptions } from "../../workspace";

const pin = (id: string): GeoJSON.Feature => ({ type: "Feature", geometry: { type: "Point", coordinates: [0, 0] }, properties: { id, annType: "pin", name: id } });
const fc = (...features: GeoJSON.Feature[]): Annotations => ({ type: "FeatureCollection", features });

let eng: TestEngine;
let dispose: () => void;
let saved: [string, Annotations][];

beforeEach(() => {
  eng = new TestEngine();
  saved = [];
  eng.saveAnnotations = async (id, a) => void saved.push([id, a]);
  setEngine(eng);
  useStore.setState({ world: null, worldKind: null, annotations: fc(), annotationsWorld: null });
  dispose = installWorldSubscriptions();
});
afterEach(() => {
  dispose();
  vi.useRealTimers();
});

describe("annotation persistence across world switches", () => {
  it("edits inside the debounce window are saved to their world when switching to a frame", async () => {
    eng.getAnnotations = async () => fc(pin("old"));
    useStore.getState().showWorld(summary("A"), "finished");
    await flush();
    expect(useStore.getState().annotationsWorld).toBe("A");
    useStore.getState().editAnnotations((fs) => [...fs, pin("new")]);
    // Switch before the 800 ms debounce fires.
    useStore.getState().showWorld(summary("frame"), "frame");
    await flush();
    expect(saved).toHaveLength(1);
    expect(saved[0]![0]).toBe("A");
    expect(saved[0]![1].features.map((f) => f.properties?.["id"])).toEqual(["old", "new"]);
    expect(useStore.getState().annotationsWorld).toBeNull();
  });

  it("edits are saved to A even if B finishes loading first", async () => {
    const bLoad = deferred<Annotations>();
    eng.getAnnotations = async (id) => (id === "A" ? fc() : bLoad.promise);
    useStore.getState().showWorld(summary("A"), "finished");
    await flush();
    useStore.getState().editAnnotations((fs) => [...fs, pin("a1")]);
    useStore.getState().showWorld(summary("B"), "finished");
    bLoad.resolve(fc(pin("b1")));
    await flush();
    expect(saved.map(([id]) => id)).toEqual(["A"]);
    expect(useStore.getState().annotationsWorld).toBe("B");
    expect(useStore.getState().annotations.features.map((f) => f.properties?.["id"])).toEqual(["b1"]);
  });

  it("a late failed load for A does not bind B's view to A", async () => {
    const aLoad = deferred<Annotations>();
    eng.getAnnotations = async (id) => (id === "A" ? aLoad.promise : fc(pin("b1")));
    useStore.getState().showWorld(summary("A"), "finished");
    useStore.getState().showWorld(summary("B"), "finished");
    await flush();
    aLoad.reject(new Error("no stored annotations"));
    await flush();
    expect(useStore.getState().annotationsWorld).toBe("B");
    // Later edits go to B, never A.
    useStore.getState().editAnnotations((fs) => [...fs, pin("b2")]);
    useStore.getState().showWorld(null, null);
    await flush();
    expect(saved.map(([id]) => id)).toEqual(["B"]);
  });

  it("debounced save fires after 800 ms with the captured world", async () => {
    vi.useFakeTimers();
    eng.getAnnotations = async () => fc();
    useStore.getState().showWorld(summary("C"), "finished");
    await vi.advanceTimersByTimeAsync(1);
    useStore.getState().editAnnotations((fs) => [...fs, pin("c1")]);
    await vi.advanceTimersByTimeAsync(799);
    expect(saved).toHaveLength(0);
    await vi.advanceTimersByTimeAsync(2);
    expect(saved.map(([id]) => id)).toEqual(["C"]);
  });
});
