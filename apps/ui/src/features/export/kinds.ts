import { type ExportKind, type ProjectionId, projectionSupportsCrop } from "@terraforge/engine-api";

export type ExportOpt = "layer" | "projection" | "resolution" | "crop" | "heightmap" | "step" | "vectors" | "title" | "hillshade" | "history" | "range" | "detail";

export interface KindMeta {
  label: string;
  group: string;
  /** File extension, or null for a directory output. */
  ext: string | null;
  opts: ExportOpt[];
  /** Layers offered when `layer` is an option. */
  layers?: string[];
  /** Layer selected when switching to this kind (default: the first of `layers`). */
  defaultLayer?: string;
  note?: string;
}

const MAP_OPTS: ExportOpt[] = ["projection", "resolution", "crop"];
const COLOR_LAYERS = ["satellite", "biome", "elevation", "koppen", "temperature:annual", "precipitation:annual", "population", "regions", "plates"];

export const KINDS: Record<ExportKind, KindMeta> = {
  heightmapPng16: { label: "Heightmap · 16-bit PNG", group: "Heightmap", ext: "png", opts: [...MAP_OPTS, "heightmap", "detail"] },
  heightmapR16: { label: "Heightmap · R16 RAW", group: "Heightmap", ext: "r16", opts: [...MAP_OPTS, "heightmap", "detail"], note: "Little-endian unsigned 16-bit; use 2ⁿ+1 sizes for Unity/Unreal." },
  heightmapR32: { label: "Heightmap · R32 RAW", group: "Heightmap", ext: "r32", opts: [...MAP_OPTS, "heightmap", "detail"] },
  heightmapGeoTiff: { label: "Heightmap · float32 GeoTIFF", group: "Heightmap", ext: "tif", opts: [...MAP_OPTS, "heightmap", "detail"] },
  terrainTiles: { label: "Terrain-RGB tiles", group: "Heightmap", ext: null, opts: [], note: "Terrarium-encoded XYZ tile pyramid." },
  colorMap: { label: "Colour map", group: "Maps", ext: "png", opts: ["layer", ...MAP_OPTS, "hillshade", "detail"], layers: COLOR_LAYERS },
  stepMapPng: { label: "Elevation step map · PNG", group: "Maps", ext: "png", opts: [...MAP_OPTS, "step"] },
  stepMapSvg: { label: "Elevation step map · SVG", group: "Maps", ext: "svg", opts: [...MAP_OPTS, "step"] },
  normalMap: { label: "Normal map", group: "Maps", ext: "png", opts: [...MAP_OPTS, "detail"] },
  splatMaps: { label: "Splat / mask maps", group: "Maps", ext: null, opts: MAP_OPTS, note: "RGBA sets: biome weights, water, snow, rock." },
  cubeMap: { label: "Cube map (6 faces)", group: "Maps", ext: null, opts: ["layer", "resolution"], layers: COLOR_LAYERS },
  poster: { label: "Poster (SVG)", group: "Maps", ext: "svg", opts: ["layer", ...MAP_OPTS, "vectors", "title", "hillshade"], layers: COLOR_LAYERS, defaultLayer: "satellite" },
  vectorGeoJson: { label: "Vectors · GeoJSON", group: "Vectors & data", ext: "geojson", opts: ["vectors", "crop"] },
  vectorSvg: { label: "Vectors · SVG", group: "Vectors & data", ext: "svg", opts: ["vectors", ...MAP_OPTS] },
  dataCsv: {
    label: "Data fields · CSV",
    group: "Vectors & data",
    ext: "csv",
    defaultLayer: "elevation",
    opts: ["layer"],
    layers: ["elevation", "temperature:annual", "precipitation:annual", "biome", "koppen", "npp", "soil", "aridity", "population", "plates", "crust-age"],
  },
  historyFrame: { label: "History frame", group: "History", ext: "png", opts: ["layer", ...MAP_OPTS, "history"], layers: ["plates", "crust-age", "elevation"] },
  historyAnimation: { label: "History animation (PNG sequence)", group: "History", ext: null, opts: ["layer", "projection", "resolution", "history", "range"], layers: ["plates", "crust-age", "elevation"] },
  chronicle: { label: "Chronicle · Markdown", group: "History", ext: "md", opts: [] },
  chronicleJson: { label: "Chronicle · JSON", group: "History", ext: "json", opts: [], note: "The structured chronicle with your renames and notes." },
  chronicleBook: { label: "History book · PDF", group: "History", ext: "pdf", opts: [], note: "Printable A4 book: geological backdrop, the ages with era maps, chapters by civilization/region, index of places." },
  worldFile: { label: "World file (.world)", group: "World", ext: "world", opts: [] },
};

export const KIND_GROUPS = ["Heightmap", "Maps", "Vectors & data", "History", "World"];

export const PROJECTIONS: [ProjectionId, string][] = [
  ["equirectangular", "Equirectangular"],
  ["mercator", "Mercator"],
  ["robinson", "Robinson"],
  ["mollweide", "Mollweide"],
  ["orthographic", "Orthographic"],
  ["azimuthalEquidistant", "Azimuthal equidistant"],
  ["cubeFaces", "Cube faces"],
];

export const RESOLUTIONS: { label: string; w: number; h: number }[] = [
  { label: "1024 × 512", w: 1024, h: 512 },
  { label: "2048 × 1024", w: 2048, h: 1024 },
  { label: "4096 × 2048", w: 4096, h: 2048 },
  { label: "8192 × 4096", w: 8192, h: 4096 },
  { label: "16384 × 8192", w: 16384, h: 8192 },
  { label: "32768 × 16384", w: 32768, h: 16384 },
  { label: "513² (2⁹+1)", w: 513, h: 513 },
  { label: "1025² (2¹⁰+1)", w: 1025, h: 1025 },
  { label: "2049² (2¹¹+1)", w: 2049, h: 2049 },
  { label: "4097² (2¹²+1)", w: 4097, h: 4097 },
  { label: "8193² (2¹³+1)", w: 8193, h: 8193 },
  { label: "1024²", w: 1024, h: 1024 },
  { label: "2048²", w: 2048, h: 2048 },
  { label: "4096²", w: 4096, h: 4096 },
];

export const EXPORT_VECTORS = ["coastline", "rivers", "lakes", "contours:500", "plates", "settlements", "routes", "regions", "labels", "graticule"];

/** Default draft values applied when switching to `kind` (options from a previous kind don't leak). */
export function kindDefaults(kind: ExportKind): { layer?: string } {
  const m = KINDS[kind];
  return { layer: m.defaultLayer ?? m.layers?.[0] };
}

export function isCentered(p: ProjectionId): boolean {
  return p === "orthographic" || p === "azimuthalEquidistant";
}

/**
 * Whether the draft's crop is used. Kinds without a projection option crop by lat/lon whatever the
 * draft projection; the others only in projections that support cropping.
 */
/** Layers drawn from elevation, so they change with detail erosion (`Layer::uses_elevation` in worldcore). */
export const ELEVATION_LAYER = /^(elevation|steps|dem|dem-bathy|satellite)(:|$)/;

/** Whether the export's file contains relief (and so detail erosion): heightmaps, normal maps, and colour maps of an elevation layer or with hillshade. */
export function exportUsesRelief(d: { kind: ExportKind; layer?: string; hillshade?: boolean }): boolean {
  if (!KINDS[d.kind].opts.includes("detail")) return false;
  if (d.kind !== "colorMap") return true;
  return !!d.hillshade || ELEVATION_LAYER.test(d.layer ?? "satellite");
}

export function cropApplies(d: { kind: ExportKind; projection: ProjectionId }): boolean {
  const opts = KINDS[d.kind].opts;
  return opts.includes("crop") && (!opts.includes("projection") || projectionSupportsCrop(d.projection));
}

export function projectionLabel(p: ProjectionId): string {
  return PROJECTIONS.find(([id]) => id === p)?.[1] ?? p;
}

/** Pixels coarser than this (km) ignore detail erosion (`worldcore::detail_view::MAX_PIXEL_KM`). */
export const DETAIL_MAX_PIXEL_KM = 2.6;

/** Rough ground size (km) of one export pixel at the raster centre. */
export function exportPixelKm(d: { projection: ProjectionId; width: number; crop?: [number, number, number, number]; radiusDeg?: number }, radiusKm: number): number {
  const kmPerDeg = (Math.PI * radiusKm) / 180;
  if (d.crop && projectionSupportsCrop(d.projection)) {
    const [w, s, e, n] = d.crop;
    const span = (e < w ? e + 360 : e) - w;
    return (span * kmPerDeg * Math.cos((((s + n) / 2) * Math.PI) / 180)) / Math.max(1, d.width);
  }
  if (d.projection === "azimuthalEquidistant") return (2 * (d.radiusDeg ?? 30) * kmPerDeg) / Math.max(1, d.width);
  if (d.projection === "orthographic") return (2 * radiusKm) / Math.max(1, d.width);
  return (2 * Math.PI * radiusKm) / Math.max(1, d.width);
}

/**
 * Detail-erosion hint for an export: whether it applies, the cascade resolution used and a rough
 * upper-bound time (whole raster area treated as rugged or high land; measured on a 24-thread desktop,
 * expect 2–3× on 8 cores and much more on the web), less the share that high-detail areas have
 * already solved.
 */
export function detailEstimate(
  d: { projection: ProjectionId; width: number; height: number; crop?: [number, number, number, number]; radiusDeg?: number },
  web: boolean,
  radiusKm: number,
  solvedShare = 0,
): { ok: boolean; text: string } {
  const px = exportPixelKm(d, radiusKm);
  if (px > DETAIL_MAX_PIXEL_KM) return { ok: false, text: `${px.toFixed(1)} km/px is too coarse: crop to a region or raise the resolution to ≤ 2 km/px.` };
  let level = px > 0.9 ? 0 : px > 0.35 ? 1 : 2;
  if (web) level = Math.min(level, 1);
  const res = ["4 km", "1 km", "250 m"][level]!;
  const secPerMkm2 = [6, 12, 140][level]! * (web ? 4 : 1);
  const areaMkm2 = (d.width * px * d.height * px) / 1e6;
  const s = areaMkm2 * secPerMkm2 * (1 - solvedShare);
  const fmt = (t: number) => (t < 90 ? `${Math.max(1, Math.round(t))} s` : `${Math.round(t / 60)} min`);
  const time = solvedShare >= 0.995 ? "already solved by the high-detail area" : `up to ~${fmt(s)}–${fmt(3 * s)}`;
  const fine = px <= REGION_MAX_PIXEL_KM;
  const finer = fine ? " Inside generated high-detail areas: 62.5 m." : "";
  return { ok: true, text: `${px.toFixed(2)} km/px → ${res} erosion${fine ? " outside high-detail areas" : ""}; ${time} (only rugged and high land is eroded).${finer}` };
}

/** Export pixels at or below this size (km) use the 62.5 m level inside high-detail areas. */
export const REGION_MAX_PIXEL_KM = 0.0875;
