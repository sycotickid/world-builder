/** Project / history orchestration (SPEC §9): create → run history → scrub → finish / continue / fork. */
import type { ProgressEvent, ProjectInfo, StageId, WorldConfig, WorldSummary } from "@terraforge/engine-api";
import { engine } from "../../engine";
import { errorText } from "../../lib/errors";
import { attempt, runJob } from "../../lib/jobs";
import { layerDef } from "../../lib/layers";
import { clearVectors } from "../../lib/vectorCache";
import { store, type WorldKind } from "../../store";
import { useChronicle } from "../chronicle/state";
import { discardPendingSave } from "../labels/actions";

/** Phase F stages that can be re-run from, in order. */
export const PHASE_F_STAGES: StageId[] = ["terrain", "climate", "hydrology", "epoch", "landforms", "biomes", "population"];

/**
 * Frame worlds by project/branch/time. The engine keeps only the 8 most recently created
 * frame worlds (`worldhost::state::AppState::prune_frames`); entries are evicted in creation
 * order with the same bound, so a cached id is always still registered (a larger cache handed
 * out pruned ids: blank tiles and "unknown world" history exports after scrubbing around).
 */
const frameCache = new Map<string, WorldSummary>();
const FRAME_CACHE_MAX = 8;
const worldCache = new Map<string, WorldSummary>();

/** Latest frame request; older frame loads are dropped when they resolve. */
let frameToken = 0;
/**
 * View generation: bumped whenever something other than a history frame takes the map (a finished
 * world, a preview, another project). Deferred frame displays (scrub debounce, in-flight
 * `frameWorld`, branch switch, live history follow) carry the generation they were requested in and
 * are dropped if it changed, so they cannot flip the map back to a frame.
 */
let viewGen = 0;
let frameTimer: ReturnType<typeof setTimeout> | undefined;

/** Current view generation (for deferred `showFrame` calls). */
export function currentViewGen(): number {
  return viewGen;
}

/** Cancels the pending scrub-debounced frame. */
export function cancelScheduledFrame(): void {
  clearTimeout(frameTimer);
  frameTimer = undefined;
}

/** Shows the frame at `t` after `delayMs` unless another frame or world is shown first (scrubbing). */
export function scheduleFrame(t: number, delayMs = 140): void {
  cancelScheduledFrame();
  const gen = viewGen;
  frameTimer = setTimeout(() => {
    frameTimer = undefined;
    void showFrame(t, gen);
  }, delayMs);
}

/** Invalidates every pending frame display (see `viewGen`). */
export function invalidateFrames(): void {
  viewGen++;
  frameToken++;
  cancelScheduledFrame();
}

/** Shows a non-frame world and drops any frame load still in flight. */
function showExclusive(w: WorldSummary, kind: Exclude<WorldKind, "frame">, ref: { branchId: number; timeMyr: number } | null = null): void {
  invalidateFrames();
  store().showWorld(w, kind, ref);
}

function frameKey(projectId: string, branchId: number, t: number): string {
  return `${projectId}:${branchId}:${t}`;
}

/** Snaps a time to the project's frame interval and the branch's range. */
export function snapTime(t: number): number {
  const { project, timeline } = store();
  const step = project?.config.timeline.frameIntervalMyr ?? 1;
  const start = timeline?.startMyr ?? 0;
  const end = timeline?.endMyr ?? 0;
  const snapped = Math.round(t / step) * step;
  return Math.max(start, Math.min(end, snapped));
}

function ensureFrameLayer(): void {
  const def = layerDef(store().baseLayer);
  if (def?.stage) store().setMap({ baseLayer: "plates" });
}

/** Registers (or reuses) the frame world at `t` without showing it. Throws on engine errors. */
export async function frameFor(branchId: number, t: number): Promise<WorldSummary | null> {
  const project = store().project;
  if (!project) return null;
  const key = frameKey(project.id, branchId, t);
  let w = frameCache.get(key);
  if (!w) {
    w = await engine.frameWorld(project.id, branchId, t);
    frameCache.set(key, w);
    while (frameCache.size > FRAME_CACHE_MAX) frameCache.delete(frameCache.keys().next().value as string);
  }
  return w;
}

/**
 * Shows the history frame at `t` on the map (cached per branch/time; latest request wins).
 * `gen` is the view generation the request belongs to (default: now). Returns the frame shown, or
 * null when it failed or was superseded.
 */
export async function showFrame(t: number, gen = viewGen): Promise<WorldSummary | null> {
  const { project, branchId } = store();
  if (!project || gen !== viewGen) return null;
  cancelScheduledFrame();
  const my = ++frameToken;
  let w: WorldSummary | null;
  try {
    w = await frameFor(branchId, t);
  } catch (e) {
    if (my === frameToken && gen === viewGen) store().pushToast("error", `Frame ${t} Myr: ${errorText(e)}`);
    return null;
  }
  if (!w || my !== frameToken || gen !== viewGen || store().project?.id !== project.id || store().branchId !== branchId) return null;
  ensureFrameLayer();
  store().showWorld(w, "frame", { branchId, timeMyr: t });
  return w;
}

const CHRONICLE_INITIAL = useChronicle.getState();

/**
 * Clears everything that belongs to the displayed world/project: the map world, inspector cell,
 * chronicle, export history settings and pending frame loads (opening or creating a project).
 */
export function resetWorkspace(): void {
  invalidateFrames();
  store().showWorld(null, null);
  store().setCell(null);
  store().setChronicleOpen(false);
  const { width, collapsed } = useChronicle.getState();
  useChronicle.setState({ ...CHRONICLE_INITIAL, width, collapsed });
  store().setExport({ branchId: undefined, fromMyr: undefined, toMyr: undefined });
  store().setExportResult(null);
}

export async function loadTimeline(branchId = store().branchId): Promise<void> {
  const project = store().project;
  if (!project) return;
  const tl = await attempt("Timeline", () => engine.getTimeline(project.id, branchId));
  if (tl && store().branchId === branchId && store().project?.id === project.id) store().setTimeline(tl);
}

export async function refreshProject(): Promise<ProjectInfo | null> {
  const project = store().project;
  if (!project) return null;
  const p = await attempt("Project", () => engine.getProject(project.id));
  if (p && store().project?.id === p.id) store().setProject(p);
  return p;
}

/**
 * Runs a history job while the timeline fills in and the map follows the newest frame
 * ("live plate animation"). Completed frames are kept if cancelled.
 */
async function runHistoryLive(label: string, fn: (onProgress: (e: ProgressEvent) => void) => Promise<void>): Promise<void> {
  const project = store().project;
  if (!project) return;
  const branchId = store().branchId;
  // Following the newest frame stops once another world is opened.
  const gen = viewGen;
  let last = 0;
  let inFlight = false;
  const tick = (e: ProgressEvent) => {
    const now = performance.now();
    if (now - last < 700 || inFlight || e.timeMyr === undefined) return;
    last = now;
    inFlight = true;
    const t = e.timeMyr;
    engine
      .getTimeline(project.id, branchId)
      .then((tl) => {
        if (store().branchId !== branchId || store().project?.id !== project.id) return;
        store().setTimeline(tl);
        if (gen !== viewGen) return;
        store().setScrub(t);
        return showFrame(snapTime(t), gen);
      })
      .catch(() => undefined)
      .finally(() => (inFlight = false));
  };
  await runJob("history", label, fn, tick);
  if (store().project?.id !== project.id) return;
  await refreshProject();
  await loadTimeline(branchId);
  if (gen !== viewGen) return;
  const end = store().timeline?.endMyr ?? 0;
  store().setScrub(end);
  await showFrame(end, gen);
}

export async function previewPlates(): Promise<void> {
  const w = await runJob("preview", "Plate preview", () => engine.previewPlates(store().config));
  if (!w) return;
  store().setMap({ baseLayer: "plates" });
  store().toggleVector("plates", true);
  showExclusive(w, "preview");
}

/**
 * Frees the engine memory of the project being replaced (UI-04 / HOST-02): its history, frames,
 * finished worlds and caches. Fire-and-forget; engines without `closeProject` keep it.
 */
function releaseReplacedProject(next: ProjectInfo): void {
  const prev = store().project;
  if (!prev || prev.id === next.id) return;
  // Summaries and vectors of the replaced project's worlds are never shown again.
  for (const k of [...frameCache.keys()]) if (k.startsWith(`${prev.id}:`)) frameCache.delete(k);
  worldCache.clear();
  clearVectors();
  if (engine.closeProject) void engine.closeProject(prev.id).catch(() => {});
}

/**
 * The engine crashed and was replaced (web worker): every project and world it held is gone and
 * the new instance reuses their ids, so all cached ids are dropped and the workspace is cleared.
 */
export function handleEngineRestart(message: string): void {
  frameCache.clear();
  worldCache.clear();
  clearVectors();
  discardPendingSave();
  resetWorkspace();
  store().setProject(null);
  store().setTimeline(null);
  store().setScrub(0);
  store().pushToast("error", message);
}

export async function createAndRun(): Promise<void> {
  const { config, projectName } = store();
  const project = await runJob("other", "Create project", () => engine.createProject(config, projectName));
  if (!project) return;
  releaseReplacedProject(project);
  const main = project.branches.find((b) => b.parent === null) ?? project.branches[0];
  resetWorkspace();
  store().setProject(project);
  store().setBranch(main?.id ?? 0);
  store().setTimeline(null);
  store().setScrub(0);
  store().setTimelineDock({ open: true });
  await runHistoryLive("Building history", (onP) => engine.runHistory(project.id, main?.id ?? 0, config.timeline.durationMyr, onP));
}

/** Resumes history on the current branch up to the configured duration (e.g. after a cancel). */
export async function resumeHistory(): Promise<void> {
  const { project, branchId } = store();
  if (!project) return;
  await runHistoryLive("Building history", (onP) => engine.runHistory(project.id, branchId, project.config.timeline.durationMyr, onP));
}

export async function continueHere(addMyr: number): Promise<void> {
  const { project, branchId } = store();
  if (!project || !(addMyr > 0)) return;
  await runHistoryLive(`Continue +${addMyr} Myr`, (onP) => engine.continueBranch(project.id, branchId, addMyr, onP));
}

export async function forkAt(tMyr: number, config: WorldConfig, name: string): Promise<void> {
  const { project, branchId } = store();
  if (!project || !Number.isFinite(tMyr)) return;
  const before = new Set(project.branches.map((b) => b.id));
  const updated = await attempt("Fork", () => engine.forkBranch(project.id, branchId, snapTime(tMyr), config, name));
  if (!updated) return;
  store().setProject(updated);
  const fresh = updated.branches.find((b) => !before.has(b.id));
  if (!fresh) return;
  switchBranch(fresh.id);
  const parentEnd = project.branches.find((b) => b.id === branchId)?.endMyr ?? 0;
  const until = Math.max(parentEnd, config.timeline.durationMyr);
  await runHistoryLive(`Fork "${fresh.name}"`, (onP) => engine.runHistory(updated.id, fresh.id, until, onP));
}

export function switchBranch(id: number): void {
  const gen = viewGen;
  store().setBranch(id);
  store().setTimeline(null);
  void loadTimeline(id).then(() => {
    const tl = store().timeline;
    if (!tl || gen !== viewGen || store().branchId !== id) return;
    const t = Math.min(Math.max(store().scrubMyr, tl.startMyr), tl.endMyr);
    store().setScrub(t);
    void showFrame(snapTime(t), gen);
  });
}

function chooseExploreLayer(w: WorldSummary): void {
  store().setMap({ baseLayer: w.stages.includes("biomes") ? "satellite" : "elevation" });
}

export async function finishHere(tMyr = store().scrubMyr): Promise<void> {
  const { project, branchId } = store();
  if (!project) return;
  const w = await runJob("finish", `Finish world @ ${tMyr} Myr`, (onP) => engine.finishWorld(project.id, branchId, tMyr, null, onP));
  if (!w || store().project?.id !== project.id) return;
  worldCache.set(w.id, w);
  chooseExploreLayer(w);
  showExclusive(w, "finished", { branchId, timeMyr: tMyr });
  store().setTab("layers");
  await refreshProject();
}

/** Re-runs Phase F from a stage with the current setup config (SPEC §9.4). */
export async function rerunFrom(stage: StageId): Promise<void> {
  const { world, worldRef, config } = store();
  if (!world) return;
  const w = await runJob("finish", `Re-run from ${stage}`, (onP) => engine.rerunFrom(world.id, stage, config, onP));
  if (!w) return;
  worldCache.set(w.id, w);
  showExclusive(w, "finished", worldRef);
}

/**
 * Opens a finished world listed on a branch. Worlds from a reopened project file are listed as
 * `pending` and re-finished here (deterministic: identical to the saved world) under their id.
 */
export async function openFinished(worldId: string, branchId: number, timeMyr: number, pending = false): Promise<void> {
  // Opening wins over any frame still loading, including while this one is rebuilt or looked up.
  invalidateFrames();
  const gen = viewGen;
  // The engine unloads least-recently-used finished worlds (listed as pending again), so a world
  // seen before is checked for residency and rebuilt when the engine no longer holds it.
  const resident = pending && !worldCache.has(worldId) ? null : await engine.worldSummary(worldId).catch(() => null);
  if (gen !== viewGen) return;
  if (resident) worldCache.set(worldId, resident);
  else worldCache.delete(worldId);
  if (!resident) {
    const project = store().project;
    if (!project) return;
    const rebuilt = await runJob("finish", `Rebuild finished world @ ${timeMyr} Myr`, (onP) => engine.finishWorld(project.id, branchId, timeMyr, null, onP));
    if (!rebuilt) return;
    worldCache.set(rebuilt.id, rebuilt);
    await refreshProject();
    // Older hosts register a new id; open that one.
    worldId = rebuilt.id;
  }
  const w = worldCache.get(worldId) ?? (await attempt("World", () => engine.worldSummary(worldId)));
  if (!w || gen !== viewGen) return;
  worldCache.set(worldId, w);
  if (store().branchId !== branchId) {
    // Not switchBranch: its deferred frame display would replace the finished world.
    store().setBranch(branchId);
    store().setTimeline(null);
    await loadTimeline(branchId);
    if (gen !== viewGen) return;
  }
  store().setScrub(timeMyr);
  chooseExploreLayer(w);
  showExclusive(w, "finished", { branchId, timeMyr });
}

/** Adopts a project from the library or a recipe. */
export async function adoptProject(p: ProjectInfo): Promise<void> {
  releaseReplacedProject(p);
  resetWorkspace();
  store().setProject(p);
  store().replaceConfig(p.config);
  store().setProjectName(p.name);
  const main = p.branches.find((b) => b.parent === null) ?? p.branches[0];
  store().setBranch(main?.id ?? 0);
  store().setTimelineDock({ open: true });
  store().setTimeline(null);
  const gen = viewGen;
  await loadTimeline(main?.id ?? 0);
  if (gen !== viewGen || store().project?.id !== p.id) return;
  const end = store().timeline?.endMyr ?? 0;
  store().setScrub(end);
  if (end > 0) await showFrame(end, gen);
}
