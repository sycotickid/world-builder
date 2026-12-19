/** Saving a project includes annotation edits still in their debounce window. */
import type { Annotations, SavedProject } from "@terraforge/engine-api";
import { afterEach, beforeEach, describe, expect, it } from "vitest";
import { setEngine } from "../../engine";
import { useStore } from "../../store";
import { flush, project, summary, TestEngine } from "../../test/fakeEngine";
import { installWorldSubscriptions } from "../../workspace";
import { saveCurrentProject } from "./actions";

const pin: GeoJSON.Feature = { type: "Feature", geometry: { type: "Point", coordinates: [0, 0] }, properties: { id: "a", annType: "pin", name: "a" } };

let calls: string[];
let dispose: () => void;

beforeEach(() => {
  calls = [];
  const eng = new TestEngine();
  eng.getAnnotations = async () => ({ type: "FeatureCollection", features: [] });
  eng.saveAnnotations = async (_id: string, a: Annotations) => void calls.push(`annotations:${a.features.length}`);
  eng.saveProject = async (id: string) => {
    calls.push(`project:${id}`);
    return { id, name: "Test", path: `idb:${id}`, modified: "", thumbnail: null } satisfies SavedProject;
  };
  setEngine(eng);
  useStore.setState({ project: project("p1"), world: null, worldKind: null, annotations: { type: "FeatureCollection", features: [] }, annotationsWorld: null });
  dispose = installWorldSubscriptions();
});
afterEach(() => dispose());

describe("saveCurrentProject", () => {
  it("writes debounced annotation edits before the project file", async () => {
    useStore.getState().showWorld(summary("w1"), "finished");
    await flush();
    useStore.getState().editAnnotations((fs) => [...fs, pin]);
    const saved = await saveCurrentProject();
    expect(saved?.id).toBe("p1");
    expect(calls).toEqual(["annotations:1", "project:p1"]);
    await new Promise((r) => setTimeout(r, 900));
    expect(calls).toEqual(["annotations:1", "project:p1"]);
  });
});
