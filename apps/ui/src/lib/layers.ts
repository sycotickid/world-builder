import type { PopulationDetail, WorldSummary } from "@terraforge/engine-api";
import type { VectorToggle } from "../store/types";

export interface LayerDef {
  /** Family id; full LayerId comes from {@link resolveLayer}. */
  id: string;
  name: string;
  /** Takes a month suffix (`annual` or 0–11). */
  monthly?: boolean;
  /** Takes a step size suffix in metres. */
  stepped?: boolean;
  /** Phase F stage that must be present; null = available on history frames too. */
  stage: string | null;
  /** Lowest population detail tier that produces the data (default: any). */
  minDetail?: PopulationDetail;
  tip: string;
}

export interface LayerGroup {
  name: string;
  layers: LayerDef[];
}

/** Raster layers grouped as in SPEC §7.2. */
export const LAYER_GROUPS: LayerGroup[] = [
  {
    name: "Terrain",
    layers: [
      { id: "elevation", name: "Hypsometric tint", stage: null, tip: "Elevation and bathymetry coloured by height." },
      { id: "steps", name: "Elevation steps", stepped: true, stage: null, tip: "Elevation quantised into bands of the chosen step." },
    ],
  },
  {
    name: "Geology",
    layers: [
      { id: "plates", name: "Plates", stage: null, tip: "Tectonic plate membership; dark seams are boundaries." },
      { id: "crust", name: "Crust type", stage: null, tip: "Continental versus oceanic crust." },
      { id: "crust-age", name: "Crust age", stage: null, tip: "Age of the crust since formation (Myr)." },
    ],
  },
  {
    name: "Climate",
    layers: [
      { id: "temperature", name: "Temperature", monthly: true, stage: "climate", tip: "Near-surface air temperature (°C)." },
      { id: "precipitation", name: "Precipitation", monthly: true, stage: "climate", tip: "Precipitation (mm per month)." },
      { id: "insolation", name: "Insolation", monthly: true, stage: "climate", tip: "Top-of-atmosphere sunlight (W/m²)." },
      { id: "koppen", name: "Köppen", stage: "biomes", tip: "Köppen–Geiger climate classification." },
      { id: "aridity", name: "Aridity", stage: "biomes", tip: "Aridity index (precipitation / potential evapotranspiration)." },
      { id: "ice", name: "Snow & ice", stage: "climate", tip: "Permanent ice and seasonal snow cover." },
    ],
  },
  {
    name: "Life",
    layers: [
      { id: "biome", name: "Biomes", stage: "biomes", tip: "Whittaker-style biome classes." },
      { id: "satellite", name: "Satellite blend", stage: "biomes", tip: "Natural-colour blend of biome, snow and terrain." },
      { id: "npp", name: "NPP", stage: "biomes", tip: "Net primary productivity (gC/m²/yr)." },
      { id: "soil", name: "Soils", stage: "biomes", tip: "Soil order." },
    ],
  },
  {
    name: "People",
    layers: [
      { id: "population", name: "Population density", stage: "population", tip: "People per km²." },
      { id: "regions", name: "Regions", stage: "population", minDetail: "high", tip: "Political or cultural regions (High population detail or above)." },
    ],
  },
  {
    name: "Debug",
    layers: [
      { id: "dem", name: "DEM (land, Terrarium)", stage: null, tip: "Raw terrain-RGB tile used for 3D terrain." },
      { id: "dem-bathy", name: "DEM (with bathymetry)", stage: null, tip: "Raw terrain-RGB tile used for hillshade." },
      { id: "test", name: "Test pattern", stage: null, tip: "Tile grid with z/x/y; verifies the tile pipeline." },
    ],
  },
];

export const ALL_LAYERS: LayerDef[] = LAYER_GROUPS.flatMap((g) => g.layers);

export function layerDef(id: string): LayerDef | undefined {
  return ALL_LAYERS.find((l) => l.id === id);
}

/** Family + month (0 = annual, 1–12) + step → LayerId string understood by the tile renderer. */
export function resolveLayer(family: string, month: number, stepM: number): string {
  const def = layerDef(family);
  if (def?.monthly) return `${family}:${month === 0 ? "annual" : month - 1}`;
  if (def?.stepped) return `${family}:${stepM}`;
  return family;
}

const DETAIL_RANK: Record<PopulationDetail, number> = { off: 0, low: 1, medium: 2, high: 3, extreme: 4 };

/** Whether `world` has the stage (and population tier) a layer or vector overlay needs. */
export function layerAvailable(def: { stage: string | null; minDetail?: PopulationDetail }, world: WorldSummary | null): boolean {
  if (!world || def.stage === null) return true;
  if (!world.stages.includes(def.stage)) return false;
  // Older hosts omit the tier: assume available.
  if (def.minDetail && world.populationDetail) return DETAIL_RANK[world.populationDetail] >= DETAIL_RANK[def.minDetail];
  return true;
}

export const MONTHS = ["Annual", "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];

export interface VectorDef {
  id: VectorToggle;
  name: string;
  stage: string | null;
  minDetail?: PopulationDetail;
  tip: string;
}

export const VECTOR_DEFS: VectorDef[] = [
  { id: "coastline", name: "Coastline", stage: null, tip: "Sea-level contour." },
  { id: "contours", name: "Contours", stage: null, tip: "Elevation contours at the chosen interval." },
  { id: "plates", name: "Plate boundaries", stage: null, tip: "Convergent, divergent and transform boundaries." },
  { id: "rivers", name: "Rivers", stage: "hydrology", tip: "River network; width by Strahler order." },
  { id: "lakes", name: "Lakes", stage: "hydrology", tip: "Lakes, including salt and endorheic lakes." },
  { id: "jets", name: "Jet streams", stage: "climate", tip: "Jet stream axes for the selected month." },
  { id: "settlements", name: "Settlements", stage: "population", tip: "Settlements sized by tier." },
  { id: "routes", name: "Routes", stage: "population", tip: "Trade routes and roads." },
  { id: "regions", name: "Regions", stage: "population", minDetail: "high", tip: "Region outlines (High population detail or above)." },
  { id: "migrations", name: "Migrations", stage: "population", minDetail: "extreme", tip: "Migration paths (Extreme detail)." },
  { id: "graticule", name: "Graticule", stage: null, tip: "15° latitude/longitude grid." },
  { id: "labels", name: "Auto labels", stage: "hydrology", tip: "Generated names for continents, oceans, ranges, rivers and cities." },
];

/** VectorKind string for a toggle. */
export function vectorKind(id: VectorToggle, opts: { contourStep: number; month: number }): string {
  if (id === "contours") return `contours:${opts.contourStep}`;
  if (id === "jets") return `jets:${opts.month === 0 ? "annual" : opts.month - 1}`;
  return id;
}
