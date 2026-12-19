/**
 * EngineAPI: the single boundary between the UI and a simulation host (SPEC §9).
 *
 * `NativeEngine` talks to the Tauri desktop backend; `WasmEngine` runs the same Rust engine compiled
 * to WebAssembly in a Web Worker (web build, M11); `MockEngine` is a TypeScript stand-in for UI work.
 */

import type { PopulationDetail, WorldConfig } from "./config";

export * from "./config";

export interface EngineInfo {
  engineVersion: string;
  appVersion: string;
  host: "native" | "wasm";
  threads: number;
}

export interface WorldSummary {
  id: string;
  cells: number;
  radiusKm: number;
  oceanFraction: number;
  minElevation: number;
  maxElevation: number;
  millis: number;
  /** History time this world represents (Myr). */
  timeMyr: number;
  /** Stages present: "terrain" | "climate" | "hydrology" | "epoch" | "landforms" | "biomes" | "population". */
  stages: string[];
  /** Population detail tier the world was simulated at (absent before the population stage). */
  populationDetail?: PopulationDetail;
  /** Whether this world simulated historical eras (its own config; absent before population). */
  populationEras?: boolean;
}

/** Streaming progress for long jobs. */
export interface ProgressEvent {
  jobId: string;
  stage: string;
  /** 0–1 within the stage. */
  fraction: number;
  /** For history runs: the latest simulated time. */
  timeMyr?: number;
}

export interface Metrics {
  timeMyr: number;
  landFraction: number;
  continentCount: number;
  largestLandmassShare: number;
  orogenKm: number;
  meanPlateSpeedCmYr: number;
  plateCount: number;
  co2Ppm: number;
  estGlobalTempC: number;
}

export interface Marker {
  timeMyr: number;
  kind: "supercontinent" | "dispersal" | "snowball" | "rift" | "collision" | "reorganisation" | "subduction";
  label: string;
  lat: number | null;
  lon: number | null;
}

export interface BranchInfo {
  id: number;
  name: string;
  parent: number | null;
  forkMyr: number;
  endMyr: number;
  /**
   * Finished worlds attached to this branch. `pending`: listed in a reopened project file but
   * not rebuilt yet; `finishWorld(project, branch, timeMyr, null)` re-finishes it
   * deterministically under the same `worldId`.
   */
  worlds: { worldId: string; timeMyr: number; pending?: boolean }[];
}

export interface ProjectInfo {
  id: string;
  name: string;
  config: WorldConfig;
  branches: BranchInfo[];
}

export interface Timeline {
  branchId: number;
  metrics: Metrics[];
  markers: Marker[];
  startMyr: number;
  endMyr: number;
}

/** Everything known about one cell, for the inspector. Absent stages are null. */
export interface CellInfo {
  cell: number;
  lat: number;
  lon: number;
  elevation: number;
  plate: number | null;
  crust: string | null;
  crustAgeMyr: number | null;
  boundary: string | null;
  /** Volcanic rocks from the history's magmatism; null where there are none. */
  volcanic: {
    rock: string;
    thicknessM: number;
    source: string;
    /** Myr since the last eruption; null if erupting now. */
    lastEruptionMyr: number | null;
  } | null;
  /** Monthly °C and mm. */
  temperature: number[] | null;
  precipitation: number[] | null;
  windAnnual: { speed: number; bearingDeg: number } | null;
  dischargeM3s: number | null;
  riverOrder: number | null;
  lake: { id: number; name: string | null; salt: boolean; endorheic: boolean } | null;
  biome: string | null;
  koppen: string | null;
  nppGcM2: number | null;
  soil: number | null;
  aridity: number | null;
  populationPerKm2: number | null;
  region: string | null;
  /** Notable landform this cell belongs to (landforms stage). */
  landform: { kind: string; name: string; labelled: boolean; reliefM: number; lengthKm: number } | null;
  nearestSettlement: { name: string; distanceKm: number } | null;
}

/**
 * Vector overlays returned as GeoJSON FeatureCollections (lon/lat). Kinds:
 * `coastline`, `contours:<step m>`, `rivers`, `lakes`, `plates` (boundaries), `jets:<month|annual>`,
 * `settlements`, `routes`, `regions`, `migrations`, `labels` (auto labels), `graticule`.
 */
export type VectorKind = string;

/** User annotations (pins, text, lines, polygons) stored separately from generated data. */
export type Annotations = GeoJSON.FeatureCollection;

export interface SunState {
  /** Sub-solar point. */
  lat: number;
  lon: number;
  /** For MapLibre hillshade at the map centre. */
  azimuthDeg: number;
  elevationDeg: number;
}

export type ExportKind =
  | "heightmapPng16"
  | "heightmapR16"
  | "heightmapR32"
  | "heightmapGeoTiff"
  | "colorMap"
  | "stepMapPng"
  | "stepMapSvg"
  | "normalMap"
  | "splatMaps"
  | "vectorGeoJson"
  | "vectorSvg"
  | "cubeMap"
  | "dataCsv"
  | "poster"
  | "terrainTiles"
  | "historyFrame"
  | "historyAnimation"
  | "chronicle"
  | "worldFile";

export type ProjectionId =
  | "equirectangular"
  | "mercator"
  | "robinson"
  | "mollweide"
  | "orthographic"
  | "azimuthalEquidistant"
  | "cubeFaces";

export interface ExportRequest {
  kind: ExportKind;
  /** Raster layer id for colour maps, e.g. `biome`, `satellite`, `elevation`. */
  layer?: string;
  projection: ProjectionId;
  /** Centre for orthographic / azimuthal projections. */
  centerLat?: number;
  centerLon?: number;
  /** Angular radius (deg) for azimuthal crops. */
  radiusDeg?: number;
  width: number;
  height: number;
  /** [west, south, east, north] degrees, equirectangular/mercator only. */
  crop?: [number, number, number, number];
  /** Heightmaps. */
  normalize?: boolean;
  includeBathymetry?: boolean;
  /** Step maps. */
  stepM?: number;
  /** Vector kinds to include (vector/poster exports). */
  vectors?: VectorKind[];
  title?: string;
  hillshade?: boolean;
  /**
   * Detail-erosion relief (ridges, spurs, dendritic valleys) for heightmap, colour, hillshade and
   * normal exports at ≤ ~2 km per pixel; ignored for coarser rasters. Slow (minutes for large
   * areas), off by default.
   */
  detailErosion?: boolean;
  /** History exports. */
  branchId?: number;
  fromMyr?: number;
  toMyr?: number;
  /** Absolute output path (file or directory) chosen with the native dialog. */
  outPath: string;
}

export interface ExportResult {
  files: string[];
  millis: number;
}

export interface SavedProject {
  id: string;
  name: string;
  path: string;
  modified: string;
  thumbnail: string | null;
}

/** Phase F stages that can be re-run from (SPEC §9 "Re-generate from stage"). */
export type StageId = "terrain" | "climate" | "hydrology" | "epoch" | "landforms" | "biomes" | "population";

export interface EngineAPI {
  info(): Promise<EngineInfo>;

  /** Instant Draft plate/continent preview for the setup screen (no history). */
  previewPlates(config: WorldConfig): Promise<WorldSummary>;

  createProject(config: WorldConfig, name: string): Promise<ProjectInfo>;
  getProject(projectId: string): Promise<ProjectInfo>;
  /** Runs Phase H on a branch up to `untilMyr` (default: config duration). */
  runHistory(projectId: string, branchId: number, untilMyr: number, onProgress: (e: ProgressEvent) => void): Promise<void>;
  continueBranch(projectId: string, branchId: number, addMyr: number, onProgress: (e: ProgressEvent) => void): Promise<void>;
  forkBranch(projectId: string, fromBranch: number, tMyr: number, config: WorldConfig, name: string): Promise<ProjectInfo>;
  getTimeline(projectId: string, branchId: number): Promise<Timeline>;
  /** Registers a renderable world for a history frame; returns its summary (id usable in tileUrl/vectors). */
  frameWorld(projectId: string, branchId: number, tMyr: number): Promise<WorldSummary>;
  /** Phase F: full world at `tMyr` with the project's (or given) config. */
  finishWorld(projectId: string, branchId: number, tMyr: number, config: WorldConfig | null, onProgress: (e: ProgressEvent) => void): Promise<WorldSummary>;
  /** Re-runs Phase F from `stage` with a patched config. Returns a new world id. */
  rerunFrom(worldId: string, stage: StageId, config: WorldConfig, onProgress: (e: ProgressEvent) => void): Promise<WorldSummary>;
  cancel(jobId: string): Promise<void>;
  /**
   * Optional: summary of an already-registered (e.g. finished) world, so the UI can reopen worlds
   * listed in `BranchInfo.worlds`. Without it the UI synthesises a summary from the project config.
   */
  worldSummary?(worldId: string): Promise<WorldSummary>;

  inspect(worldId: string, lat: number, lon: number): Promise<CellInfo>;
  vectors(worldId: string, kind: VectorKind): Promise<GeoJSON.FeatureCollection>;
  sun(worldId: string, dayOfYear: number, hourUtc: number, centerLat: number, centerLon: number): Promise<SunState>;
  /** Era list / chronicle (population eras), Markdown. */
  chronicle(worldId: string): Promise<string>;

  getAnnotations(worldId: string): Promise<Annotations>;
  saveAnnotations(worldId: string, annotations: Annotations): Promise<void>;

  /** Native file dialogs. */
  pickSavePath(defaultName: string, filters: { name: string; extensions: string[] }[]): Promise<string | null>;
  pickDirectory(): Promise<string | null>;
  pickOpenPath(filters: { name: string; extensions: string[] }[]): Promise<string | null>;
  export(worldId: string, req: ExportRequest, onProgress: (e: ProgressEvent) => void): Promise<ExportResult>;

  /** Project library (recipes + annotations; worlds are regenerated deterministically). */
  listProjects(): Promise<SavedProject[]>;
  saveProject(projectId: string): Promise<SavedProject>;
  openProject(path: string): Promise<ProjectInfo>;
  deleteProject(path: string): Promise<void>;
  /** Compact shareable recipe (config + seed + branch ops). */
  recipe(projectId: string): Promise<string>;
  projectFromRecipe(recipe: string): Promise<ProjectInfo>;

  /**
   * XYZ tile URL template for a MapLibre source. `worldId = "none"` = test pattern. With
   * `detail.on`, deep-zoom elevation-based layers use detail-eroded relief as it becomes ready;
   * `detail.version` (from `detailStatus`) busts the tile cache when more of it is solved.
   */
  tileUrl(worldId: string, layer: LayerId, detail?: TileDetail): string;
  /**
   * Optional: MVT vector-tile URL template (`.pbf`, one source layer named like the kind).
   * Kinds: `rivers` — with `detail.on`, at detail-relief zooms (≥ 6) river lines follow the
   * detail-eroded valleys as patches are solved (properties `order`, `detail`, `river`,
   * `discharge`); elsewhere the coarse network clipped to the tile.
   */
  vectorTileUrl?(worldId: string, kind: "rivers", detail?: TileDetail): string;
  /** Optional: progress of background detail-erosion solving (absent = not supported). */
  detailStatus?(): Promise<DetailStatus>;
  /** Optional: drops queued detail-erosion work. */
  detailClear?(): Promise<void>;
}

/**
 * Raster layer ids understood by the tile renderer: `elevation`, `steps:<m>`, `dem`, `dem-bathy`,
 * `plates`, `crust`, `crust-age`, `temperature:<annual|0-11>`, `precipitation:<..>`,
 * `insolation:<..>`, `biome`, `koppen`, `satellite`, `npp`, `soil`, `aridity`, `ice`,
 * `population`, `regions`, `test`.
 */
export type LayerId = string;

export interface TileDetail {
  on: boolean;
  version: number;
}

/** Background detail-erosion progress (`worldhost::detail::DetailStatus`). */
export interface DetailStatus {
  /** Bumped whenever solved patches become available. */
  version: number;
  /** Patches queued or being solved. */
  pending: number;
  patches: number;
  bytes: number;
  solved: number;
  lastBatchMs: number;
  /** Finest cascade level served (2 = 250 m desktop, 1 = 1 km web). */
  maxLevel: number;
  /** Patches read back from the persistent patch cache (desktop) instead of solved. */
  loaded?: number;
}

export { NativeEngine } from "./native";
export { MockEngine } from "./mock";
export { WasmEngine } from "./wasm";
export { tileQuery } from "./tiles";
