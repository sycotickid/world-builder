/** Page side of the web engine: crash recovery, restart limits and interaction hints. */
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { WasmEngine } from "@terraforge/engine-api/wasm";

type Message = { type: string; id?: number; fn?: string; args?: unknown[] };

class FakeWorker {
  static all: FakeWorker[] = [];
  static answer: (fn: string, args: unknown[]) => unknown = () => null;
  onmessage: ((event: MessageEvent) => void) | null = null;
  onerror: ((event: ErrorEvent) => void) | null = null;
  received: Message[] = [];
  terminated = false;
  constructor() {
    FakeWorker.all.push(this);
  }
  postMessage(message: Message): void {
    this.received.push(message);
    queueMicrotask(() => {
      if (this.terminated) return;
      if (message.type === "init") this.send({ type: "ready", info: JSON.stringify({ version: "test" }) });
      if (message.type === "call") this.send({ type: "result", id: message.id, value: FakeWorker.answer(message.fn!, message.args!) });
    });
  }
  send(data: unknown): void {
    this.onmessage?.({ data } as MessageEvent);
  }
  terminate(): void {
    this.terminated = true;
  }
}

function fakeIndexedDb(rows: Map<string, unknown>): IDBFactory {
  const request = (result: unknown, transaction: { oncomplete?: () => void }) => {
    queueMicrotask(() => transaction.oncomplete?.());
    return { result };
  };
  const database = {
    objectStoreNames: { contains: () => true },
    transaction() {
      const transaction: { oncomplete?: () => void; objectStore?: () => unknown } = {};
      transaction.objectStore = () => ({
        put: (record: { id: string }) => request(rows.set(record.id, record) && record.id, transaction),
        get: (id: string) => request(rows.get(id), transaction),
        getAll: () => request([...rows.values()], transaction),
      });
      return transaction;
    },
  };
  return {
    open() {
      const opening: { result?: unknown; onsuccess?: () => void } = {};
      queueMicrotask(() => {
        opening.result = database;
        opening.onsuccess?.();
      });
      return opening;
    },
  } as unknown as IDBFactory;
}

const flush = () => new Promise((resolve) => setTimeout(resolve, 0));
let rows: Map<string, unknown>;
let engine: WasmEngine;

beforeEach(() => {
  FakeWorker.all = [];
  FakeWorker.answer = () => null;
  rows = new Map();
  vi.stubGlobal("Worker", FakeWorker);
  vi.stubGlobal("indexedDB", fakeIndexedDb(rows));
  vi.spyOn(console, "error").mockImplementation(() => {});
  engine = new WasmEngine("http://localhost/wasm/");
});
afterEach(() => {
  engine.dispose();
  vi.unstubAllGlobals();
  vi.restoreAllMocks();
});

const trap = (worker: FakeWorker) => worker.send({ type: "crashed", message: "detail erosion step failed: RuntimeError: unreachable" });

describe("WasmEngine crash recovery", () => {
  it("restarts the worker when a background detail step traps, and tells the UI", async () => {
    await engine.info();
    const restarted = vi.fn();
    engine.onRestart = restarted;
    trap(FakeWorker.all[0]!);
    expect(FakeWorker.all[0]!.terminated).toBe(true);
    expect(FakeWorker.all).toHaveLength(2);
    expect(restarted).toHaveBeenCalledWith(expect.stringContaining("Reopen your project"));
    await expect(engine.info()).resolves.toEqual({ version: "test" });
  });

  it("stops restarting a worker that keeps crashing", async () => {
    const restarted = vi.fn();
    engine.onRestart = restarted;
    for (let crash = 0; crash < 4; crash++) {
      await flush();
      trap(FakeWorker.all.at(-1)!);
    }
    expect(FakeWorker.all).toHaveLength(4);
    expect(restarted).toHaveBeenLastCalledWith(expect.stringContaining("Reload the page"));
    await expect(engine.detailStatus()).rejects.toThrow("Reload the page");
  });

  it("does not overwrite a library record with an unrelated project after a restart", async () => {
    let now = 1000;
    vi.spyOn(Date, "now").mockImplementation(() => ++now);
    FakeWorker.answer = (fn) => (fn === "project_file" ? JSON.stringify({ name: "World" }) : null);
    const first = await engine.saveProject("p1");
    expect((await engine.saveProject("p1")).id).toBe(first.id);
    trap(FakeWorker.all[0]!);
    const afterRestart = await engine.saveProject("p1");
    expect(afterRestart.id).not.toBe(first.id);
    expect(rows.size).toBe(2);
  });
});

describe("WasmEngine version check", () => {
  const file = '{"name":"Old","engineVersion":"0.16.9"}';
  const older = { fileVersion: "0.16.9", engineVersion: "0.16.17", relation: "older" };
  const called = (fn: string) => FakeWorker.all[0]!.received.filter((m) => m.fn === fn).map((m) => m.args?.[0]);
  let path: string;

  beforeEach(async () => {
    const answers: Record<string, string> = { project_file: file, load_project: '{"id":"p2"}' };
    FakeWorker.answer = (fn) => answers[fn] ?? JSON.stringify(older);
    path = (await engine.saveProject("p1")).path;
  });

  it("checks a library project without opening it", async () => {
    await expect(engine.projectVersion(path)).resolves.toEqual(older);
    expect(called("project_version")).toEqual([file]);
    expect(called("load_project")).toEqual([]);
  });

  it("leaves the library as it was when a project is checked and opened", async () => {
    const before = await engine.listProjects();
    await engine.projectVersion(path);
    await engine.openProject(path);
    expect(await engine.listProjects()).toEqual(before);
    expect(called("load_project")).toEqual([file]);
  });

  it("replaces a library project when it is saved again, but not a picked file's", async () => {
    // Library ids hold the time, which must differ between saves.
    let now = Date.now() + 1000;
    vi.spyOn(Date, "now").mockImplementation(() => ++now);
    const saved = (await engine.listProjects()).length;
    await engine.openProject(path);
    expect((await engine.saveProject("p2")).path).toBe(path);
    expect(await engine.listProjects()).toHaveLength(saved);
    (engine as unknown as { uploads: Map<string, string> }).uploads.set("upload:1:a.terracana", file);
    FakeWorker.answer = (fn) => (fn === "load_project" ? '{"id":"p3"}' : file);
    await engine.openProject("upload:1:a.terracana");
    expect((await engine.saveProject("p3")).path).not.toBe(path);
    expect(await engine.listProjects()).toHaveLength(saved + 1);
  });

  it("can still open a picked file after checking it", async () => {
    (engine as unknown as { uploads: Map<string, string> }).uploads.set("upload:1:a.terracana", file);
    await engine.projectVersion("upload:1:a.terracana");
    await engine.openProject("upload:1:a.terracana");
    expect(called("load_project")).toEqual([file]);
  });

  it("downloads a library project as it was saved", async () => {
    let blob: Blob | undefined;
    let link = { name: "", href: "" };
    vi.spyOn(URL, "createObjectURL").mockImplementation((object) => {
      blob = object as Blob;
      return "blob:copy";
    });
    vi.spyOn(HTMLAnchorElement.prototype, "click").mockImplementation(function (this: HTMLAnchorElement) {
      link = { name: this.download, href: this.href };
    });
    await engine.downloadProject(path);
    expect(link).toEqual({ name: `${path.replace("idb:", "")}.terracana`, href: "blob:copy" });
    expect(await blob?.text()).toBe(file);
  });

  it("checks recipes", async () => {
    await expect(engine.recipeVersion("TF1.abc")).resolves.toEqual(older);
    expect(called("recipe_version")).toEqual(["TF1.abc"]);
  });
});

describe("WasmEngine status polls", () => {
  it("posts detail status polls as quiet calls, so they never interrupt a detail solve", async () => {
    FakeWorker.answer = (fn) => (fn === "detail_status" ? JSON.stringify({ version: 3, pending: 0 }) : null);
    const status = await engine.detailStatus();
    expect(status.version).toBe(3);
    const worker = FakeWorker.all[0]!;
    const poll = worker.received.find((m) => m.fn === "detail_status") as { quiet?: boolean } | undefined;
    expect(poll?.quiet).toBe(true);
    await engine.detailRegionPlan("w1", [0, 0, 1, 1]).catch(() => undefined);
    const plan = worker.received.find((m) => m.fn === "detail_region_plan") as { quiet?: boolean; args?: unknown[] } | undefined;
    expect(plan?.quiet).toBeUndefined();
    expect(plan?.args).toEqual(["w1", "[0,0,1,1]"]);
  });
});

describe("WasmEngine interaction hints", () => {
  it("forwards map gestures to the worker at most every 100 ms", async () => {
    let now = 0;
    vi.spyOn(performance, "now").mockImplementation(() => now);
    const worker = FakeWorker.all[0]!;
    const hints = () => worker.received.filter((m) => m.type === "interaction").length;
    engine.noteInteraction();
    now = 50;
    engine.noteInteraction();
    expect(hints()).toBe(1);
    now = 120;
    engine.noteInteraction();
    expect(hints()).toBe(2);
  });
});
