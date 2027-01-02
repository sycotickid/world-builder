import { Channel, invoke } from "@tauri-apps/api/core";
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
 * Custom URI schemes are exposed differently per webview: WebView2 (Windows) and Android
 * map `world://` to `http://world.localhost/`; WKWebView/WebKitGTK use `world://localhost/`.
 */
function schemeBase(scheme: string): string {
  const windowsLike = /Windows|Android/i.test(navigator.userAgent);
  return windowsLike ? `http://${scheme}.localhost` : `${scheme}://localhost`;
}

function channel(onProgress: (e: ProgressEvent) => void = () => {}): Channel<ProgressEvent> {
  const ch = new Channel<ProgressEvent>();
  ch.onmessage = onProgress;
  return ch;
}

/** Desktop host: Tauri commands implemented in `apps/desktop/src-tauri/src/commands.rs`. */
export class NativeEngine implements EngineAPI {
  private readonly tileBase = schemeBase("world");

  info(): Promise<EngineInfo> {
    return invoke("engine_info");
  }
  previewPlates(config: WorldConfig): Promise<WorldSummary> {
    return invoke("preview_plates", { config });
  }
  createProject(config: WorldConfig, name: string): Promise<ProjectInfo> {
    return invoke("create_project", { config, name });
  }
  getProject(projectId: string): Promise<ProjectInfo> {
    return invoke("get_project", { projectId });
  }
  runHistory(projectId: string, branchId: number, untilMyr: number, onProgress: (e: ProgressEvent) => void): Promise<void> {
    return invoke("run_history", { projectId, branchId, untilMyr, onProgress: channel(onProgress) });
  }
  continueBranch(projectId: string, branchId: number, addMyr: number, onProgress: (e: ProgressEvent) => void): Promise<void> {
    return invoke("continue_branch", { projectId, branchId, addMyr, onProgress: channel(onProgress) });
  }
  forkBranch(projectId: string, fromBranch: number, tMyr: number, config: WorldConfig, name: string): Promise<ProjectInfo> {
    return invoke("fork_branch", { projectId, fromBranch, tMyr, config, name });
  }
  getTimeline(projectId: string, branchId: number): Promise<Timeline> {
    return invoke("get_timeline", { projectId, branchId });
  }
  frameWorld(projectId: string, branchId: number, tMyr: number): Promise<WorldSummary> {
    return invoke("frame_world", { projectId, branchId, tMyr });
  }
  finishWorld(
    projectId: string,
    branchId: number,
    tMyr: number,
    config: WorldConfig | null,
    onProgress: (e: ProgressEvent) => void,
  ): Promise<WorldSummary> {
    return invoke("finish_world", { projectId, branchId, tMyr, config, onProgress: channel(onProgress) });
  }
  rerunFrom(worldId: string, stage: StageId, config: WorldConfig, onProgress: (e: ProgressEvent) => void): Promise<WorldSummary> {
    return invoke("rerun_from", { worldId, stage, config, onProgress: channel(onProgress) });
  }
  worldSummary(worldId: string): Promise<WorldSummary> {
    return invoke("world_summary", { worldId });
  }
  releaseWorld(worldId: string): Promise<void> {
    return invoke("release_world", { worldId });
  }
  closeProject(projectId: string): Promise<void> {
    return invoke("close_project", { projectId });
  }
  cancel(jobId: string): Promise<void> {
    return invoke("cancel_job", { jobId });
  }
  inspect(worldId: string, lat: number, lon: number): Promise<CellInfo> {
    return invoke("inspect", { worldId, lat, lon });
  }
  async vectors(worldId: string, kind: VectorKind): Promise<GeoJSON.FeatureCollection> {
    // Raw UTF-8 bytes (`tauri::ipc::Response`): one parse, no JSON-in-JSON escaping.
    const raw: ArrayBuffer | string = await invoke("vectors", { worldId, kind });
    const json = typeof raw === "string" ? raw : new TextDecoder().decode(raw);
    return JSON.parse(json) as GeoJSON.FeatureCollection;
  }
  sun(worldId: string, dayOfYear: number, hourUtc: number, centerLat: number, centerLon: number): Promise<SunState> {
    return invoke("sun", { worldId, dayOfYear, hourUtc, centerLat, centerLon });
  }
  chronicle(worldId: string): Promise<string> {
    return invoke("chronicle", { worldId });
  }
  async chronicleDoc(worldId: string): Promise<ChronicleDoc> {
    return JSON.parse(await invoke<string>("chronicle_doc", { worldId })) as ChronicleDoc;
  }
  async getChronicleEdits(worldId: string): Promise<ChronicleEdits> {
    return JSON.parse(await invoke<string>("get_chronicle_edits", { worldId })) as ChronicleEdits;
  }
  saveChronicleEdits(worldId: string, edits: ChronicleEdits): Promise<void> {
    return invoke("save_chronicle_edits", { worldId, json: JSON.stringify(edits) });
  }
  async getAnnotations(worldId: string): Promise<Annotations> {
    const json: string = await invoke("get_annotations", { worldId });
    return JSON.parse(json) as Annotations;
  }
  saveAnnotations(worldId: string, annotations: Annotations): Promise<void> {
    return invoke("save_annotations", { worldId, json: JSON.stringify(annotations) });
  }
  /** Dialogs are opened by the host, which only accepts export and open paths chosen in them. */
  pickSavePath(defaultName: string, filters: { name: string; extensions: string[] }[]): Promise<string | null> {
    return invoke("pick_save_path", { defaultName, filters });
  }
  pickDirectory(): Promise<string | null> {
    return invoke("pick_directory");
  }
  pickOpenPath(filters: { name: string; extensions: string[] }[]): Promise<string | null> {
    return invoke("pick_open_path", { filters });
  }
  export(worldId: string, req: ExportRequest, onProgress: (e: ProgressEvent) => void): Promise<ExportResult> {
    return invoke("export_world", { worldId, req, onProgress: channel(onProgress) });
  }
  listProjects(): Promise<SavedProject[]> {
    return invoke("list_projects");
  }
  saveProject(projectId: string): Promise<SavedProject> {
    return invoke("save_project", { projectId });
  }
  openProject(path: string, onProgress?: (e: ProgressEvent) => void): Promise<ProjectInfo> {
    return invoke("open_project", { path, onProgress: channel(onProgress) });
  }
  projectVersion(path: string): Promise<VersionCheck> {
    return invoke("project_version", { path });
  }
  recipeVersion(recipe: string): Promise<VersionCheck> {
    return invoke("recipe_version", { recipe });
  }
  deleteProject(path: string): Promise<void> {
    return invoke("delete_project", { path });
  }
  recipe(projectId: string): Promise<string> {
    return invoke("recipe", { projectId });
  }
  projectFromRecipe(recipe: string, onProgress?: (e: ProgressEvent) => void): Promise<ProjectInfo> {
    return invoke("project_from_recipe", { recipe, onProgress: channel(onProgress) });
  }
  tileUrl(worldId: string, layer: LayerId, detail?: TileDetail, grid?: TileGrid): string {
    return `${this.tileBase}/${worldId}/${encodeURIComponent(layer)}/{z}/{x}/{y}.png${tileQuery(detail, grid)}`;
  }
  vectorTileUrl(worldId: string, kind: "rivers", detail?: TileDetail, grid?: TileGrid): string {
    return `${this.tileBase}/${worldId}/${kind}/{z}/{x}/{y}.pbf${tileQuery(detail, grid)}`;
  }
  detailStatus(): Promise<DetailStatus> {
    return invoke("detail_status");
  }
  detailClear(): Promise<void> {
    return invoke("detail_clear");
  }
  detailRegionPlan(worldId: string, bounds: [number, number, number, number]): Promise<DetailRegionPlan> {
    return invoke("detail_region_plan", { worldId, bounds });
  }
  detailRegionGenerate(worldId: string, bounds: [number, number, number, number], level?: number): Promise<DetailRegion> {
    return invoke("detail_region_generate", { worldId, bounds, level });
  }
  detailRegionPause(regionId: number, paused: boolean): Promise<boolean> {
    return invoke("detail_region_pause", { regionId, paused });
  }
  detailRegionRemove(regionId: number): Promise<boolean> {
    return invoke("detail_region_remove", { regionId });
  }
}
