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

/**
 * The engine version a saved project was made with, compared with the running engine. Project files
 * hold settings and history steps, not terrain, so another version may rebuild a different world.
 */
export interface VersionCheck {
  /** Shortened for display; null when the file names no version. */
  fileVersion: string | null;
  engineVersion: string;
  /** `unknown`: no version, or one that has no order against this engine's. */
  relation: "same" | "older" | "newer" | "unknown";
  /** Worlds whose chronicle renames and notes fit no world rebuilt from the file. They stay in it, unseen. */
  unmatchedChronicles: number;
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
  kind: "supercontinent" | "dispersal" | "snowball" | "rift" | "collision" | "reorganisation" | "subduction" | "lip";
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

/**
 * Chronicle document (SPEC §6.10.1). Text fields hold tokens `[[key]]` / `[[key@era]]`
 * that resolve through {@link ChronicleEdits} renames, then `names` / `forms`.
 * Keys: `s:<settlement>`, `r:<region>`, `c:<civilization/culture>`, `m:<migration>`,
 * `era:<i>`, `ev:<i>`, `l:<land>`, `bd:<i>`.
 */
export interface ChronicleDoc {
  detail: Exclude<PopulationDetail, "off">;
  title: string;
  historian: string;
  worldName: string;
  startKyrBp: number;
  population: number;
  preface: string[];
  backdrop: {
    paragraphs: string[];
    events: ChronicleBackdropEvent[];
    /** The events as prose, one short section per group. */
    groups: { title: string; text: string; events: string[] }[];
  };
  eras: ChronicleEra[];
  events: ChronicleEvent[];
  parts: ChroniclePart[];
  places: ChroniclePlace[];
  migrations: ChronicleMigration[];
  names: Record<string, string>;
  /** Era name forms (language drift, Extreme): key → name per era. */
  forms: Record<string, string[]>;
}
export interface ChronicleBackdropEvent {
  key: string;
  /** Plate-history frame time (Myr since the start) — jump target on the timeline. */
  timeMyr: number;
  agoMyr: number;
  kind: string;
  text: string;
  lat: number | null;
  lon: number | null;
}
export interface ChronicleEra {
  key: string;
  index: number;
  kind: string;
  startKyrBp: number;
  endKyrBp: number;
  /** Time of the era snapshot (the era's end). */
  snapshotKyrBp: number;
  seaLevelM: number;
  iceKm2: number;
  populationStart: number;
  populationEnd: number;
  paragraphs: string[];
  /** Lesser events told in a few sentences (token text). */
  summary: string[];
  /** Keys of notable events (the full log is `events`). */
  notable: string[];
  events: string[];
  migrations: string[];
}
export interface ChronicleEvent {
  key: string;
  kyrBp: number;
  kind: string;
  text: string;
  lat: number | null;
  lon: number | null;
  era: number;
  region: number | null;
  refs: string[];
  causes: string[];
  /** Causes as a phrase ("in the wake of the great drought"). */
  after: string | null;
  migration: string | null;
}
export interface ChroniclePart {
  /** `c:<id>` (a civilization, High+) or `lands`. */
  key: string;
  title: string;
  intro: string[];
  chapters: ChronicleChapter[];
}
export interface ChronicleChapter {
  key: string;
  title: string;
  intro: string[];
  /** [lat0, lon0, lat1, lon1]; lon1 may exceed 180 across the antimeridian. */
  bbox: [number, number, number, number];
  sections: {
    era: number;
    population: number;
    paragraphs: string[];
    summary: string[];
    notable: string[];
    events: string[];
  }[];
  places: string[];
}
export interface ChroniclePlace {
  key: string;
  kind: string;
  lat: number;
  lon: number;
  foundedKyrBp: number;
  abandonedKyrBp: number | null;
  population: number;
  region: string | null;
  colonyOf: string | null;
  chapter: string | null;
}
export interface ChronicleMigration {
  key: string;
  culture: string | null;
  startKyrBp: number;
  endKyrBp: number;
  /** [lat, lon, kyrBp] */
  path: [number, number, number][];
  distanceKm: number;
  seaCrossing: boolean;
  eras: [number, number];
}
/** A user's replacement naming for a civilization. */
export interface CivilizationEdit {
  /** Place names to use (largest settlements first); more are generated in their style. */
  names?: string[];
  /** Built-in naming style to regenerate names with (when no names are given). */
  style?: number | null;
  /** Merge into another civilization (root culture id). */
  mergeInto?: number | null;
}
/** User edits to a chronicle; stored in the project file, never change simulation output. */
export interface ChronicleEdits {
  renames: Record<string, string>;
  /** Notes per key; for a civilization (`c:<id>`) its description, quoted in the history. */
  notes: Record<string, string>;
  civilizations?: Record<string, CivilizationEdit>;
  /** Read-only: names regenerated from civilization edits (renames take precedence). */
  derived?: Record<string, string>;
}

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
  | "chronicleJson"
  | "chronicleBook"
  | "worldFile";

export type ProjectionId =
  | "equirectangular"
  | "mercator"
  | "robinson"
  | "mollweide"
  | "orthographic"
  | "azimuthalEquidistant"
  | "cubeFaces";

/**
 * Projections that offer a lat/lon crop. The host drops `crop` for every other projection and the
 * engine rejects crop bounds that a projection can't show; keep in step with
 * `worldexport::request::ProjectionDef::supports_crop` (a worldhost test compares the two).
 */
export const CROPPABLE_PROJECTIONS: readonly ProjectionId[] = ["equirectangular", "mercator"];

export function projectionSupportsCrop(projection: ProjectionId): boolean {
  return CROPPABLE_PROJECTIONS.includes(projection);
}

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
  /** [west, south, east, north] degrees; only for projections in `CROPPABLE_PROJECTIONS`. */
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
  /** What a detail-erosion raster really contains (absent without detail erosion). */
  detail?: ExportDetail;
}

/**
 * Detail resolutions in an exported raster, counted over every pixel by detail-erosion weight (as
 * `DetailRegionPlan.benefit`): `km` is the coarsest level with any weight (null when none has),
 * `levels` each level's summed weight as a share of the pixels (finest first), then `km: null` for
 * the rest, which detail erosion leaves plain (low relief, low land or water).
 */
export interface ExportDetail {
  km: number | null;
  levels: { km: number | null; share: number }[];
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
  /** Summary of an already-registered (e.g. finished) world, so the UI can reopen worlds listed in `BranchInfo.worlds`. */
  worldSummary(worldId: string): Promise<WorldSummary>;
  /**
   * Optional: releases a world's memory. History frames and plate previews are dropped (their id
   * stops working); finished worlds are unloaded but stay listed in `BranchInfo.worlds` as
   * `pending` and are rebuilt (identically) by `finishWorld(project, branch, time, null)`.
   * The engine also unloads least-recently-used finished worlds by itself (same rebuild path).
   */
  releaseWorld?(worldId: string): Promise<void>;
  /** Optional: closes a project, freeing its history, worlds and caches (ids stop working). */
  closeProject?(projectId: string): Promise<void>;

  inspect(worldId: string, lat: number, lon: number): Promise<CellInfo>;
  vectors(worldId: string, kind: VectorKind): Promise<GeoJSON.FeatureCollection>;
  sun(worldId: string, dayOfYear: number, hourUtc: number, centerLat: number, centerLon: number): Promise<SunState>;
  /** Era list / chronicle (population eras), Markdown. Not used by the UI (which renders `chronicleDoc`); kept as API surface for scripts. */
  chronicle(worldId: string): Promise<string>;
  /** Structured chronicle document (throws when the world has no population history). */
  chronicleDoc(worldId: string): Promise<ChronicleDoc>;
  getChronicleEdits(worldId: string): Promise<ChronicleEdits>;
  /** Saved with the project (renames re-label map vectors, inspector and exports). */
  saveChronicleEdits(worldId: string, edits: ChronicleEdits): Promise<void>;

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
  /**
   * Opens a saved project. The file is validated first (malformed files are rejected); its main
   * branch is then replayed, reporting `replay` progress (cancellable via `cancel(jobId)`).
   */
  openProject(path: string, onProgress?: (e: ProgressEvent) => void): Promise<ProjectInfo>;
  /** Compares a saved project's engine version with this engine's. Opens and changes nothing. */
  projectVersion(path: string): Promise<VersionCheck>;
  /** {@link projectVersion} for a recipe string. */
  recipeVersion(recipe: string): Promise<VersionCheck>;
  /** Optional: downloads a library project as a file (hosts whose library is not a folder). */
  downloadProject?(path: string): Promise<void>;
  deleteProject(path: string): Promise<void>;
  /** Compact shareable recipe (config + seed + branch ops). */
  recipe(projectId: string): Promise<string>;
  projectFromRecipe(recipe: string, onProgress?: (e: ProgressEvent) => void): Promise<ProjectInfo>;

  /**
   * XYZ tile URL template for a MapLibre source. `worldId = "none"` = test pattern. With
   * `detail.on`, deep-zoom elevation-based layers use detail-eroded relief as it becomes ready;
   * `detail.version` (from `detailStatus`) busts the tile cache when more of it is solved.
   */
  tileUrl(worldId: string, layer: LayerId, detail?: TileDetail, grid?: TileGrid): string;
  /**
   * Optional: MVT vector-tile URL template (`.pbf`, one source layer named like the kind).
   * Kinds: `rivers` — with `detail.on`, at detail-relief zooms (≥ 6) river lines follow the
   * detail-eroded valleys as patches are solved (properties `order`, `detail`, `river`,
   * `discharge`); elsewhere the coarse network clipped to the tile.
   */
  vectorTileUrl?(worldId: string, kind: "rivers", detail?: TileDetail, grid?: TileGrid): string;
  /** Optional: progress of background detail-erosion solving (absent = not supported). */
  detailStatus?(): Promise<DetailStatus>;
  /** Optional: drops queued detail-erosion work (high-detail regions keep solving). */
  detailClear?(): Promise<void>;
  /**
   * Optional: what generating a high-detail region over `bounds` (`[west, south, east, north]`
   * degrees) would take: patches to solve, a time estimate, memory, or why it is refused (too
   * large, region memory full). See `docs/design/region-detail.md`.
   */
  detailRegionPlan?(worldId: string, bounds: [number, number, number, number]): Promise<DetailRegionPlan>;
  /**
   * Optional: starts solving an area's terrain at one of the plan's levels (default: the one it
   * suggests). Progress is in `detailStatus().regions`; tiles and detail-erosion exports use it as
   * patches land. Rejects with the plan's refusal reason.
   */
  detailRegionGenerate?(worldId: string, bounds: [number, number, number, number], level?: number): Promise<DetailRegion>;
  /** Optional: pauses (keeping what is solved) or resumes an area. Returns whether that changed anything. */
  detailRegionPause?(regionId: number, paused: boolean): Promise<boolean>;
  /** Optional: cancels (if still solving) and removes a high-detail region. */
  detailRegionRemove?(regionId: number): Promise<boolean>;
  /**
   * Optional: the user is panning or zooming the map. Hosts that solve detail erosion on the
   * thread serving tiles postpone it, so a long patch solve does not start mid-gesture.
   */
  noteInteraction?(): void;
}

/**
 * Raster layer ids understood by the tile renderer: `elevation`, `steps:<m>`, `dem`, `dem-bathy`,
 * `plates`, `crust`, `crust-age`, `temperature:<annual|0-11>`, `precipitation:<..>`,
 * `insolation:<..>`, `biome`, `koppen`, `satellite`, `npp`, `soil`, `aridity`, `ice`,
 * `population`, `regions`, `test`.
 */
export type LayerId = string;

/**
 * Tiles for each projection of the map (`worldcore::tile::TileGrid`; docs/design/2d-maps.md): Web
 * Mercator rows whose ends blend into the globe's pole caps, the same rows without that, or rows
 * linear in latitude with the world, pole to pole, in the middle half of the square pyramid.
 */
export type TileGrid = "globe" | "mercator" | "equirectangular";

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
  /** High-detail regions, oldest first (absent on hosts without regions). */
  regions?: DetailRegion[];
}

/** A high-detail region (`worldhost::detail::RegionStatus`). */
export interface DetailRegion {
  id: number;
  worldId: string;
  /** `[west, south, east, north]` degrees, as requested. */
  bounds: [number, number, number, number];
  /** Finest cascade level (0–3) and resolution (m) solved inside the region. */
  level: number;
  resM: number;
  /**
   * `paused`: stopped by the user or for lack of space (`error`), solved patches kept. `saved`: on
   * disk, for a world that is not open. `outdated`: of another engine version, to be generated again.
   */
  state: "queued" | "solving" | "ready" | "failed" | "paused" | "saved" | "outdated";
  /** Patches to solve over all levels, and how many are done. */
  total: number;
  done: number;
  /** Why solving failed or paused. */
  error?: string;
  /** What an unfinished region waits for, in the user's words. */
  waiting?: string;
  /** What the world of a stored region is recognized by (its seed and time). */
  worldLabel?: string;
  /** Ground size (km) on the region's own world: width along its widest parallel, and height. */
  widthKm: number;
  heightKm: number;
  /** How much of the area's relief detail erosion reshapes: the mean detail-erosion weight, 0–1. */
  benefit: number;
  /** Whether its patches are kept outside the patch cache (on disk; on the web compressed in memory), and the bytes it holds. */
  stored: boolean;
  storedBytes: number;
}

/** One resolution an area can be solved at (`worldhost::detail::AreaOption`). */
export interface DetailAreaOption {
  level: number;
  resM: number;
  /** Patches still to solve per cascade level, and patches already there. */
  patches: number[];
  cached: number;
  estimateSeconds: number;
  /** Bytes it takes in memory or, when `stored`, in the area store. */
  bytes: number;
  stored: boolean;
  /** Why this resolution is not available (absent or null = it is). */
  refused?: string | null;
}

/** What generating a high-detail region would take (`worldhost::detail::RegionPlan`). */
export interface DetailRegionPlan {
  widthKm: number;
  heightKm: number;
  /** The suggested level and its resolution (m); patches, time and bytes below are this level's. */
  level: number;
  resM: number;
  /** Patches still to solve per cascade level (4 km, 1 km, 250 m, 62.5 m). */
  patches: number[];
  /** Patches already held or on disk. */
  cached: number;
  estimateSeconds: number;
  /** Memory the region adds to all regions' patches (every level; patches other regions hold counted once) (bytes). */
  bytes: number;
  /**
   * How much of the area's relief detail erosion reshapes (0–1): the mean detail-erosion weight,
   * which is 1 on high land and on land above 250 m with more than 650 m of local relief, fades
   * to 0 at 50 m and 350 m, and is 0 on water. The export report uses the same measure.
   */
  benefit: number;
  /** Every resolution, coarsest first. */
  options: DetailAreaOption[];
  stored: boolean;
  /** Detail erosion would change nothing here, and the closest land where it would. */
  flat: boolean;
  nearest?: { bounds: [number, number, number, number]; distanceKm: number } | null;
  /** Why the region cannot be generated (absent or null = it can). */
  refused?: string | null;
}

// Engine implementations are separate entry points so each build bundles only what it uses:
// `@terraforge/engine-api/native`, `/wasm`, `/mock`.
export { tileQuery } from "./tiles";
