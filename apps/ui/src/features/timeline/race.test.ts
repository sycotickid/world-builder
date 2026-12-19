/** UI-03 / UI-06 regressions: late frame loads must not replace a finished world or another project. */
import type { WorldSummary } from "@terraforge/engine-api";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { setEngine } from "../../engine";
import { useStore } from "../../store";
import { deferred, flush, project, summary, TestEngine } from "../../test/fakeEngine";
import { fetchVectors } from "../../lib/vectorCache";
import { adoptProject, handleEngineRestart, openFinished, scheduleFrame, showFrame, switchBranch } from "./actions";

let n = 0;
let eng: TestEngine;

beforeEach(() => {
  eng = new TestEngine();
  setEngine(eng);
  const p = project(`p${++n}`);
  useStore.setState({ project: p, branchId: 0, world: null, worldKind: null, worldRef: null, cell: null, baseLayer: "plates" });
});
afterEach(() => vi.useRealTimers());

describe("frame races", () => {
  it("an in-flight frame resolving after openFinished does not flip the map back", async () => {
    const frame = deferred<WorldSummary>();
    eng.frameWorld = () => frame.promise;
    eng.worldSummary = async (id) => summary(id, ["terrain", "biomes"]);
    const pending = showFrame(10);
    await openFinished("fin-1", 0, 10);
    expect(useStore.getState().worldKind).toBe("finished");
    frame.resolve(summary("frame-10"));
    expect(await pending).toBeNull();
    await flush();
    expect(useStore.getState().world?.id).toBe("fin-1");
    expect(useStore.getState().worldKind).toBe("finished");
  });

  it("a scrub-debounced frame is cancelled by opening a finished world", async () => {
    vi.useFakeTimers();
    const frameWorld = vi.fn(async (_p: string, _b: number, t: number) => summary(`frame-${t}`));
    eng.frameWorld = frameWorld;
    eng.worldSummary = async (id) => summary(id);
    scheduleFrame(20);
    await openFinished("fin-2", 0, 20);
    await vi.advanceTimersByTimeAsync(500);
    expect(frameWorld).not.toHaveBeenCalled();
    expect(useStore.getState().world?.id).toBe("fin-2");
  });

  it("switchBranch's deferred frame is dropped after openFinished", async () => {
    const tl = deferred<Awaited<ReturnType<TestEngine["getTimeline"]>>>();
    eng.getTimeline = () => tl.promise;
    eng.frameWorld = async (_p, _b, t) => summary(`frame-${t}`);
    eng.worldSummary = async (id) => summary(id);
    switchBranch(0);
    // openFinished on the same branch: no timeline load of its own.
    await openFinished("fin-3", 0, 0);
    tl.resolve({ startMyr: 0, endMyr: 100, metrics: [], markers: [] } as unknown as Awaited<ReturnType<TestEngine["getTimeline"]>>);
    await flush();
    expect(useStore.getState().world?.id).toBe("fin-3");
  });

  it("latest frame request wins", async () => {
    const a = deferred<WorldSummary>();
    const b = deferred<WorldSummary>();
    eng.frameWorld = (_p, _b, t) => (t === 30 ? a.promise : b.promise);
    const pa = showFrame(30);
    const pb = showFrame(31);
    b.resolve(summary("frame-31"));
    await pb;
    a.resolve(summary("frame-30"));
    expect(await pa).toBeNull();
    expect(useStore.getState().world?.id).toBe("frame-31");
  });
});

describe("adoptProject resets the workspace", () => {
  it("clears the old world, cell and export history settings, and ignores the old project's frames", async () => {
    const late = deferred<WorldSummary>();
    eng.frameWorld = () => late.promise;
    const old = showFrame(40);
    useStore.setState({ cell: { lat: 1, lon: 2 } as never });
    useStore.getState().setExport({ branchId: 3, fromMyr: 50 });
    const next = project(`next-${n}`);
    eng.getTimeline = async () => ({ startMyr: 0, endMyr: 0, metrics: [], markers: [] }) as never;
    await adoptProject(next);
    late.resolve(summary("old-frame"));
    await old;
    const s = useStore.getState();
    expect(s.project?.id).toBe(next.id);
    expect(s.world).toBeNull();
    expect(s.cell).toBeNull();
    expect(s.exportDraft.branchId).toBeUndefined();
    expect(s.exportDraft.fromMyr).toBeUndefined();
  });
});

describe("engine restart and project replacement", () => {
  it("drops cached frame ids after the engine restarts", async () => {
    let frames = 0;
    eng.frameWorld = async () => summary(`frame-${++frames}`);
    await showFrame(10);
    await showFrame(10);
    expect(frames).toBe(1);
    handleEngineRestart("The engine crashed and was restarted (test). Reopen your project to continue.");
    expect(useStore.getState().project).toBeNull();
    expect(useStore.getState().world).toBeNull();
    const restarted = project("p1");
    useStore.setState({ project: restarted, branchId: 0 });
    await showFrame(10);
    expect(frames).toBe(2);
    expect(useStore.getState().world?.id).toBe("frame-2");
  });

  it("drops cached vectors when another project replaces the open one", async () => {
    let fetched = 0;
    eng.vectors = async () => {
      fetched++;
      return { type: "FeatureCollection", features: [] };
    };
    await fetchVectors("w1", "coast");
    await fetchVectors("w1", "coast");
    expect(fetched).toBe(1);
    await adoptProject(project("other"));
    await fetchVectors("w1", "coast");
    expect(fetched).toBe(2);
  });
});
