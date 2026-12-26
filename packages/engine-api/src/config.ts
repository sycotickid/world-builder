/** TypeScript mirror of `worldcore::config::WorldConfig` (SPEC §5). Keep in sync. */

export type Quality = "draft" | "standard" | "high" | "ultra";
export type PopulationDetail = "off" | "low" | "medium" | "high" | "extreme";

export interface PlanetConfig {
  radiusEarths: number;
  densityGcm3: number;
  gravityOverride: number | null;
  axialTiltDeg: number;
  rotationPeriodHours: number;
  orbitalEccentricity: number;
  perihelionLongitudeDeg: number;
  solarConstant: number;
  oceanFraction: number;
}

export interface AtmosphereConfig {
  surfacePressureBar: number;
  co2Ppm: number;
  ch4Ppb: number;
  o2Fraction: number;
  aerosolOpticalDepth: number;
  co2Evolution: "fixed" | "tectonic";
}

export interface Drift {
  bearingDeg: number;
  cmPerYr: number;
}

export interface ContinentSeed {
  lat: number;
  lon: number;
  size: number;
  cratonAgeMyr: number;
  drift: Drift | null;
}

export interface TectonicsConfig {
  continentalSeeds: ContinentSeed[];
  oceanicPlateCount: number | null;
  continentalCrustFraction: number;
  mantleHeat: number;
  hotspotCount: number;
  quick: boolean;
  /** Planet age (Gyr) at the end of the timeline; used by `secularCooling`. */
  planetAgeGyr: number;
  /** Mantle cooling over the run: off | sluggish (Korenaga) | conventional. */
  secularCooling: "off" | "sluggish" | "conventional";
}

export interface TimelineConfig {
  durationMyr: number;
  stepMyr: number;
  frameIntervalMyr: number;
  checkpointIntervalMyr: number;
}

export interface ClimateConfig {
  iceAgeCycles: boolean;
  variability: number;
}

export interface HydrologyConfig {
  erosionStrength: number;
  riverThresholdM3s: number;
  lakeEvaporationFactor: number;
}

export interface LandformsConfig {
  /** Most landforms labelled on the map (10–150; the engine clamps). All notable features are still recorded. */
  maxLabelled: number;
  /** Optional per-kind limit on detected features; null = unlimited (default). 4 = classic caps. */
  perKindCap: number | null;
}

/** Allowed range of `LandformsConfig.maxLabelled`. */
export const LANDFORMS_MAX_LABELLED_RANGE = { min: 10, max: 150, default: 30 } as const;

export interface Spawn {
  lat: number;
  lon: number;
  startKyrBp: number;
  initialSize: number;
}

export interface PopulationConfig {
  detail: PopulationDetail;
  /**
   * Depth of the chronicle (history), independent of `detail`. Omitted = same as `detail`
   * (Low when the population tier is Low). Above `detail` it adds settlement/region/band
   * bookkeeping without changing the density simulation.
   */
  chronicleDetail?: Exclude<PopulationDetail, "off">;
  eras: boolean;
  spawns: Spawn[];
  simYears: number;
  techMobility: number;
}

export interface WorldConfig {
  engineVersion: string;
  seed: string;
  quality: Quality;
  planet: PlanetConfig;
  atmosphere: AtmosphereConfig;
  tectonics: TectonicsConfig;
  timeline: TimelineConfig;
  climate: ClimateConfig;
  hydrology: HydrologyConfig;
  landforms: LandformsConfig;
  population: PopulationConfig;
}

export function defaultConfig(): WorldConfig {
  return {
    engineVersion: "0.16.17-extremes",
    seed: "terraforge",
    quality: "standard",
    planet: {
      radiusEarths: 1,
      densityGcm3: 5.51,
      gravityOverride: null,
      axialTiltDeg: 23.4,
      rotationPeriodHours: 24,
      orbitalEccentricity: 0.0167,
      perihelionLongitudeDeg: 283,
      solarConstant: 1361,
      oceanFraction: 0.71,
    },
    atmosphere: {
      surfacePressureBar: 1,
      co2Ppm: 280,
      ch4Ppb: 700,
      o2Fraction: 0.21,
      aerosolOpticalDepth: 0.1,
      co2Evolution: "fixed",
    },
    tectonics: {
      continentalSeeds: [],
      oceanicPlateCount: null,
      continentalCrustFraction: 0.35,
      mantleHeat: 1,
      hotspotCount: 8,
      quick: false,
      planetAgeGyr: 4.5,
      secularCooling: "off",
    },
    timeline: { durationMyr: 400, stepMyr: 2, frameIntervalMyr: 5, checkpointIntervalMyr: 25 },
    climate: { iceAgeCycles: true, variability: 0.5 },
    hydrology: { erosionStrength: 1, riverThresholdM3s: 50, lakeEvaporationFactor: 1 },
    landforms: { maxLabelled: 30, perKindCap: null },
    population: { detail: "medium", eras: true, spawns: [], simYears: 20000, techMobility: 0.5 },
  };
}
