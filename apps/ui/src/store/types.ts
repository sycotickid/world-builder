import type {
  CellInfo,
  DetailRegion,
  DetailRegionPlan,
  EngineInfo,
  ExportKind,
  ExportRequest,
  ExportResult,
  ProgressEvent,
  ProjectInfo,
  SunState,
  Timeline,
  WorldConfig,
  WorldSummary,
} from "@terraforge/engine-api";
import type { FlatProjection, MapProjection } from "../map/flatMaps";

export type TabId = "setup" | "layers" | "inspector" | "labels" | "export" | "library";

export type MapTool =
  | "inspect"
  | "seed"
  | "spawn"
  | "pin"
  | "text"
  | "line"
  | "polygon"
  | "move"
  | "measure-line"
  | "measure-area"
  | "detail-area";

/** `[west, south, east, north]` degrees. */
export type Bounds = [number, number, number, number];

export interface RegionCandidate {
  bounds: Bounds;
  /** The engine's plan (`null` while it is being computed or after an error). */
  plan: DetailRegionPlan | null;
  error: string | null;
  /** The level picked from the plan's options (default: the suggested one). */
  level?: number;
  /** The engine is starting it (Generate pressed). */
  generating?: boolean;
}

export type ToastKind = "error" | "info" | "success";
export interface Toast {
  id: number;
  kind: ToastKind;
  text: string;
}

export type JobKind = "history" | "finish" | "export" | "preview" | "other";
export interface JobState {
  kind: JobKind;
  label: string;
  stage: string;
  fraction: number;
  jobId: string | null;
  timeMyr: number | null;
  /** Stages seen so far (for the Phase F progress view). */
  stagesSeen: string[];
}

// ---------------------------------------------------------------------------------------------

export interface UiSlice {
  tab: TabId;
  setTab: (t: TabId) => void;
  toasts: Toast[];
  pushToast: (kind: ToastKind, text: string) => void;
  dismissToast: (id: number) => void;
  job: JobState | null;
  startJob: (kind: JobKind, label: string) => void;
  updateJob: (e: ProgressEvent) => void;
  endJob: () => void;
  timelineOpen: boolean;
  timelineHeight: number;
  setTimelineDock: (p: { open?: boolean; height?: number }) => void;
  chronicleOpen: boolean;
  setChronicleOpen: (o: boolean) => void;
  engineInfo: EngineInfo | null;
  setEngineInfo: (i: EngineInfo) => void;
}

export interface SetupSlice {
  config: WorldConfig;
  setConfig: (fn: (c: WorldConfig) => void) => void;
  replaceConfig: (c: WorldConfig) => void;
  projectName: string;
  setProjectName: (n: string) => void;
  selectedSeed: number | null;
  selectSeed: (i: number | null) => void;
}

export type WorldKind = "preview" | "frame" | "finished";

export interface ProjectSlice {
  project: ProjectInfo | null;
  setProject: (p: ProjectInfo | null) => void;
  branchId: number;
  setBranch: (id: number) => void;
  timeline: Timeline | null;
  setTimeline: (t: Timeline | null) => void;
  scrubMyr: number;
  setScrub: (t: number) => void;
  /** World currently drawn on the map. */
  world: WorldSummary | null;
  worldKind: WorldKind | null;
  /** For finished worlds: where on the timeline they sit. */
  worldRef: { branchId: number; timeMyr: number } | null;
  showWorld: (w: WorldSummary | null, kind: WorldKind | null, ref?: { branchId: number; timeMyr: number } | null) => void;
}

export type VectorToggle =
  | "coastline"
  | "contours"
  | "rivers"
  | "lakes"
  | "plates"
  | "jets"
  | "settlements"
  | "routes"
  | "regions"
  | "migrations"
  | "graticule"
  | "labels";

export interface MapSlice {
  /** Layer family, e.g. `temperature`; resolved with month/step into a LayerId. */
  baseLayer: string;
  month: number;
  stepM: number;
  baseOpacity: number;
  overlayLayer: string | null;
  overlayOpacity: number;
  hillshade: boolean;
  hillshadeExaggeration: number;
  terrain3d: boolean;
  terrainExaggeration: number;
  /** Detail-erosion mountains on deep-zoom tiles (user setting, persisted). */
  detailRelief: boolean;
  /** Tile-URL version of solved detail patches (`EngineAPI.detailStatus`). */
  detailVersion: number;
  /** Detail patches queued or being solved (for a status hint). */
  detailPending: number;
  /** High-detail regions of every world (`EngineAPI.detailStatus().regions`). */
  detailRegions: DetailRegion[];
  /** An area picked for high detail, awaiting the user's go-ahead. */
  regionCandidate: RegionCandidate | null;
  /** Rectangle being dragged with the "detail-area" tool (`[west, south, east, north]`). */
  regionDrag: Bounds | null;
  projection: MapProjection;
  /** The 2D map shown last, for returning to it from the globe. */
  flatProjection: FlatProjection;
  vectors: Record<VectorToggle, boolean>;
  contourStep: number;
  sunEnabled: boolean;
  dayOfYear: number;
  hourUtc: number;
  terminator: boolean;
  sunState: SunState | null;
  glyphsAvailable: boolean | null;
  setMap: (p: Partial<Omit<MapSlice, "setMap" | "toggleVector">>) => void;
  toggleVector: (v: VectorToggle, on: boolean) => void;
  tool: MapTool;
  setTool: (t: MapTool) => void;
}

export interface InspectorSlice {
  cell: CellInfo | null;
  cellLoading: boolean;
  setCell: (c: CellInfo | null, loading?: boolean) => void;
}

export interface LabelsSlice {
  annotations: GeoJSON.FeatureCollection;
  annotationsWorld: string | null;
  setAnnotations: (fc: GeoJSON.FeatureCollection, worldId?: string | null) => void;
  editAnnotations: (fn: (features: GeoJSON.Feature[]) => GeoJSON.Feature[]) => void;
  selectedAnn: string | null;
  selectAnn: (id: string | null) => void;
  /** Key of the auto label selected for editing (see lib/annotations labelKey). */
  selectedLabel: string | null;
  selectLabel: (key: string | null) => void;
  /** Vertices of the line/polygon being drawn. */
  draft: [number, number][];
  setDraft: (d: [number, number][]) => void;
  measure: [number, number][];
  setMeasure: (m: [number, number][]) => void;
}

export type ExportDraft = Omit<ExportRequest, "outPath"> & { outPath: string };

export interface ExportSlice {
  exportDraft: ExportDraft;
  setExport: (p: Partial<ExportDraft>) => void;
  exportResult: ExportResult | null;
  setExportResult: (r: ExportResult | null) => void;
}

export type AppState = UiSlice & SetupSlice & ProjectSlice & MapSlice & InspectorSlice & LabelsSlice & ExportSlice;

export const DEFAULT_EXPORT_KIND: ExportKind = "heightmapPng16";
