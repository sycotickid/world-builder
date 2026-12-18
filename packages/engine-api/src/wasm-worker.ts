/**
 * Web Worker hosting the WASM engine (`crates/worldwasm`). One worker owns all projects and
 * worlds; calls run sequentially in arrival order.
 *
 * Protocol (see `wasm.ts`):
 *   → { type: "init", glueUrl, wasmUrl, cancel?: Int32Array }
 *   ← { type: "ready", info } | { type: "error", id: 0, message }
 *   → { type: "call", id, fn, args, progress?: boolean }
 *   ← { type: "progress", id, event } (JSON ProgressEvent string)
 *   ← { type: "result", id, value } | { type: "error", id, message }
 *
 * Between messages the worker solves queued detail-erosion patches (`detail_step`).
 */

/** The wasm-bindgen glue (`wasm-bindgen --target web`), loaded at runtime. */
interface Glue {
  default(opts: { module_or_path: string | URL }): Promise<unknown>;
  set_cancel_buffer(buf: Int32Array): void;
  engine_info(): string;
  [fn: string]: unknown;
}

interface WorkerScope {
  postMessage(message: unknown, transfer?: Transferable[]): void;
  onmessage: ((e: MessageEvent) => void) | null;
}

const scope = self as unknown as WorkerScope;
let glue: Glue | null = null;
let cancel: Int32Array | null = null;

/** Functions that take a trailing progress callback and reset the cancel flag. */
const JOBS = new Set(["run_history", "continue_branch", "finish_world", "rerun_from", "export_world"]);

function transferables(v: unknown): Transferable[] {
  if (v && typeof v === "object") {
    if (v instanceof Uint8Array) return [v.buffer as ArrayBuffer];
    const d = (v as { download?: { bytes?: Uint8Array } }).download;
    if (d?.bytes instanceof Uint8Array) return [d.bytes.buffer as ArrayBuffer];
  }
  return [];
}

function message(e: unknown): string {
  if (e instanceof Error) return e.message;
  return String(e);
}

/**
 * Background detail-erosion solving (map tiles queue patches; see `crates/worldhost/src/detail.rs`).
 * The worker is single-threaded, so patches are solved one at a time from a timer between
 * messages: a tile request waits for at most one patch, never for a whole batch.
 */
let detailTimer: ReturnType<typeof setTimeout> | null = null;

function scheduleDetail(delayMs = 40): void {
  if (detailTimer !== null || !glue || typeof glue.detail_step !== "function") return;
  detailTimer = setTimeout(() => {
    detailTimer = null;
    let more = false;
    try {
      more = (glue!.detail_step as () => boolean)();
    } catch (err) {
      console.warn("detail erosion step failed", err);
    }
    if (more) scheduleDetail();
  }, delayMs);
}

scope.onmessage = async (e: MessageEvent) => {
  const msg = e.data as
    | { type: "init"; glueUrl: string; wasmUrl: string; cancel?: Int32Array }
    | { type: "call"; id: number; fn: string; args: unknown[] };
  if (msg.type === "init") {
    try {
      glue = (await import(/* @vite-ignore */ msg.glueUrl)) as Glue;
      await glue.default({ module_or_path: msg.wasmUrl });
      if (msg.cancel) {
        cancel = msg.cancel;
        glue.set_cancel_buffer(msg.cancel);
      }
      scope.postMessage({ type: "ready", info: glue.engine_info() });
    } catch (err) {
      scope.postMessage({ type: "error", id: 0, message: `WASM engine failed to load: ${message(err)}` });
    }
    return;
  }
  const { id, fn, args } = msg;
  try {
    if (!glue) throw new Error("engine not initialised");
    const f = glue[fn];
    if (typeof f !== "function") throw new Error(`unknown engine function ${fn}`);
    const callArgs = [...args];
    if (JOBS.has(fn)) {
      if (cancel) Atomics.store(cancel, 0, 0);
      callArgs.push((event: string) => scope.postMessage({ type: "progress", id, event }));
    }
    const value: unknown = (f as (...a: unknown[]) => unknown)(...callArgs);
    scope.postMessage({ type: "result", id, value }, transferables(value));
  } catch (err) {
    scope.postMessage({ type: "error", id, message: message(err) });
  }
  scheduleDetail();
};
