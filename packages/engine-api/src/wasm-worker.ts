/**
 * Web Worker hosting the WASM engine (`crates/worldwasm`). One worker owns all projects and
 * worlds; calls run sequentially in arrival order.
 *
 * Protocol (see `wasm.ts`):
 *   → { type: "init", glueUrl, wasmUrl, cancel?: Int32Array }
 *     (cancel[0]: cancel the running job; cancel[1]: messages posted and not yet received, which
 *     interrupt a detail solve — the page adds 1 per message, the worker subtracts 1 on receipt;
 *     `quiet` calls such as status polls are not counted)
 *   ← { type: "ready", info } | { type: "error", id: 0, message }
 *   → { type: "call", id, fn, args, progress?: boolean, quiet?: boolean }
 *   ← { type: "progress", id, event } (JSON ProgressEvent string)
 *   ← { type: "result", id, value } | { type: "error", id, message }
 *   → { type: "interaction" } (the user is panning/zooming: postpone detail solving)
 *   ← { type: "crashed", message } (a background detail step trapped the instance)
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
let shared: Int32Array | null = null;

/** Counts a received message off the shared "messages waiting" slot (see the protocol above). */
function received(): void {
  if (shared && shared.length > 1) Atomics.sub(shared, 1, 1);
}

/** Functions that take a trailing progress callback (jobs). */
const JOBS = new Set([
  "run_history",
  "continue_branch",
  "finish_world",
  "rerun_from",
  "export_world",
  "load_project",
  "project_from_recipe",
]);

/** Detail solving yields until this time (HOST-15): calls and map interaction push it back. */
let quietUntil = 0;
/** Detail steps wait until calls have been quiet this long (tiles stream in while panning). */
const DETAIL_QUIET_MS = 150;
/**
 * After a map interaction hint, detail steps wait this long, so a solve that would be interrupted
 * by the next tile request does not start while the user is still dragging (the page sends hints
 * every ~100 ms). Without cross-origin isolation a solve cannot be interrupted at all.
 */
const INTERACTION_QUIET_MS = 400;

function postpone(ms: number): void {
  quietUntil = Math.max(quietUntil, performance.now() + ms);
}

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
    // A patch solve blocks the worker for seconds: while tile/inspect calls are arriving,
    // keep postponing it so they are served first (HOST-15).
    const wait = quietUntil - performance.now();
    if (wait > 0) {
      scheduleDetail(wait + 10);
      return;
    }
    let more = false;
    try {
      more = (glue!.detail_step as () => boolean)();
    } catch (err) {
      // The page decides whether the instance trapped and must be replaced.
      scope.postMessage({ type: "crashed", message: `detail erosion step failed: ${message(err)}` });
    }
    if (more) scheduleDetail();
  }, delayMs);
}

scope.onmessage = async (e: MessageEvent) => {
  const msg = e.data as
    | { type: "init"; glueUrl: string; wasmUrl: string; cancel?: Int32Array }
    | { type: "call"; id: number; fn: string; args: unknown[]; quiet?: boolean }
    | { type: "interaction" };
  if (msg.type === "init") {
    try {
      glue = (await import(/* @vite-ignore */ msg.glueUrl)) as Glue;
      await glue.default({ module_or_path: msg.wasmUrl });
      if (msg.cancel) {
        shared = msg.cancel;
        glue.set_cancel_buffer(msg.cancel);
      }
      scope.postMessage({ type: "ready", info: glue.engine_info() });
    } catch (err) {
      scope.postMessage({ type: "error", id: 0, message: `WASM engine failed to load: ${message(err)}` });
    }
    return;
  }
  if (msg.type !== "call" || !msg.quiet) received();
  if (msg.type === "interaction") {
    postpone(INTERACTION_QUIET_MS);
    return;
  }
  const { id, fn, args } = msg;
  postpone(DETAIL_QUIET_MS);
  try {
    if (!glue) throw new Error("engine not initialised");
    const f = glue[fn];
    if (typeof f !== "function") throw new Error(`unknown engine function ${fn}`);
    const callArgs = [...args];
    if (JOBS.has(fn)) {
      // The page resets the cancel flag before posting a job (a cancel issued while the
      // job was queued must survive).
      callArgs.push((event: string) => scope.postMessage({ type: "progress", id, event }));
    }
    const value: unknown = (f as (...a: unknown[]) => unknown)(...callArgs);
    scope.postMessage({ type: "result", id, value }, transferables(value));
  } catch (err) {
    scope.postMessage({ type: "error", id, message: message(err) });
  }
  postpone(DETAIL_QUIET_MS);
  scheduleDetail();
};
export {};
