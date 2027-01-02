import type {
  ChronicleDoc,
  ChronicleEdits,
  Annotations,
  CellInfo,
  DetailRegion,
  DetailRegionPlan,
  DetailStatus,
  EngineAPI,
  EngineInfo,
  ExportDetail,
  ExportRequest,
  ExportResult,
  LayerId,
  ProgressEvent,
  ProjectInfo,
  SavedProject,
  StageId,
  SunState,
  TileDetail,
  TileGrid,
  Timeline,
  VectorKind,
  VersionCheck,
  WorldConfig,
  WorldSummary,
} from "./index";
import { tileQuery } from "./tiles";

/**
 * Web host (M11): the Rust engine compiled to WebAssembly (`crates/worldwasm`), running in a
 * dedicated Web Worker (`wasm-worker.ts`).
 *
 * - Calls are message-passing RPC; long jobs stream `ProgressEvent`s back.
 * - Cancellation uses a `SharedArrayBuffer` flag polled by the engine (the worker is busy for
 *   the whole job, so it cannot receive a message). Needs cross-origin isolation (COOP/COEP);
 *   without it jobs still run but cannot be cancelled.
 * - Map tiles: `world://{worldId}/{layer}/{z}/{x}/{y}.png`, served by `registerProtocol`
 *   (MapLibre `addProtocol`) and rendered in the worker.
 * - Exports are downloaded by the browser (several files are zipped by the engine).
 * - The project library lives in IndexedDB.
 *
 * The WASM bundle is served from `{base}wasm/` (`worldwasm.js` + `worldwasm_bg.wasm`, built by
 * `pnpm web:build` / `pnpm web:wasm`).
 */

type Pending = {
  resolve: (v: unknown) => void;
  reject: (e: Error) => void;
  onProgress?: (e: ProgressEvent) => void;
};

type AddProtocolFn = (
  scheme: string,
  loader: (params: { url: string }, abort: AbortController) => Promise<{ data: ArrayBuffer }>,
) => void;

interface ExportBundle {
  files: string[];
  millis: number;
  download: { name: string; bytes: Uint8Array };
  detail?: ExportDetail;
}

interface ProjectFileJson {
  name: string;
  thumbnail?: string | null;
}

interface LibraryRecord {
  id: string;
  name: string;
  modified: string;
  thumbnail: string | null;
  /** `ProjectFile` JSON. */
  file: string;
}

const DB_NAME = "terraforge";
const STORE = "projects";
const MAX_TILES_IN_FLIGHT = 2;
/** Interaction hints are sent at most this often while the user pans or zooms. */
const INTERACTION_HINT_MS = 100;
/** More crashes than this within `CRASH_WINDOW_MS` stop the restarts (a worker that cannot start). */
const MAX_RESTARTS = 3;
const CRASH_WINDOW_MS = 60_000;

/** Directory holding the WASM bundle, relative to the page. */
export function wasmBase(): string {
  const base = (import.meta as { env?: { BASE_URL?: string } }).env?.BASE_URL ?? "/";
  return new URL(`${base}wasm/`, location.href).href;
}

let shared: WasmEngine | null = null;

/**
 * Errors that mean the WASM instance trapped (a Rust panic aborts with `unreachable`): its
 * locks and borrows stay taken, so the worker must be replaced (HOST-14).
 */
const TRAP = /unreachable|RuntimeError|memory access out of bounds|already (mutably )?borrowed|recursive use|engine worker error/i;

export class WasmEngine implements EngineAPI {
  private worker!: Worker;
  private ready!: Promise<EngineInfo>;
  private readonly base: string;
  /**
   * Called after the engine was restarted (or stopped) following a crash, with the user-facing
   * message: all projects and worlds are gone.
   */
  onRestart: ((message: string) => void) | null = null;
  private readonly pending = new Map<number, Pending>();
  private nextId = 1;
  private readonly cancelFlag: Int32Array | null;
  /** Job id of the running job (from its progress events). */
  private currentJob: string | null = null;
  /** Live project id → IndexedDB record id (so re-saving overwrites). */
  private readonly savedAs = new Map<string, string>();
  /** Files picked with `pickOpenPath`, by pseudo-path. */
  private readonly uploads = new Map<string, string>();
  private uploadCounter = 0;
  private tileQueue: { path: string; abort: AbortController; resolve: (d: ArrayBuffer) => void; reject: (e: Error) => void }[] = [];
  private tilesInFlight = 0;
  private lastInteractionHint = -Infinity;
  private readonly restarts: number[] = [];

  /**
   * True when the WASM bundle is deployed next to the page (checked with a HEAD request; a
   * dev-server SPA fallback answering with HTML does not count).
   */
  static async available(): Promise<boolean> {
    if (typeof Worker === "undefined" || typeof WebAssembly === "undefined") return false;
    try {
      const r = await fetch(`${wasmBase()}worldwasm_bg.wasm`, { method: "HEAD" });
      return r.ok && (r.headers.get("content-type") ?? "").includes("wasm");
    } catch {
      return false;
    }
  }

  /** Registers the `world://` tile protocol with MapLibre (`maplibregl.addProtocol`). */
  static registerProtocol(addProtocol: AddProtocolFn, engine: WasmEngine): void {
    shared = engine;
    addProtocol("world", (params, abort) => {
      const e = shared;
      if (!e) return Promise.reject(new Error("WASM engine not started"));
      return e.tile(params.url.replace(/^world:\/\//, "/"), abort);
    });
  }

  constructor(base = wasmBase()) {
    this.base = base;
    const isolated = typeof SharedArrayBuffer !== "undefined" && (globalThis as { crossOriginIsolated?: boolean }).crossOriginIsolated === true;
    this.cancelFlag = isolated ? new Int32Array(new SharedArrayBuffer(8)) : null;
    this.spawn();
  }

  /** Starts a fresh worker + WASM instance. */
  private spawn(): void {
    const worker = new Worker(new URL("./wasm-worker.ts", import.meta.url), { type: "module", name: "terraforge-engine" });
    this.worker = worker;
    // Messages posted to a crashed worker are never received: start the count afresh.
    if (this.cancelFlag) Atomics.store(this.cancelFlag, 1, 0);
    this.ready = new Promise<EngineInfo>((resolve, reject) => {
      this.pending.set(0, { resolve: (v) => resolve(JSON.parse(v as string) as EngineInfo), reject });
    });
    // A failed start must not surface as an unhandled rejection; callers await `ready`.
    this.ready.catch(() => {});
    worker.onmessage = (e: MessageEvent) => {
      if (worker === this.worker) this.onMessage(e.data);
    };
    worker.onerror = (e: ErrorEvent) => {
      if (worker === this.worker) this.restart(`engine worker error: ${e.message}`);
    };
    worker.postMessage({
      type: "init",
      glueUrl: `${this.base}worldwasm.js`,
      wasmUrl: `${this.base}worldwasm_bg.wasm`,
      cancel: this.cancelFlag ?? undefined,
    });
  }

  /**
   * Replaces a crashed worker (HOST-14): every pending call (tiles included) is rejected, a new
   * engine is started and `onRestart` is told, so the UI can ask the user to reopen the project
   * (the old instance's projects and worlds are lost).
   */
  private restart(reason: string): void {
    const now = performance.now();
    while (this.restarts.length && now - this.restarts[0]! > CRASH_WINDOW_MS) this.restarts.shift();
    this.restarts.push(now);
    const giveUp = this.restarts.length > MAX_RESTARTS;
    const err = giveUp
      ? new Error(`The engine crashed repeatedly and was stopped (${reason}). Reload the page to continue.`)
      : new Error(`The engine crashed and was restarted (${reason}). Reopen your project to continue.`);
    const pending = [...this.pending.values()];
    this.pending.clear();
    for (const t of this.tileQueue) t.reject(err);
    this.tileQueue = [];
    this.currentJob = null;
    // The new instance numbers projects and worlds from 1 again: library records and uploads
    // keyed by the old ids would be overwritten by unrelated projects.
    this.savedAs.clear();
    this.uploads.clear();
    this.worker.terminate();
    if (giveUp) {
      this.ready = Promise.reject(err);
      this.ready.catch(() => {});
    } else {
      this.spawn();
    }
    for (const p of pending) p.reject(err);
    console.error(err.message);
    this.onRestart?.(err.message);
  }

  private onMessage(msg: { type: string; id?: number; value?: unknown; message?: string; event?: string; info?: string }): void {
    if (msg.type === "ready") {
      this.pending.get(0)?.resolve(msg.info);
      this.pending.delete(0);
      return;
    }
    if (msg.type === "crashed") {
      const message = msg.message ?? "engine error";
      if (TRAP.test(message)) this.restart(message);
      else console.warn(message);
      return;
    }
    const p = this.pending.get(msg.id ?? -1);
    if (!p) return;
    if (msg.type === "progress") {
      const ev = JSON.parse(msg.event ?? "{}") as ProgressEvent;
      this.currentJob = ev.jobId;
      p.onProgress?.(ev);
      return;
    }
    this.pending.delete(msg.id ?? -1);
    // The job is over: a later cancel must not target it (HOST-30).
    this.currentJob = null;
    if (msg.type === "result") {
      p.resolve(msg.value);
      return;
    }
    const message = msg.message ?? "engine error";
    if (TRAP.test(message)) {
      // Put this call's own error first, then replace the trapped instance.
      p.reject(new Error(message));
      this.restart(message);
      return;
    }
    p.reject(new Error(message));
  }

  /**
   * `quiet` calls (status polls) do not count as waiting, so they never interrupt a detail
   * solve: a poll every second would otherwise restart every solve longer than that.
   */
  private async call<T>(fn: string, args: unknown[], onProgress?: (e: ProgressEvent) => void, quiet = false): Promise<T> {
    await this.ready;
    const id = this.nextId++;
    return new Promise<T>((resolve, reject) => {
      this.pending.set(id, { resolve: resolve as (v: unknown) => void, reject, onProgress });
      if (onProgress) {
        // A job: reset the cancel flag here, before posting, so a cancel issued while the
        // call is queued is not wiped by the worker (HOST-30).
        if (this.cancelFlag) Atomics.store(this.cancelFlag, 0, 0);
        this.currentJob = null;
      }
      this.post({ type: "call", id, fn, args, progress: onProgress !== undefined, ...(quiet ? { quiet: true } : {}) });
    });
  }

  /** Posts a call or hint; the waiting count interrupts a detail solve in the worker (UI2-11). */
  private post(message: { type: "call" | "interaction"; [key: string]: unknown }): void {
    if (this.cancelFlag && !message["quiet"]) Atomics.add(this.cancelFlag, 1, 1);
    this.worker.postMessage(message);
  }

  private async json<T>(fn: string, args: unknown[], onProgress?: (e: ProgressEvent) => void, quiet = false): Promise<T> {
    const s = await this.call<string>(fn, args, onProgress, quiet);
    return JSON.parse(s) as T;
  }

  // ---- tiles ------------------------------------------------------------------------------

  /** Queues a tile render; aborted requests that have not started are dropped. */
  private tile(path: string, abort: AbortController): Promise<{ data: ArrayBuffer }> {
    return new Promise<ArrayBuffer>((resolve, reject) => {
      this.tileQueue.push({ path, abort, resolve, reject });
      this.pumpTiles();
    }).then((data) => ({ data }));
  }

  private pumpTiles(): void {
    while (this.tilesInFlight < MAX_TILES_IN_FLIGHT && this.tileQueue.length) {
      // Newest first: the latest view matters most while panning.
      const t = this.tileQueue.pop()!;
      if (t.abort.signal.aborted) {
        t.reject(new DOMException("aborted", "AbortError"));
        continue;
      }
      this.tilesInFlight++;
      this.call<Uint8Array>("tile_path", [t.path])
        .then((bytes) => t.resolve(bytes.buffer.slice(bytes.byteOffset, bytes.byteOffset + bytes.byteLength) as ArrayBuffer))
        .catch((e: Error) => t.reject(e))
        .finally(() => {
          this.tilesInFlight--;
          this.pumpTiles();
        });
    }
  }

  tileUrl(worldId: string, layer: LayerId, detail?: TileDetail, grid?: TileGrid): string {
    return `world://${worldId}/${encodeURIComponent(layer)}/{z}/{x}/{y}.png${tileQuery(detail, grid)}`;
  }
  vectorTileUrl(worldId: string, kind: "rivers", detail?: TileDetail, grid?: TileGrid): string {
    return `world://${worldId}/${kind}/{z}/{x}/{y}.pbf${tileQuery(detail, grid)}`;
  }
  detailStatus(): Promise<DetailStatus> {
    return this.json("detail_status", [], undefined, true);
  }
  async detailClear(): Promise<void> {
    await this.call("detail_clear", []);
  }
  detailRegionPlan(worldId: string, bounds: [number, number, number, number]): Promise<DetailRegionPlan> {
    return this.json("detail_region_plan", [worldId, JSON.stringify(bounds)]);
  }
  detailRegionGenerate(worldId: string, bounds: [number, number, number, number], level?: number): Promise<DetailRegion> {
    return this.json("detail_region_generate", [worldId, JSON.stringify(bounds), level]);
  }
  detailRegionPause(regionId: number, paused: boolean): Promise<boolean> {
    return this.call<boolean>("detail_region_pause", [regionId, paused]);
  }
  detailRegionRemove(regionId: number): Promise<boolean> {
    return this.call<boolean>("detail_region_remove", [regionId]);
  }
  noteInteraction(): void {
    const now = performance.now();
    if (now - this.lastInteractionHint < INTERACTION_HINT_MS) return;
    this.lastInteractionHint = now;
    this.post({ type: "interaction" });
  }

  // ---- engine -----------------------------------------------------------------------------

  info(): Promise<EngineInfo> {
    return this.ready;
  }
  previewPlates(config: WorldConfig): Promise<WorldSummary> {
    return this.json("preview_plates", [JSON.stringify(config)]);
  }
  createProject(config: WorldConfig, name: string): Promise<ProjectInfo> {
    return this.json("create_project", [JSON.stringify(config), name]);
  }
  getProject(projectId: string): Promise<ProjectInfo> {
    return this.json("get_project", [projectId]);
  }
  async runHistory(projectId: string, branchId: number, untilMyr: number, onProgress: (e: ProgressEvent) => void): Promise<void> {
    await this.call("run_history", [projectId, branchId, untilMyr], onProgress);
  }
  async continueBranch(projectId: string, branchId: number, addMyr: number, onProgress: (e: ProgressEvent) => void): Promise<void> {
    await this.call("continue_branch", [projectId, branchId, addMyr], onProgress);
  }
  forkBranch(projectId: string, fromBranch: number, tMyr: number, config: WorldConfig, name: string): Promise<ProjectInfo> {
    return this.json("fork_branch", [projectId, fromBranch, tMyr, JSON.stringify(config), name]);
  }
  getTimeline(projectId: string, branchId: number): Promise<Timeline> {
    return this.json("get_timeline", [projectId, branchId]);
  }
  frameWorld(projectId: string, branchId: number, tMyr: number): Promise<WorldSummary> {
    return this.json("frame_world", [projectId, branchId, tMyr]);
  }
  finishWorld(
    projectId: string,
    branchId: number,
    tMyr: number,
    config: WorldConfig | null,
    onProgress: (e: ProgressEvent) => void,
  ): Promise<WorldSummary> {
    return this.json("finish_world", [projectId, branchId, tMyr, config ? JSON.stringify(config) : undefined], onProgress);
  }
  rerunFrom(worldId: string, stage: StageId, config: WorldConfig, onProgress: (e: ProgressEvent) => void): Promise<WorldSummary> {
    return this.json("rerun_from", [worldId, stage, JSON.stringify(config)], onProgress);
  }
  worldSummary(worldId: string): Promise<WorldSummary> {
    return this.json("world_summary", [worldId]);
  }
  async releaseWorld(worldId: string): Promise<void> {
    await this.call("release_world", [worldId]);
  }
  async closeProject(projectId: string): Promise<void> {
    await this.call("close_project", [projectId]);
    this.savedAs.delete(projectId);
  }
  async cancel(jobId: string): Promise<void> {
    if (this.cancelFlag && (this.currentJob === null || this.currentJob === jobId)) Atomics.store(this.cancelFlag, 0, 1);
  }

  inspect(worldId: string, lat: number, lon: number): Promise<CellInfo> {
    return this.json("inspect", [worldId, lat, lon]);
  }
  vectors(worldId: string, kind: VectorKind): Promise<GeoJSON.FeatureCollection> {
    return this.json("vectors", [worldId, kind]);
  }
  sun(worldId: string, dayOfYear: number, hourUtc: number, centerLat: number, centerLon: number): Promise<SunState> {
    return this.json("sun", [worldId, dayOfYear, hourUtc, centerLat, centerLon]);
  }
  chronicle(worldId: string): Promise<string> {
    return this.call("chronicle", [worldId]);
  }
  chronicleDoc(worldId: string): Promise<ChronicleDoc> {
    return this.json("chronicle_doc", [worldId]);
  }
  getChronicleEdits(worldId: string): Promise<ChronicleEdits> {
    return this.json("get_chronicle_edits", [worldId]);
  }
  async saveChronicleEdits(worldId: string, edits: ChronicleEdits): Promise<void> {
    await this.call("save_chronicle_edits", [worldId, JSON.stringify(edits)]);
  }
  getAnnotations(worldId: string): Promise<Annotations> {
    return this.json("get_annotations", [worldId]);
  }
  async saveAnnotations(worldId: string, annotations: Annotations): Promise<void> {
    await this.call("save_annotations", [worldId, JSON.stringify(annotations)]);
  }

  // ---- files: browser downloads and uploads -----------------------------------------------

  /** No save dialog on the web: the export is downloaded under this name. */
  async pickSavePath(defaultName: string): Promise<string | null> {
    return defaultName;
  }
  /** Directory exports are zipped and downloaded under this name. */
  async pickDirectory(): Promise<string | null> {
    return "terracana-export";
  }
  /** Opens a file chooser; the file's text is kept in memory under the returned pseudo-path. */
  pickOpenPath(filters: { name: string; extensions: string[] }[]): Promise<string | null> {
    return new Promise((resolve) => {
      const input = document.createElement("input");
      input.type = "file";
      input.accept = filters.flatMap((f) => f.extensions.map((x) => `.${x}`)).concat(".terracana", ".terraforge", ".json").join(",");
      input.onchange = async () => {
        const f = input.files?.[0];
        if (!f) return resolve(null);
        this.uploads.clear();
        const key = `upload:${++this.uploadCounter}:${f.name}`;
        this.uploads.set(key, await f.text());
        resolve(key);
      };
      input.addEventListener("cancel", () => resolve(null));
      input.click();
    });
  }

  async export(worldId: string, req: ExportRequest, onProgress: (e: ProgressEvent) => void): Promise<ExportResult> {
    const r = await this.call<ExportBundle>("export_world", [worldId, JSON.stringify(req)], onProgress);
    download(r.download.name, r.download.bytes);
    return { files: r.files.length > 1 ? [r.download.name, ...r.files] : r.files, millis: r.millis, ...(r.detail ? { detail: r.detail } : {}) };
  }

  // ---- library: IndexedDB -----------------------------------------------------------------

  async listProjects(): Promise<SavedProject[]> {
    const all = await idb<LibraryRecord[]>("readonly", (s) => s.getAll());
    return all.map(toSaved).sort((a, b) => b.modified.localeCompare(a.modified));
  }

  async saveProject(projectId: string): Promise<SavedProject> {
    const file = await this.call<string>("project_file", [projectId]);
    const meta = JSON.parse(file) as ProjectFileJson;
    const id = this.savedAs.get(projectId) ?? `${meta.name.replace(/[^\w-]+/g, "_") || "world"}-${Date.now()}`;
    const rec: LibraryRecord = { id, name: meta.name, modified: new Date().toISOString(), thumbnail: meta.thumbnail ?? null, file };
    await idb("readwrite", (s) => s.put(rec));
    this.savedAs.set(projectId, id);
    return toSaved(rec);
  }

  async openProject(path: string, onProgress?: (e: ProgressEvent) => void): Promise<ProjectInfo> {
    const { file, recordId } = await this.storedProject(path);
    this.uploads.delete(path);
    const info = await this.json<ProjectInfo>("load_project", [file], onProgress ?? (() => {}));
    if (recordId) this.savedAs.set(info.id, recordId);
    return info;
  }

  async projectVersion(path: string): Promise<VersionCheck> {
    return this.json("project_version", [(await this.storedProject(path)).file]);
  }

  recipeVersion(recipe: string): Promise<VersionCheck> {
    return this.json("recipe_version", [recipe]);
  }

  async downloadProject(path: string): Promise<void> {
    const { file, recordId } = await this.storedProject(path);
    download(`${recordId ?? "project"}.terracana`, new TextEncoder().encode(file));
  }

  /** The saved text of a library record (`recordId` set) or of a file the user picked. */
  private async storedProject(path: string): Promise<{ file: string; recordId: string | null }> {
    const recordId = path.startsWith("upload:") ? null : path.replace(/^idb:/, "");
    const file = recordId === null ? this.uploads.get(path) : (await idb<LibraryRecord | undefined>("readonly", (s) => s.get(recordId)))?.file;
    if (!file) throw new Error(`project not found: ${path}`);
    return { file, recordId };
  }

  async deleteProject(path: string): Promise<void> {
    const id = path.replace(/^idb:/, "");
    await idb("readwrite", (s) => s.delete(id));
    for (const [k, v] of this.savedAs) if (v === id) this.savedAs.delete(k);
  }

  recipe(projectId: string): Promise<string> {
    return this.call("recipe", [projectId]);
  }
  projectFromRecipe(recipe: string, onProgress?: (e: ProgressEvent) => void): Promise<ProjectInfo> {
    return this.json("project_from_recipe", [recipe], onProgress ?? (() => {}));
  }

  /** Stops the worker (tests). */
  dispose(): void {
    this.worker.terminate();
    if (shared === this) shared = null;
  }
}

function toSaved(r: LibraryRecord): SavedProject {
  return { id: r.id, name: r.name, path: `idb:${r.id}`, modified: r.modified, thumbnail: r.thumbnail };
}

function download(name: string, bytes: Uint8Array): void {
  const blob = new Blob([bytes as Uint8Array<ArrayBuffer>]);
  const url = URL.createObjectURL(blob);
  const a = document.createElement("a");
  a.href = url;
  a.download = name;
  a.style.display = "none";
  document.body.appendChild(a);
  a.click();
  a.remove();
  setTimeout(() => URL.revokeObjectURL(url), 60_000);
}

let dbPromise: Promise<IDBDatabase> | null = null;

function openDb(): Promise<IDBDatabase> {
  dbPromise ??= new Promise((resolve, reject) => {
    const req = indexedDB.open(DB_NAME, 1);
    req.onupgradeneeded = () => {
      if (!req.result.objectStoreNames.contains(STORE)) req.result.createObjectStore(STORE, { keyPath: "id" });
    };
    req.onsuccess = () => resolve(req.result);
    req.onerror = () => reject(req.error ?? new Error("IndexedDB unavailable"));
  });
  return dbPromise;
}

async function idb<T>(mode: IDBTransactionMode, op: (s: IDBObjectStore) => IDBRequest): Promise<T> {
  const db = await openDb();
  return new Promise<T>((resolve, reject) => {
    const tx = db.transaction(STORE, mode);
    const req = op(tx.objectStore(STORE));
    tx.oncomplete = () => resolve(req.result as T);
    tx.onerror = () => reject(tx.error ?? new Error("IndexedDB error"));
  });
}
