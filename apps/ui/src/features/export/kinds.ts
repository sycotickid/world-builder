import type { ExportKind, ProjectionId } from "@terraforge/engine-api";

export type ExportOpt = "layer" | "projection" | "resolution" | "crop" | "heightmap" | "step" | "vectors" | "title" | "hillshade" | "history" | "range";

export interface KindMeta {
  label: string;
  group: string;
  /** File extension, or null for a directory output. */
  ext: string | null;
  opts: ExportOpt[];
  /** Layers offered when `layer` is an option. */
  layers?: string[];
  note?: string;
}

const MAP_OPTS: ExportOpt[] = ["projection", "resolution", "crop"];
const COLOR_LAYERS = ["satellite", "biome", "elevation", "koppen", "temperature:annual", "precipitation:annual", "population", "regions", "plates"];

export const KINDS: Record<ExportKind, KindMeta> = {
  heightmapPng16: { label: "Heightmap · 16-bit PNG", group: "Heightmap", ext: "png", opts: [...MAP_OPTS, "heightmap"] },
  heightmapR16: { label: "Heightmap · R16 RAW", group: "Heightmap", ext: "r16", opts: [...MAP_OPTS, "heightmap"], note: "Little-endian unsigned 16-bit; use 2ⁿ+1 sizes for Unity/Unreal." },
  heightmapR32: { label: "Heightmap · R32 RAW", group: "Heightmap", ext: "r32", opts: [...MAP_OPTS, "heightmap"] },
  heightmapGeoTiff: { label: "Heightmap · float32 GeoTIFF", group: "Heightmap", ext: "tif", opts: [...MAP_OPTS, "heightmap"] },
  terrainTiles: { label: "Terrain-RGB tiles", group: "Heightmap", ext: null, opts: [], note: "Terrarium-encoded XYZ tile pyramid." },
  colorMap: { label: "Colour map", group: "Maps", ext: "png", opts: ["layer", ...MAP_OPTS, "hillshade"], layers: COLOR_LAYERS },
  stepMapPng: { label: "Elevation step map · PNG", group: "Maps", ext: "png", opts: [...MAP_OPTS, "step"] },
  stepMapSvg: { label: "Elevation step map · SVG", group: "Maps", ext: "svg", opts: [...MAP_OPTS, "step"] },
  normalMap: { label: "Normal map", group: "Maps", ext: "png", opts: MAP_OPTS },
  splatMaps: { label: "Splat / mask maps", group: "Maps", ext: null, opts: MAP_OPTS, note: "RGBA sets: biome weights, water, snow, rock." },
  cubeMap: { label: "Cube map (6 faces)", group: "Maps", ext: null, opts: ["layer", "resolution"], layers: COLOR_LAYERS },
  poster: { label: "Poster", group: "Maps", ext: "png", opts: ["layer", ...MAP_OPTS, "vectors", "title", "hillshade"], layers: COLOR_LAYERS },
  vectorGeoJson: { label: "Vectors · GeoJSON", group: "Vectors & data", ext: "geojson", opts: ["vectors", "crop"] },
  vectorSvg: { label: "Vectors · SVG", group: "Vectors & data", ext: "svg", opts: ["vectors", ...MAP_OPTS] },
  dataCsv: {
    label: "Data fields · CSV",
    group: "Vectors & data",
    ext: "csv",
    opts: ["layer"],
    layers: ["elevation", "temperature:annual", "precipitation:annual", "biome", "koppen", "npp", "soil", "aridity", "population", "plates", "crust-age"],
  },
  historyFrame: { label: "History frame", group: "History", ext: "png", opts: ["layer", ...MAP_OPTS, "history"], layers: ["plates", "crust-age", "elevation"] },
  historyAnimation: { label: "History animation (PNG sequence)", group: "History", ext: null, opts: ["layer", "projection", "resolution", "history", "range"], layers: ["plates", "crust-age", "elevation"] },
  chronicle: { label: "Chronicle (Markdown)", group: "World", ext: "md", opts: [] },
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

export function isCentered(p: ProjectionId): boolean {
  return p === "orthographic" || p === "azimuthalEquidistant";
}

export function canCrop(p: ProjectionId): boolean {
  return p === "equirectangular" || p === "mercator";
}
