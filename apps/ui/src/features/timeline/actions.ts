/** Project / history orchestration (SPEC §9): create → run history → scrub → finish / continue / fork. */
import type { ProgressEvent, ProjectInfo, StageId, WorldConfig, WorldSummary } from "@terraforge/engine-api";
import { engine } from "../../engine";
import { attempt, runJob } from "../../lib/jobs";
import { layerDef } from "../../lib/layers";
import { store } from "../../store";

const PHASE_F: StageId[] = ["terrain", "climate", "hydrology", "epoch", "landforms", "biomes", "population"];

/**
 * Frame worlds by project/branch/time. The engine keeps only the 8 most recently created
 * frame worlds (`worldhost::state::AppState::prune_frames`); entries are evicted in creation
 * order with the same bound, so a cached id is always still registered (a larger cache handed
 * out pruned ids: blank tiles and "unknown world" history exports after scrubbing around).
 */
const frameCache = new Map<string, WorldSummary>();
const FRAME_CACHE_MAX = 8;
const worldCache = new Map<string, WorldSummary>();
let frameToken = 0;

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

/** Shows the history frame at `t` on the map (cached per branch/time; latest request wins). */
export async function showFrame(t: number): Promise<void> {
  const { project, branchId } = store();
  if (!project) return;
  const key = frameKey(project.id, branchId, t);
  const my = ++frameToken;
  let w = frameCache.get(key);
  if (!w) {
    try {
      w = await engine.frameWorld(project.id, branchId, t);
    } catch (e) {
      if (my === frameToken) store().pushToast("error", `Frame ${t} Myr: ${e instanceof Error ? e.message : String(e)}`);
      return;
    }
    frameCache.set(key, w);
    while (frameCache.size > FRAME_CACHE_MAX) frameCache.delete(frameCache.keys().next().value as string);
  }
  if (my !== frameToken) return;
  ensureFrameLayer();
  store().showWorld(w, "frame", { branchId, timeMyr: t });
}

export async function loadTimeline(branchId = store().branchId): Promise<void> {
  const project = store().project;
  if (!project) return;
  const tl = await attempt("Timeline", () => engine.getTimeline(project.id, branchId));
  if (tl && store().branchId === branchId) store().setTimeline(tl);
}

export async function refreshProject(): Promise<ProjectInfo | null> {
  const project = store().project;
  if (!project) return null;
  const p = await attempt("Project", () => engine.getProject(project.id));
  if (p) store().setProject(p);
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
        if (store().branchId !== branchId) return;
        store().setTimeline(tl);
        store().setScrub(t);
        return showFrame(snapTime(t));
      })
      .catch(() => undefined)
      .finally(() => (inFlight = false));
  };
  await runJob("history", label, fn, tick);
  await refreshProject();
  await loadTimeline(branchId);
  const end = store().timeline?.endMyr ?? 0;
  store().setScrub(end);
  await showFrame(end);
}

export async function previewPlates(): Promise<void> {
  const w = await runJob("preview", "Plate preview", () => engine.previewPlates(store().config));
  if (!w) return;
  store().setMap({ baseLayer: "plates" });
  store().toggleVector("plates", true);
  store().showWorld(w, "preview");
}

/**
 * Frees the engine memory of the project being replaced (UI-04 / HOST-02): its history, frames,
 * finished worlds and caches. Fire-and-forget; engines without `closeProject` keep it.
 */
function releaseReplacedProject(next: ProjectInfo): void {
  const prev = store().project;
  if (!prev || prev.id === next.id || !engine.closeProject) return;
  for (const k of [...frameCache.keys()]) if (k.startsWith(`${prev.id}:`)) frameCache.delete(k);
  void engine.closeProject(prev.id).catch(() => {});
}

export async function createAndRun(): Promise<void> {
  const { config, projectName } = store();
  const project = await runJob("other", "Create project", () => engine.createProject(config, projectName));
  if (!project) return;
  releaseReplacedProject(project);
  const main = project.branches.find((b) => b.parent === null) ?? project.branches[0];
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
  if (!project) return;
  const before = new Set(project.branches.map((b) => b.id));
  const updated = await attempt("Fork", () => engine.forkBranch(project.id, branchId, tMyr, config, name));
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
  store().setBranch(id);
  store().setTimeline(null);
  void loadTimeline(id).then(() => {
    const tl = store().timeline;
    if (!tl) return;
    const t = Math.min(Math.max(store().scrubMyr, tl.startMyr), tl.endMyr);
    store().setScrub(t);
    void showFrame(snapTime(t));
  });
}

export const PHASE_F_STAGES = PHASE_F;

function chooseExploreLayer(w: WorldSummary): void {
  store().setMap({ baseLayer: w.stages.includes("biomes") ? "satellite" : "elevation" });
}

export async function finishHere(tMyr = store().scrubMyr): Promise<void> {
  const { project, branchId } = store();
  if (!project) return;
  const w = await runJob("finish", `Finish world @ ${tMyr} Myr`, (onP) => engine.finishWorld(project.id, branchId, tMyr, null, onP));
  if (!w) return;
  worldCache.set(w.id, w);
  chooseExploreLayer(w);
  store().showWorld(w, "finished", { branchId, timeMyr: tMyr });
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
  store().showWorld(w, "finished", worldRef);
}

/**
 * Opens a finished world listed on a branch. Worlds from a reopened project file are listed as
 * `pending` and re-finished here (deterministic: identical to the saved world) under their id.
 */
export async function openFinished(worldId: string, branchId: number, timeMyr: number, pending = false): Promise<void> {
  // The engine unloads least-recently-used finished worlds (listed as pending again): rebuild
  // when pending, or when the engine no longer knows the id.
  let rebuild = pending;
  if (!rebuild && engine.worldSummary) {
    rebuild = await engine.worldSummary(worldId).then(
      (s) => (worldCache.set(worldId, s), false),
      () => true,
    );
  }
  if (rebuild) {
    const project = store().project;
    if (!project) return;
    const rebuilt = await runJob("finish", `Rebuild finished world @ ${timeMyr} Myr`, (onP) => engine.finishWorld(project.id, branchId, timeMyr, null, onP));
    if (!rebuilt) return;
    worldCache.set(rebuilt.id, rebuilt);
    await refreshProject();
    if (rebuilt.id !== worldId) {
      // Older hosts register a new id; open that one.
      worldId = rebuilt.id;
    }
  }
  let w = worldCache.get(worldId) ?? null;
  if (!w && engine.worldSummary) w = await attempt("World", () => engine.worldSummary!(worldId));
  if (!w) {
    const cfg = store().project?.config;
    // Fallback: the API has no world lookup; assume a complete Phase F world.
    w = {
      id: worldId,
      cells: 0,
      radiusKm: 6371 * (cfg?.planet.radiusEarths ?? 1),
      oceanFraction: cfg?.planet.oceanFraction ?? 0.7,
      minElevation: 0,
      maxElevation: 0,
      millis: 0,
      timeMyr,
      stages: cfg?.population.detail === "off" ? PHASE_F.slice(0, 5) : [...PHASE_F],
    };
  }
  worldCache.set(worldId, w);
  if (store().branchId !== branchId) {
    // Not switchBranch: its deferred frame display would replace the finished world.
    store().setBranch(branchId);
    store().setTimeline(null);
    await loadTimeline(branchId);
  }
  store().setScrub(timeMyr);
  chooseExploreLayer(w);
  store().showWorld(w, "finished", { branchId, timeMyr });
}

/** Adopts a project from the library or a recipe. */
export async function adoptProject(p: ProjectInfo): Promise<void> {
  releaseReplacedProject(p);
  store().setProject(p);
  store().replaceConfig(p.config);
  store().setProjectName(p.name);
  const main = p.branches.find((b) => b.parent === null) ?? p.branches[0];
  store().setBranch(main?.id ?? 0);
  store().setTimelineDock({ open: true });
  store().setTimeline(null);
  await loadTimeline(main?.id ?? 0);
  const end = store().timeline?.endMyr ?? 0;
  store().setScrub(end);
  if (end > 0) await showFrame(end);
}
