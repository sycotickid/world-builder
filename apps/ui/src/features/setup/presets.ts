import { type ContinentSeed, defaultConfig, type WorldConfig } from "@terraforge/engine-api";

export type DeepPartial<T> = T extends (infer U)[] ? U[] : T extends object ? { [K in keyof T]?: DeepPartial<T[K]> | null } : T;
export type ConfigPatch = DeepPartial<WorldConfig>;

function isObj(v: unknown): v is Record<string, unknown> {
  return typeof v === "object" && v !== null && !Array.isArray(v);
}

/** Deep merge; arrays and nulls replace. */
export function applyPatch<T>(base: T, patch: DeepPartial<T>): T {
  const out = structuredClone(base) as Record<string, unknown>;
  for (const [k, v] of Object.entries(patch as Record<string, unknown>)) {
    if (v === undefined) continue;
    const cur = out[k];
    out[k] = isObj(v) && isObj(cur) ? applyPatch(cur, v as DeepPartial<Record<string, unknown>>) : structuredClone(v);
  }
  return out as T;
}

const WORDS_A = ["amber", "boreal", "cobalt", "dusk", "ember", "frost", "gale", "halcyon", "iron", "jade", "kelp", "lumen", "mire", "nadir", "opal", "pale", "quartz", "rift", "saffron", "tidal", "umber", "vale", "wild", "zephyr"];
const WORDS_B = ["aurora", "basin", "crown", "delta", "atoll", "fjord", "gyre", "horizon", "isle", "karst", "lagoon", "mesa", "nova", "orbit", "plume", "reach", "shelf", "tundra", "veil", "warden"];

export function randomSeed(): string {
  const pick = <T,>(a: T[]) => a[Math.floor(Math.random() * a.length)]!;
  return `${pick(WORDS_A)}-${pick(WORDS_B)}-${Math.floor(Math.random() * 100)}`;
}

function r(min: number, max: number, digits = 2): number {
  const f = 10 ** digits;
  return Math.round((min + Math.random() * (max - min)) * f) / f;
}

export function randomSeeds(n = 3 + Math.floor(Math.random() * 4)): ContinentSeed[] {
  return Array.from({ length: n }, () => ({
    lat: r(-60, 60, 1),
    lon: r(-180, 180, 1),
    size: r(0.4, 1.6),
    cratonAgeMyr: Math.round(r(800, 3500, 0) / 50) * 50,
    drift: Math.random() < 0.5 ? null : { bearingDeg: Math.round(r(0, 360, 0)), cmPerYr: r(1, 7, 1) },
  }));
}

function randomPatch(): ConfigPatch {
  return {
    planet: {
      radiusEarths: r(0.5, 1.6),
      axialTiltDeg: r(0, 40, 1),
      rotationPeriodHours: r(10, 60, 1),
      orbitalEccentricity: r(0, 0.08, 3),
      oceanFraction: r(0.35, 0.9),
      solarConstant: Math.round(r(1150, 1550, 0)),
    },
    atmosphere: { surfacePressureBar: r(0.5, 2.5), co2Ppm: Math.round(r(180, 1500, 0)), ch4Ppb: Math.round(r(300, 2000, 0)) },
    tectonics: { continentalSeeds: randomSeeds(), mantleHeat: r(0.7, 1.4), hotspotCount: Math.round(r(3, 20, 0)) },
    climate: { variability: r(0.2, 0.9) },
  };
}

export interface Preset {
  id: string;
  name: string;
  description: string;
  patch: () => ConfigPatch;
}

export const PRESETS: Preset[] = [
  { id: "earth", name: "Earth-like", description: "Present-day Earth parameters with procedural continents.", patch: () => ({}) },
  {
    id: "supercontinent",
    name: "Supercontinent start",
    description: "Cratons clustered into one landmass that will rift apart.",
    patch: () => ({
      tectonics: {
        continentalSeeds: [
          { lat: 5, lon: 0, size: 1.6, cratonAgeMyr: 3000, drift: { bearingDeg: 270, cmPerYr: 2 } },
          { lat: 30, lon: 25, size: 1.1, cratonAgeMyr: 2600, drift: { bearingDeg: 40, cmPerYr: 3 } },
          { lat: -25, lon: 20, size: 1.0, cratonAgeMyr: 2200, drift: { bearingDeg: 150, cmPerYr: 3 } },
          { lat: -10, lon: -30, size: 0.9, cratonAgeMyr: 1900, drift: { bearingDeg: 230, cmPerYr: 4 } },
        ],
        continentalCrustFraction: 0.38,
      },
      timeline: { durationMyr: 300 },
    }),
  },
  {
    id: "archipelago",
    name: "Archipelago",
    description: "Many small continental fragments and volcanic hotspots in a vast ocean.",
    patch: () => ({
      planet: { oceanFraction: 0.86 },
      tectonics: {
        continentalSeeds: randomSeeds(9).map((s) => ({ ...s, size: r(0.2, 0.5) })),
        oceanicPlateCount: 14,
        continentalCrustFraction: 0.18,
        hotspotCount: 24,
      },
    }),
  },
  {
    id: "arid",
    name: "Arid",
    description: "Little ocean and high CO₂: nearly half of the planet is land, with forest, grassland and icy poles and highlands, but little desert.",
    patch: () => ({
      planet: { oceanFraction: 0.42 },
      atmosphere: { co2Ppm: 700, aerosolOpticalDepth: 0.1 },
      climate: { iceAgeCycles: false, variability: 0.35 },
      hydrology: { lakeEvaporationFactor: 1.8, riverThresholdM3s: 80 },
    }),
  },
  {
    id: "snowball",
    name: "Snowball",
    description: "Dim sun and low greenhouse forcing push the planet toward global glaciation.",
    patch: () => ({
      planet: { solarConstant: 1240, oceanFraction: 0.74 },
      atmosphere: { co2Ppm: 150, ch4Ppb: 300 },
      climate: { iceAgeCycles: true, variability: 0.7 },
    }),
  },
  {
    id: "water",
    name: "Water world",
    description: "Almost all ocean; only island arcs and hotspot volcanoes break the surface.",
    patch: () => ({
      planet: { oceanFraction: 0.95 },
      tectonics: { continentalSeeds: [], continentalCrustFraction: 0.08, hotspotCount: 16 },
    }),
  },
  {
    id: "hothouse",
    name: "Thick-atmosphere hothouse",
    description: "Dense CO₂/CH₄ atmosphere, no ice caps, weak equator-to-pole gradient.",
    patch: () => ({
      atmosphere: { surfacePressureBar: 3.2, co2Ppm: 4000, ch4Ppb: 2500, co2Evolution: "tectonic" },
      climate: { iceAgeCycles: false, variability: 0.3 },
    }),
  },
  { id: "random", name: "Random", description: "Randomises planet, atmosphere and continents.", patch: randomPatch },
];

/** Applies a preset on top of the defaults, keeping the seed and quality. */
export function presetConfig(p: Preset, current: WorldConfig): WorldConfig {
  const c = applyPatch(defaultConfig(), p.patch());
  c.seed = p.id === "random" ? randomSeed() : current.seed;
  c.quality = current.quality;
  return c;
}
