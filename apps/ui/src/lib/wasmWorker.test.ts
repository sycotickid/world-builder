/** The engine worker postpones detail-erosion steps while calls or map gestures keep arriving. */
import { afterAll, beforeAll, describe, expect, it, vi } from "vitest";
import { calls, queue_detail } from "../test/fakeGlue";

const posted: { type: string; id?: number; value?: unknown }[] = [];
const shared = new Int32Array(new SharedArrayBuffer(8));
let deliver: (data: unknown) => Promise<void>;
const originalPostMessage = self.postMessage;

const sleep = (milliseconds: number) => new Promise((resolve) => setTimeout(resolve, milliseconds));

beforeAll(async () => {
  self.postMessage = vi.fn((message: { type: string }) => void posted.push(message)) as unknown as typeof self.postMessage;
  await import("../../../../packages/engine-api/src/wasm-worker");
  const handler = self.onmessage as unknown as (event: { data: unknown }) => Promise<void>;
  deliver = (data) => handler({ data });
  await deliver({ type: "init", glueUrl: "/src/test/fakeGlue.ts", wasmUrl: "unused", cancel: shared });
});
afterAll(() => {
  self.postMessage = originalPostMessage;
  self.onmessage = null;
});

describe("engine worker detail scheduling", () => {
  it("starts no detail step while interaction hints keep arriving, and resumes once they stop", async () => {
    expect(posted.some((m) => m.type === "ready")).toBe(true);
    queue_detail(2);
    await deliver({ type: "call", id: 1, fn: "ping", args: [] });
    expect(posted.find((m) => m.id === 1)?.value).toBe("pong");
    for (let index = 0; index < 5; index++) {
      await deliver({ type: "interaction" });
      await sleep(250);
    }
    expect(calls.filter((c) => c === "detail_step")).toHaveLength(0);
    await sleep(700);
    expect(calls.filter((c) => c === "detail_step")).toHaveLength(2);
  });

  it("reports a failing detail step to the page", async () => {
    const glue = await import("../test/fakeGlue");
    const step = vi.spyOn(glue, "detail_step").mockImplementation(() => {
      throw new Error("RuntimeError: unreachable");
    });
    await deliver({ type: "call", id: 2, fn: "ping", args: [] });
    await sleep(400);
    step.mockRestore();
    expect(posted.some((m) => m.type === "crashed")).toBe(true);
  });

  it("counts received messages off the shared waiting slot that interrupts detail solves", async () => {
    Atomics.store(shared, 1, 2);
    await deliver({ type: "call", id: 3, fn: "ping", args: [] });
    expect(Atomics.load(shared, 1)).toBe(1);
    await deliver({ type: "interaction" });
    expect(Atomics.load(shared, 1)).toBe(0);
    expect(Atomics.load(shared, 0)).toBe(0);
  });

  it("does not count quiet calls (status polls), which the page never adds", async () => {
    Atomics.store(shared, 1, 1);
    await deliver({ type: "call", id: 4, fn: "ping", args: [], quiet: true });
    expect(posted.find((m) => m.id === 4)?.value).toBe("pong");
    expect(Atomics.load(shared, 1)).toBe(1);
    Atomics.store(shared, 1, 0);
  });
});
