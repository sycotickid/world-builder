/**
 * Browser-only stand-in for UI development without the Tauri host (`pnpm ui:dev`).
 *
 * Everything is fake but deterministic: a procedural "planet" built from value noise and a few
 * drifting continental blobs. Raster tiles are drawn on an OffscreenCanvas and served through a
 * `mock://` MapLibre protocol; call {@link registerMockProtocol} once at startup.
 */

import type {
  ChronicleDoc,
  ChronicleEdits,
  ChronicleEra,
  Annotations,
  BranchInfo,
  CellInfo,
  EngineAPI,
  EngineInfo,
  ExportRequest,
  ExportResult,
  LayerId,
  TileDetail,
  TileGrid,
  Marker,
  Metrics,
  ProgressEvent,
  ProjectInfo,
  SavedProject,
  StageId,
  SunState,
  Timeline,
  VectorKind,
  VersionCheck,
  WorldConfig,
  WorldSummary,
} from "./index";
import { tileQuery } from "./tiles";

const MOCK_VERSION = "0.1.0-mock";

// ---------------------------------------------------------------------------------------------
// Deterministic noise
// ---------------------------------------------------------------------------------------------

function hash32(n: number): number {
  n = Math.imul(n ^ (n >>> 16), 0x7feb352d);
  n = Math.imul(n ^ (n >>> 15), 0x846ca68b);
  return (n ^ (n >>> 16)) >>> 0;
}

function hashString(s: string): number {
  let h = 2166136261;
  for (let i = 0; i < s.length; i++) h = Math.imul(h ^ s.charCodeAt(i), 16777619);
  return hash32(h);
}

/** Small deterministic PRNG (mulberry32). */
function rng(seed: number): () => number {
  let a = seed >>> 0;
  return () => {
    a = (a + 0x6d2b79f5) >>> 0;
    let t = a;
    t = Math.imul(t ^ (t >>> 15), t | 1);
    t ^= t + Math.imul(t ^ (t >>> 7), t | 61);
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
  };
}

function lattice(ix: number, iy: number, iz: number, seed: number): number {
  return hash32(Math.imul(ix, 73856093) ^ Math.imul(iy, 19349663) ^ Math.imul(iz, 83492791) ^ seed) / 4294967296;
}

function smooth(t: number): number {
  return t * t * (3 - 2 * t);
}

/** Trilinear value noise in [-1, 1]. */
function vnoise(x: number, y: number, z: number, seed: number): number {
  const ix = Math.floor(x);
  const iy = Math.floor(y);
  const iz = Math.floor(z);
  const fx = smooth(x - ix);
  const fy = smooth(y - iy);
  const fz = smooth(z - iz);
  const l = (a: number, b: number, t: number) => a + (b - a) * t;
  const c000 = lattice(ix, iy, iz, seed);
  const c100 = lattice(ix + 1, iy, iz, seed);
  const c010 = lattice(ix, iy + 1, iz, seed);
  const c110 = lattice(ix + 1, iy + 1, iz, seed);
  const c001 = lattice(ix, iy, iz + 1, seed);
  const c101 = lattice(ix + 1, iy, iz + 1, seed);
  const c011 = lattice(ix, iy + 1, iz + 1, seed);
  const c111 = lattice(ix + 1, iy + 1, iz + 1, seed);
  const v = l(l(l(c000, c100, fx), l(c010, c110, fx), fy), l(l(c001, c101, fx), l(c011, c111, fx), fy), fz);
  return v * 2 - 1;
}

function fbm(x: number, y: number, z: number, seed: number, octaves: number): number {
  let sum = 0;
  let amp = 0.5;
  let f = 1;
  for (let o = 0; o < octaves; o++) {
    sum += amp * vnoise(x * f, y * f, z * f, seed + o * 1013);
    amp *= 0.5;
    f *= 2.03;
  }
  return sum;
}

// ---------------------------------------------------------------------------------------------
// Geometry helpers
// ---------------------------------------------------------------------------------------------

type Vec3 = [number, number, number];
const DEG = Math.PI / 180;

function toVec(lat: number, lon: number): Vec3 {
  const la = lat * DEG;
  const lo = lon * DEG;
  return [Math.cos(la) * Math.cos(lo), Math.cos(la) * Math.sin(lo), Math.sin(la)];
}

function toLatLon(v: Vec3): [number, number] {
  const r = Math.hypot(v[0], v[1], v[2]) || 1;
  return [Math.asin(v[2] / r) / DEG, Math.atan2(v[1], v[0]) / DEG];
}

function cross(a: Vec3, b: Vec3): Vec3 {
  return [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]];
}

function dot(a: Vec3, b: Vec3): number {
  return a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
}

function normalize(v: Vec3): Vec3 {
  const r = Math.hypot(v[0], v[1], v[2]) || 1;
  return [v[0] / r, v[1] / r, v[2] / r];
}

/** Rodrigues rotation of `v` around unit `axis` by `angle` radians. */
function rotate(v: Vec3, axis: Vec3, angle: number): Vec3 {
  const c = Math.cos(angle);
  const s = Math.sin(angle);
  const k = cross(axis, v);
  const d = dot(axis, v) * (1 - c);
  return [v[0] * c + k[0] * s + axis[0] * d, v[1] * c + k[1] * s + axis[1] * d, v[2] * c + k[2] * s + axis[2] * d];
}

/** Unit tangent pointing along `bearingDeg` (clockwise from north) at `p`. */
function tangent(p: Vec3, bearingDeg: number): Vec3 {
  const [lat, lon] = toLatLon(p);
  const la = lat * DEG;
  const lo = lon * DEG;
  const north: Vec3 = [-Math.sin(la) * Math.cos(lo), -Math.sin(la) * Math.sin(lo), Math.cos(la)];
  const east: Vec3 = [-Math.sin(lo), Math.cos(lo), 0];
  const b = bearingDeg * DEG;
  return normalize([
    north[0] * Math.cos(b) + east[0] * Math.sin(b),
    north[1] * Math.cos(b) + east[1] * Math.sin(b),
    north[2] * Math.cos(b) + east[2] * Math.sin(b),
  ]);
}

function fibonacciSphere(n: number): Vec3[] {
  const out: Vec3[] = [];
  const g = Math.PI * (3 - Math.sqrt(5));
  for (let i = 0; i < n; i++) {
    const z = 1 - (2 * (i + 0.5)) / n;
    const r = Math.sqrt(1 - z * z);
    out.push([r * Math.cos(g * i), r * Math.sin(g * i), z]);
  }
  return out;
}

function toBase64(text: string): string {
  let bin = "";
  for (const b of new TextEncoder().encode(text)) bin += String.fromCharCode(b);
  return btoa(bin);
}

function fromBase64(b64: string): string {
  return new TextDecoder().decode(Uint8Array.from(atob(b64), (c) => c.charCodeAt(0)));
}

function sleep(ms: number): Promise<void> {
  return new Promise((r) => setTimeout(r, ms));
}

// ---------------------------------------------------------------------------------------------
// Mock world model
// ---------------------------------------------------------------------------------------------

interface Blob {
  center: Vec3;
  radius: number;
  weight: number;
}

interface MockWorld {
  summary: WorldSummary;
  seed: number;
  blobs: Blob[];
  plates: Vec3[];
  continentalPlates: number;
  seaLevel: number;
  tiltDeg: number;
  co2Ppm: number;
  populated: boolean;
  config: WorldConfig;
  vectorCache: Map<string, GeoJSON.FeatureCollection>;
  settlements?: Settlement[];
}

interface Settlement {
  name: string;
  lat: number;
  lon: number;
  tier: number;
  population: number;
}

/** Shared between the engine and the tile protocol (same module, main thread). */
const worlds = new Map<string, MockWorld>();
let worldCounter = 0;

const RADIUS_EARTH_KM = 6371;

function buildWorld(config: WorldConfig, timeMyr: number, stages: string[], branchSalt: number): MockWorld {
  const seed = hashString(config.seed);
  const r = rng(seed);
  const seeds = config.tectonics.continentalSeeds.length
    ? config.tectonics.continentalSeeds
    : Array.from({ length: 4 + Math.floor(r() * 3) }, () => ({
        lat: (r() - 0.5) * 120,
        lon: (r() - 0.5) * 360,
        size: 0.5 + r() * 1.1,
        cratonAgeMyr: 1500 + r() * 2000,
        drift: null,
      }));
  const br = rng(seed ^ hash32(branchSalt + 1));
  const blobs: Blob[] = seeds.map((s, i) => {
    const p0 = toVec(s.lat, s.lon);
    const bearing = s.drift ? s.drift.bearingDeg : r() * 360;
    const speed = s.drift ? s.drift.cmPerYr : 1 + r() * 4;
    const jitter = branchSalt ? (br() - 0.5) * 60 : 0;
    const axis = normalize(cross(p0, tangent(p0, bearing + jitter)));
    const angle = (((speed * 10 * timeMyr) / RADIUS_EARTH_KM) * 0.5 * config.tectonics.mantleHeat) / (1 + i * 0.05);
    return {
      center: normalize(rotate(p0, axis, angle)),
      radius: 0.38 * Math.sqrt(s.size) * (0.6 + config.tectonics.continentalCrustFraction),
      weight: 0.9 + 0.2 * r(),
    };
  });
  const oceanic = config.tectonics.oceanicPlateCount ?? 7;
  const plates = [...blobs.map((b) => b.center), ...Array.from({ length: oceanic }, () => normalize([r() - 0.5, r() - 0.5, r() - 0.5]))];

  const w: MockWorld = {
    summary: {
      id: "",
      cells: { draft: 40962, standard: 163842, high: 655362, ultra: 2621442 }[config.quality],
      radiusKm: RADIUS_EARTH_KM * config.planet.radiusEarths,
      oceanFraction: config.planet.oceanFraction,
      minElevation: -9000,
      maxElevation: 8000,
      millis: 0,
      timeMyr,
      stages,
      ...(stages.includes("population") ? { populationDetail: config.population.detail } : {}),
    },
    seed,
    blobs,
    plates,
    continentalPlates: blobs.length,
    seaLevel: 0,
    tiltDeg: config.planet.axialTiltDeg,
    co2Ppm: config.atmosphere.co2Ppm,
    populated: stages.includes("population"),
    config,
    vectorCache: new Map(),
  };
  // Solve "sea level" so the requested ocean fraction holds.
  const samples = fibonacciSphere(3000)
    .map((v) => rawHeight(w, v))
    .sort((a, b) => a - b);
  w.seaLevel = samples[Math.min(samples.length - 1, Math.floor(config.planet.oceanFraction * samples.length))] ?? 0;
  const id = `mw${++worldCounter}-${(seed % 100000).toString(36)}`;
  w.summary.id = id;
  w.summary.millis = 40 + Math.floor(r() * 200);
  worlds.set(id, w);
  return w;
}

function rawHeight(w: MockWorld, p: Vec3): number {
  let c = 0;
  for (const b of w.blobs) {
    const d = 1 - dot(p, b.center);
    const v = b.weight * Math.exp(-(d * d) / (b.radius * b.radius * b.radius * 0.6));
    if (v > c) c = v;
  }
  const n = fbm(p[0] * 2.2 + 11, p[1] * 2.2, p[2] * 2.2, w.seed, 5);
  return c * 0.9 + n * 0.55;
}

/** Elevation in metres relative to sea level. */
function elevationAt(w: MockWorld, p: Vec3): number {
  const h = rawHeight(w, p) - w.seaLevel;
  if (h > 0) {
    const ridge = 1 - Math.abs(vnoise(p[0] * 9, p[1] * 9, p[2] * 9, w.seed + 77));
    return Math.min(8500, h * 2400 + ridge * ridge * h * 2600);
  }
  return Math.max(-9500, -200 + h * 9000);
}

function plateAt(w: MockWorld, p: Vec3): { id: number; second: number; margin: number } {
  const warp = vnoise(p[0] * 4, p[1] * 4, p[2] * 4, w.seed + 5) * 0.12;
  let best = 0;
  let bestD = Infinity;
  let second = 0;
  let secondD = Infinity;
  w.plates.forEach((c, i) => {
    const d = 1 - dot(p, c) + warp * ((i % 3) - 1);
    if (d < bestD) {
      second = best;
      secondD = bestD;
      best = i;
      bestD = d;
    } else if (d < secondD) {
      second = i;
      secondD = d;
    }
  });
  return { id: best, second, margin: secondD - bestD };
}

function seasonal(month: number): number {
  return Math.cos((2 * Math.PI * (month - 6)) / 12);
}

function temperatureAt(w: MockWorld, lat: number, elev: number, month: number | "annual"): number {
  const s = Math.sin(lat * DEG);
  const base = 28 - 46 * s * s + 3 * Math.log2(Math.max(1, w.co2Ppm) / 280);
  const lapse = elev > 0 ? -6.5 * (elev / 1000) : 0;
  if (month === "annual") return base + lapse;
  const amp = (w.tiltDeg / 23.4) * 14 * s * Math.sqrt(Math.abs(s));
  return base + lapse + amp * seasonal(month);
}

/** mm per month. */
function precipitationAt(w: MockWorld, p: Vec3, lat: number, month: number | "annual"): number {
  const shift = month === "annual" ? 0 : 8 * seasonal(month);
  const l = lat - shift;
  const band = 230 * Math.exp(-((l / 11) ** 2)) + 95 * Math.exp(-(((Math.abs(l) - 52) / 14) ** 2)) + 14;
  const n = 1 + 0.6 * fbm(p[0] * 3, p[1] * 3, p[2] * 3, w.seed + 31, 3);
  return Math.max(2, band * n);
}

function annualClimate(w: MockWorld, p: Vec3, lat: number, elev: number) {
  const t = temperatureAt(w, lat, elev, "annual");
  const pmm = precipitationAt(w, p, lat, "annual") * 12;
  return { t, p: pmm };
}

const BIOMES: [string, [number, number, number]][] = [
  ["Ice sheet", [240, 244, 250]],
  ["Tundra", [168, 176, 150]],
  ["Boreal forest", [62, 98, 74]],
  ["Temperate forest", [72, 128, 64]],
  ["Temperate grassland", [176, 182, 102]],
  ["Hot desert", [222, 196, 140]],
  ["Savanna", [190, 170, 86]],
  ["Tropical rainforest", [36, 110, 48]],
  ["Montane", [130, 120, 108]],
];

function biomeIndex(t: number, p: number, elev: number): number {
  if (t < -10) return 0;
  if (elev > 3500) return 8;
  if (t < -2) return 1;
  if (t < 4) return 2;
  if (p < 250) return 5;
  if (t > 20 && p > 1600) return 7;
  if (t > 18) return 6;
  if (p < 600) return 4;
  return 3;
}

function koppen(t: number, p: number): string {
  if (t < -5) return "EF";
  if (t < 0) return "ET";
  if (p < 300) return t > 18 ? "BWh" : "BWk";
  if (p < 550) return t > 18 ? "BSh" : "BSk";
  if (t > 22) return p > 1800 ? "Af" : "Aw";
  if (t > 10) return "Cfa";
  if (t > 4) return "Cfb";
  return "Dfc";
}

const KOPPEN_COLORS: Record<string, [number, number, number]> = {
  Af: [0, 0, 254],
  Aw: [70, 170, 250],
  BWh: [254, 0, 0],
  BWk: [254, 150, 150],
  BSh: [245, 165, 0],
  BSk: [255, 220, 100],
  Cfa: [200, 255, 80],
  Cfb: [100, 255, 80],
  Dfc: [0, 120, 115],
  ET: [178, 178, 178],
  EF: [102, 102, 102],
};

// ---------------------------------------------------------------------------------------------
// Colour ramps
// ---------------------------------------------------------------------------------------------

type RGB = [number, number, number];
type Stops = [number, RGB][];

function ramp(stops: Stops, v: number): RGB {
  const first = stops[0]!;
  if (v <= first[0]) return first[1];
  for (let i = 1; i < stops.length; i++) {
    const [b, cb] = stops[i]!;
    const [a, ca] = stops[i - 1]!;
    if (v <= b) {
      const t = (v - a) / (b - a);
      return [ca[0] + (cb[0] - ca[0]) * t, ca[1] + (cb[1] - ca[1]) * t, ca[2] + (cb[2] - ca[2]) * t];
    }
  }
  return stops[stops.length - 1]![1];
}

const HYPSO: Stops = [
  [-9000, [8, 20, 56]],
  [-4000, [18, 48, 102]],
  [-1000, [36, 92, 150]],
  [-1, [86, 150, 190]],
  [0, [70, 120, 70]],
  [300, [110, 150, 86]],
  [1000, [190, 180, 120]],
  [2200, [150, 110, 80]],
  [3800, [120, 110, 108]],
  [5500, [245, 245, 250]],
];
const TEMP: Stops = [
  [-40, [40, 0, 90]],
  [-20, [60, 70, 200]],
  [0, [150, 210, 240]],
  [10, [120, 200, 120]],
  [20, [250, 220, 80]],
  [30, [230, 90, 40]],
  [40, [140, 10, 20]],
];
const PRECIP: Stops = [
  [0, [250, 240, 210]],
  [30, [190, 220, 150]],
  [80, [70, 170, 130]],
  [160, [40, 110, 180]],
  [300, [40, 30, 130]],
];
const GREENS: Stops = [
  [0, [240, 235, 200]],
  [0.5, [140, 190, 90]],
  [1, [20, 90, 40]],
];
const WARM: Stops = [
  [0, [255, 250, 220]],
  [0.5, [250, 170, 60]],
  [1, [130, 30, 20]],
];
const POP: Stops = [
  [0, [255, 240, 120]],
  [0.5, [250, 120, 40]],
  [1, [170, 0, 60]],
];

function hsl(h: number, s: number, l: number): RGB {
  const a = s * Math.min(l, 1 - l);
  const f = (n: number) => {
    const k = (n + h / 30) % 12;
    return 255 * (l - a * Math.max(-1, Math.min(k - 3, 9 - k, 1)));
  };
  return [f(0), f(8), f(4)];
}

function plateColor(i: number): RGB {
  return hsl((i * 137.508) % 360, 0.45, 0.55);
}

// ---------------------------------------------------------------------------------------------
// Tile rendering (mock:// protocol)
// ---------------------------------------------------------------------------------------------

const TILE = 256;

function parseLayer(layer: string): { name: string; arg: string | null } {
  const i = layer.indexOf(":");
  return i < 0 ? { name: layer, arg: null } : { name: layer.slice(0, i), arg: layer.slice(i + 1) };
}

function monthArg(arg: string | null): number | "annual" {
  if (arg == null || arg === "annual") return "annual";
  const m = Number(arg);
  return Number.isFinite(m) ? Math.max(0, Math.min(11, m)) : "annual";
}

/** Writes RGBA into `px` for the pixel at lat/lon. Returns false when the layer is unknown. */
function shadePixel(w: MockWorld, name: string, arg: string | null, lat: number, lon: number, out: Uint8ClampedArray, o: number) {
  const p = toVec(lat, lon);
  const set = (c: RGB, a = 255) => {
    out[o] = c[0];
    out[o + 1] = c[1];
    out[o + 2] = c[2];
    out[o + 3] = a;
  };
  if (name === "dem" || name === "dem-bathy") {
    let e = elevationAt(w, p);
    if (name === "dem") e = Math.max(0, e);
    const v = e + 32768;
    set([Math.floor(v / 256), Math.floor(v % 256), Math.floor((v - Math.floor(v)) * 256)]);
    return;
  }
  const e = elevationAt(w, p);
  const ocean = e < 0;
  switch (name) {
    case "elevation":
      return set(ramp(HYPSO, e));
    case "steps": {
      const step = Math.max(10, Number(arg) || 500);
      const q = ocean ? Math.ceil(e / step) * step - 1 : Math.floor(e / step) * step;
      return set(ramp(HYPSO, q));
    }
    case "plates": {
      const pl = plateAt(w, p);
      const c = plateColor(pl.id);
      if (pl.margin < 0.004) return set([30, 30, 36]);
      const k = ocean ? 0.62 : 1;
      return set([c[0] * k, c[1] * k, c[2] * k]);
    }
    case "crust": {
      const pl = plateAt(w, p);
      const continental = !ocean || (pl.id < w.continentalPlates && e > -2500);
      return set(continental ? [196, 160, 110] : [60, 80, 120]);
    }
    case "crust-age": {
      const pl = plateAt(w, p);
      const age = ocean ? Math.min(1, pl.margin * 6) : 1;
      return set(ramp(WARM, age));
    }
    case "temperature":
      return set(ramp(TEMP, temperatureAt(w, lat, e, monthArg(arg))));
    case "precipitation":
      return set(ramp(PRECIP, precipitationAt(w, p, lat, monthArg(arg))));
    case "insolation": {
      const m = monthArg(arg);
      const decl = m === "annual" ? 0 : w.tiltDeg * -seasonal(m + 6);
      const v = Math.max(0, Math.cos((lat - decl) * DEG));
      return set(ramp(WARM, v));
    }
    case "biome":
    case "satellite": {
      if (ocean) return set(name === "satellite" ? ramp(HYPSO, e * 0.8) : [40, 70, 120]);
      const c = annualClimate(w, p, lat, e);
      const b = BIOMES[biomeIndex(c.t, c.p, e)]![1];
      if (name === "biome") return set(b);
      const n = 0.85 + 0.15 * vnoise(p[0] * 40, p[1] * 40, p[2] * 40, w.seed);
      return set([b[0] * n * 0.85, b[1] * n * 0.85, b[2] * n * 0.8]);
    }
    case "koppen": {
      if (ocean) return set([20, 30, 50]);
      const c = annualClimate(w, p, lat, e);
      return set(KOPPEN_COLORS[koppen(c.t, c.p)] ?? [128, 128, 128]);
    }
    case "npp":
    case "soil":
    case "aridity": {
      if (ocean) return set([20, 30, 50]);
      const c = annualClimate(w, p, lat, e);
      const wet = Math.min(1, c.p / 2500) * Math.max(0, Math.min(1, (c.t + 10) / 35));
      if (name === "npp") return set(ramp(GREENS, wet));
      if (name === "soil") return set(ramp(WARM, 0.2 + 0.6 * wet));
      return set(ramp(WARM, 1 - Math.min(1, c.p / 1500)));
    }
    case "ice": {
      const t = temperatureAt(w, lat, e, "annual");
      return t < -8 ? set([245, 250, 255], 235) : set([0, 0, 0], 0);
    }
    case "population": {
      if (ocean) return set([0, 0, 0], 0);
      const c = annualClimate(w, p, lat, e);
      const hab = Math.max(0, 1 - Math.abs(c.t - 16) / 22) * Math.min(1, c.p / 900) * Math.max(0, 1 - e / 3000);
      const n = 0.5 + 0.5 * fbm(p[0] * 12, p[1] * 12, p[2] * 12, w.seed + 9, 3);
      const v = hab * n;
      return v < 0.12 ? set([0, 0, 0], 0) : set(ramp(POP, v), 200);
    }
    case "regions": {
      if (ocean) return set([0, 0, 0], 0);
      const pl = plateAt(w, toVec(lat * 1.7, lon * 1.3));
      return set(hsl((pl.id * 73) % 360, 0.5, 0.55), 170);
    }
    default:
      return set(((Math.floor(lat / 10) + Math.floor(lon / 10)) & 1) === 0 ? [60, 60, 70] : [90, 90, 105]);
  }
}

function tileLatLon(grid: TileGrid, z: number, x: number, y: number, px: number, py: number): [number, number] {
  const n = 2 ** z;
  const lon = ((x + (px + 0.5) / TILE) / n) * 360 - 180;
  const row = (y + (py + 0.5) / TILE) / n;
  const lat = grid === "equirectangular" ? Math.max(-90, Math.min(90, 180 - 360 * row)) : Math.atan(Math.sinh(Math.PI * (1 - 2 * row))) / DEG;
  return [lat, lon];
}

async function renderTile(worldId: string, layer: string, grid: TileGrid, z: number, x: number, y: number, signal: AbortSignal): Promise<ArrayBuffer> {
  const canvas = new OffscreenCanvas(TILE, TILE);
  const ctx = canvas.getContext("2d");
  if (!ctx) throw new Error("no 2d context");
  const w = worlds.get(worldId);
  const { name, arg } = parseLayer(layer);
  if (!w || name === "test") {
    ctx.fillStyle = (x + y) % 2 ? "#2a2f3d" : "#1d2130";
    ctx.fillRect(0, 0, TILE, TILE);
    ctx.strokeStyle = "#e2553f";
    ctx.strokeRect(0.5, 0.5, TILE - 1, TILE - 1);
    ctx.fillStyle = "#c8cede";
    ctx.font = "14px sans-serif";
    ctx.fillText(`${worldId} ${z}/${x}/${y}`, 10, 24);
  } else {
    const img = ctx.createImageData(TILE, TILE);
    // Low zooms are shaded in 2×2 blocks: four times cheaper and indistinguishable on a globe.
    const block = z < 4 ? 2 : 1;
    const lons: number[] = [];
    for (let px = 0; px < TILE; px++) lons.push(tileLatLon(grid, z, x, y, px, 0)[1]);
    for (let py = 0; py < TILE; py += block) {
      if (py % 32 === 0) {
        if (signal.aborted) throw new DOMException("aborted", "AbortError");
        await Promise.resolve();
      }
      const lat = tileLatLon(grid, z, x, y, 0, py)[0];
      for (let px = 0; px < TILE; px += block) {
        const o = (py * TILE + px) * 4;
        shadePixel(w, name, arg, lat, lons[px]!, img.data, o);
        if (block === 2) {
          img.data.copyWithin(o + 4, o, o + 4);
          img.data.copyWithin(o + TILE * 4, o, o + 8);
        }
      }
    }
    ctx.putImageData(img, 0, 0);
  }
  const blob = await canvas.convertToBlob({ type: "image/png" });
  return blob.arrayBuffer();
}

/** Structural type of `maplibregl.addProtocol`, so this package needn't depend on maplibre-gl. */
export type AddProtocolFn = (
  protocol: string,
  load: (params: { url: string }, abort: AbortController) => Promise<{ data: ArrayBuffer }>,
) => void;

/** Registers the `mock://{worldId}/{layer}/{z}/{x}/{y}` tile protocol with MapLibre. */
export function registerMockProtocol(addProtocol: AddProtocolFn): void {
  addProtocol("mock", async (params, abort) => {
    const [path = "", query] = params.url.replace(/^mock:\/\//, "").split("?");
    const grid = query === "grid=equirectangular" ? "equirectangular" : "globe";
    const parts = path.split("/");
    const [worldId = "none", layer = "test", zs = "0", xs = "0", ys = "0"] = parts;
    const data = await renderTile(worldId, decodeURIComponent(layer), grid, Number(zs), Number(xs), Number(ys.replace(/\..*$/, "")), abort.signal);
    return { data };
  });
}

// ---------------------------------------------------------------------------------------------
// Vectors
// ---------------------------------------------------------------------------------------------

type Pos = [number, number];

function feature(geometry: GeoJSON.Geometry, properties: GeoJSON.GeoJsonProperties): GeoJSON.Feature {
  return { type: "Feature", geometry, properties };
}

/** Elevation grid at `res` degrees, rows from -90..90, cols -180..180. */
function grid(w: MockWorld, res: number): { rows: number; cols: number; v: Float32Array; res: number } {
  const rows = Math.round(180 / res) + 1;
  const cols = Math.round(360 / res) + 1;
  const v = new Float32Array(rows * cols);
  for (let r = 0; r < rows; r++)
    for (let c = 0; c < cols; c++) v[r * cols + c] = elevationAt(w, toVec(-90 + r * res, -180 + c * res));
  return { rows, cols, v, res };
}

/** Marching squares iso-line segments at `level`. */
function isoSegments(g: ReturnType<typeof grid>, level: number): Pos[][] {
  const segs: Pos[][] = [];
  const at = (r: number, c: number) => g.v[r * g.cols + c]!;
  const pt = (r: number, c: number): Pos => [-180 + c * g.res, -90 + r * g.res];
  const lerp = (a: Pos, b: Pos, va: number, vb: number): Pos => {
    const t = (level - va) / (vb - va || 1e-9);
    return [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t];
  };
  for (let r = 0; r < g.rows - 1; r++)
    for (let c = 0; c < g.cols - 1; c++) {
      const v0 = at(r, c);
      const v1 = at(r, c + 1);
      const v2 = at(r + 1, c + 1);
      const v3 = at(r + 1, c);
      const idx = (v0 > level ? 1 : 0) | (v1 > level ? 2 : 0) | (v2 > level ? 4 : 0) | (v3 > level ? 8 : 0);
      if (idx === 0 || idx === 15) continue;
      const p0 = pt(r, c);
      const p1 = pt(r, c + 1);
      const p2 = pt(r + 1, c + 1);
      const p3 = pt(r + 1, c);
      const e = [lerp(p0, p1, v0, v1), lerp(p1, p2, v1, v2), lerp(p2, p3, v2, v3), lerp(p3, p0, v3, v0)] as const;
      const table: Record<number, [number, number][]> = {
        1: [[3, 0]], 2: [[0, 1]], 3: [[3, 1]], 4: [[1, 2]], 5: [[3, 0], [1, 2]], 6: [[0, 2]], 7: [[3, 2]],
        8: [[2, 3]], 9: [[0, 2]], 10: [[0, 1], [2, 3]], 11: [[1, 2]], 12: [[1, 3]], 13: [[0, 1]], 14: [[3, 0]],
      };
      for (const [a, b] of table[idx] ?? []) segs.push([e[a]!, e[b]!]);
    }
  return segs;
}

const SYL = ["ka", "ra", "ve", "lo", "mi", "tan", "sor", "el", "dra", "qu", "is", "an", "or", "bel", "ny", "th", "ar", "zu", "ho", "ren"];

function makeName(r: () => number, parts = 2 + Math.floor(r() * 2)): string {
  let s = "";
  for (let i = 0; i < parts; i++) s += SYL[Math.floor(r() * SYL.length)];
  return s.charAt(0).toUpperCase() + s.slice(1);
}

function settlementsOf(w: MockWorld): Settlement[] {
  if (w.settlements) return w.settlements;
  const r = rng(w.seed ^ 0xabc);
  const out: Settlement[] = [];
  for (const v of fibonacciSphere(2500)) {
    const e = elevationAt(w, v);
    if (e < 20 || e > 1800) continue;
    const [lat] = toLatLon(v);
    if (Math.abs(lat) > 62) continue;
    if (r() > 0.12) continue;
    const roll = r();
    const tier = roll < 0.08 ? 1 : roll < 0.25 ? 2 : roll < 0.55 ? 3 : 4;
    const [la, lo] = toLatLon(v);
    out.push({ name: makeName(r), lat: la, lon: lo, tier, population: Math.round([800000, 120000, 15000, 1500][tier - 1]! * (0.5 + r())) });
  }
  w.settlements = out;
  return out;
}

function circle(lat: number, lon: number, radiusDeg: number, n = 32): Pos[] {
  const ring: Pos[] = [];
  for (let i = 0; i <= n; i++) {
    const a = (i / n) * 2 * Math.PI;
    ring.push([lon + (radiusDeg * Math.sin(a)) / Math.max(0.2, Math.cos(lat * DEG)), lat + radiusDeg * Math.cos(a)]);
  }
  return ring;
}

function buildVectors(w: MockWorld, kind: string): GeoJSON.FeatureCollection {
  const fc = (features: GeoJSON.Feature[]): GeoJSON.FeatureCollection => ({ type: "FeatureCollection", features });
  const { name, arg } = parseLayer(kind);
  const r = rng(w.seed ^ hashString(name));
  switch (name) {
    case "coastline": {
      const g = grid(w, 1.5);
      return fc([feature({ type: "MultiLineString", coordinates: isoSegments(g, 0) }, { kind: "coastline" })]);
    }
    case "contours": {
      const step = Math.max(50, Number(arg) || 500);
      const g = grid(w, 2);
      const feats: GeoJSON.Feature[] = [];
      for (let lv = -6000; lv <= 8000; lv += step) {
        if (lv === 0) continue;
        const segs = isoSegments(g, lv);
        if (segs.length) feats.push(feature({ type: "MultiLineString", coordinates: segs }, { elevation: lv, index: lv % (step * 5) === 0 }));
      }
      return fc(feats);
    }
    case "rivers": {
      const g = grid(w, 1);
      const at = (rr: number, c: number) => g.v[rr * g.cols + c] ?? -1;
      const feats: GeoJSON.Feature[] = [];
      for (let k = 0; k < 140; k++) {
        let rr = Math.floor(r() * (g.rows - 20)) + 10;
        let c = Math.floor(r() * (g.cols - 2)) + 1;
        if (at(rr, c) < 400) continue;
        const line: Pos[] = [];
        for (let s = 0; s < 120 && at(rr, c) > 0; s++) {
          line.push([-180 + c * g.res + (r() - 0.5) * 0.3, -90 + rr * g.res + (r() - 0.5) * 0.3]);
          let best: [number, number] | null = null;
          let bv = at(rr, c);
          for (const [dr, dc] of [[1, 0], [-1, 0], [0, 1], [0, -1], [1, 1], [-1, -1], [1, -1], [-1, 1]] as const) {
            const v = at(rr + dr, c + dc);
            if (v < bv) {
              bv = v;
              best = [rr + dr, c + dc];
            }
          }
          if (!best) break;
          [rr, c] = best;
        }
        line.push([-180 + c * g.res, -90 + rr * g.res]);
        if (line.length < 4) continue;
        const order = Math.min(6, 1 + Math.floor(line.length / 8));
        feats.push(feature({ type: "LineString", coordinates: line }, { order, name: order >= 3 ? `${makeName(r)} River` : null, dischargeM3s: order * order * 120 }));
      }
      return fc(feats);
    }
    case "lakes": {
      const feats: GeoJSON.Feature[] = [];
      for (const v of fibonacciSphere(600)) {
        if (r() > 0.06) continue;
        const e = elevationAt(w, v);
        if (e < 150 || e > 2500) continue;
        const [lat, lon] = toLatLon(v);
        feats.push(feature({ type: "Polygon", coordinates: [circle(lat, lon, 0.4 + r() * 1.2, 20)] }, { name: `Lake ${makeName(r)}`, salt: r() < 0.2, endorheic: r() < 0.25 }));
      }
      return fc(feats);
    }
    case "plates": {
      const res = 2;
      const feats: GeoJSON.Feature[] = [];
      const types = ["convergent", "divergent", "transform"];
      const segs: Record<string, Pos[][]> = { convergent: [], divergent: [], transform: [] };
      for (let lat = -88; lat < 88; lat += res)
        for (let lon = -180; lon < 180; lon += res) {
          const a = plateAt(w, toVec(lat, lon)).id;
          const right = plateAt(w, toVec(lat, lon + res)).id;
          const up = plateAt(w, toVec(lat + res, lon)).id;
          const ty = (x: number, y: number) => types[(x * 7 + y * 3) % 3]!;
          if (a !== right) segs[ty(Math.min(a, right), Math.max(a, right))]!.push([[lon + res, lat], [lon + res, lat + res]]);
          if (a !== up) segs[ty(Math.min(a, up), Math.max(a, up))]!.push([[lon, lat + res], [lon + res, lat + res]]);
        }
      for (const t of types) feats.push(feature({ type: "MultiLineString", coordinates: segs[t]! }, { type: t }));
      return fc(feats);
    }
    case "jets": {
      const m = monthArg(arg);
      const feats: GeoJSON.Feature[] = [];
      for (const hemi of [1, -1]) {
        const shift = m === "annual" ? 0 : hemi * 6 * seasonal(m);
        const line: Pos[] = [];
        for (let lon = -180; lon <= 180; lon += 3) line.push([lon, hemi * (42 - shift) + 7 * Math.sin((lon * DEG) * 5 + w.seed % 7)]);
        feats.push(feature({ type: "LineString", coordinates: line }, { speedMs: 45 + 10 * hemi, hemisphere: hemi > 0 ? "N" : "S" }));
      }
      return fc(feats);
    }
    case "settlements":
      return fc(settlementsOf(w).map((s) => feature({ type: "Point", coordinates: [s.lon, s.lat] }, { name: s.name, tier: s.tier, population: s.population })));
    case "routes": {
      const ss = settlementsOf(w).filter((s) => s.tier <= 3);
      const feats: GeoJSON.Feature[] = [];
      for (const a of ss) {
        const near = ss
          .filter((b) => b !== a)
          .map((b) => ({ b, d: Math.hypot(a.lat - b.lat, a.lon - b.lon) }))
          .sort((x, y) => x.d - y.d)
          .slice(0, 2);
        for (const { b, d } of near) if (d < 25) feats.push(feature({ type: "LineString", coordinates: [[a.lon, a.lat], [b.lon, b.lat]] }, { kind: d < 10 ? "road" : "trail" }));
      }
      return fc(feats);
    }
    case "regions":
      return fc(
        settlementsOf(w)
          .filter((s) => s.tier === 1)
          .map((s) => feature({ type: "Polygon", coordinates: [circle(s.lat, s.lon, 5 + r() * 4, 7)] }, { name: `${makeName(r)}ia`, capital: s.name })),
      );
    case "migrations": {
      const ss = settlementsOf(w);
      const feats: GeoJSON.Feature[] = [];
      for (let i = 0; i + 1 < ss.length && feats.length < 12; i += 3) {
        const a = ss[i]!;
        const b = ss[i + 1]!;
        feats.push(feature({ type: "LineString", coordinates: [[a.lon, a.lat], [(a.lon + b.lon) / 2, (a.lat + b.lat) / 2 + 4], [b.lon, b.lat]] }, { startKyrBp: Math.round(r() * 60), kind: "migration" }));
      }
      return fc(feats);
    }
    case "graticule": {
      const feats: GeoJSON.Feature[] = [];
      for (let lon = -180; lon < 180; lon += 15) {
        const line: Pos[] = [];
        for (let lat = -90; lat <= 90; lat += 5) line.push([lon, lat]);
        feats.push(feature({ type: "LineString", coordinates: line }, { kind: "meridian", value: lon }));
      }
      for (let lat = -75; lat <= 75; lat += 15) {
        const line: Pos[] = [];
        for (let lon = -180; lon <= 180; lon += 5) line.push([lon, lat]);
        feats.push(feature({ type: "LineString", coordinates: line }, { kind: lat === 0 ? "equator" : "parallel", value: lat }));
      }
      return fc(feats);
    }
    case "labels": {
      const feats: GeoJSON.Feature[] = [];
      w.blobs.forEach((b) => {
        const [lat, lon] = toLatLon(b.center);
        if (elevationAt(w, b.center) > 0) feats.push(feature({ type: "Point", coordinates: [lon, lat] }, { text: makeName(r, 3), kind: "continent" }));
      });
      let oceans = 0;
      for (const v of fibonacciSphere(24)) {
        if (elevationAt(w, v) > -3000 || oceans >= 4) continue;
        const [lat, lon] = toLatLon(v);
        feats.push(feature({ type: "Point", coordinates: [lon, lat] }, { text: `${makeName(r)} Ocean`, kind: "ocean" }));
        oceans++;
      }
      let ranges = 0;
      for (const v of fibonacciSphere(800)) {
        if (ranges >= 6 || elevationAt(w, v) < 2800) continue;
        const [lat, lon] = toLatLon(v);
        feats.push(feature({ type: "Point", coordinates: [lon, lat] }, { text: `${makeName(r)} Mountains`, kind: "range" }));
        ranges++;
      }
      for (const f of buildVectors(w, "rivers").features) {
        const name = f.properties?.["name"];
        if (typeof name !== "string" || f.geometry.type !== "LineString") continue;
        const mid = f.geometry.coordinates[Math.floor(f.geometry.coordinates.length / 2)]!;
        feats.push(feature({ type: "Point", coordinates: mid }, { text: name, kind: "river" }));
      }
      for (const s of settlementsOf(w).filter((x) => x.tier <= 2))
        feats.push(feature({ type: "Point", coordinates: [s.lon, s.lat] }, { text: s.name, kind: "city" }));
      return fc(feats);
    }
    default:
      return fc([]);
  }
}

// ---------------------------------------------------------------------------------------------
// History model
// ---------------------------------------------------------------------------------------------

function metricsAt(seed: number, branch: BranchInfo, t: number, cfg: WorldConfig): Metrics {
  const phase = (seed % 1000) / 160 + branch.id * 0.7 * (t > branch.forkMyr ? 1 : 0);
  const cycle = Math.sin((2 * Math.PI * t) / 320 + phase);
  const noise = vnoise(t / 15, branch.id, 0, seed) * 0.5;
  const largest = Math.max(0.1, Math.min(0.95, 0.5 + 0.38 * cycle + noise * 0.1));
  const co2 = cfg.atmosphere.co2Ppm * (1 + 0.4 * Math.sin(t / 47 + phase) + 0.2 * noise) * (cfg.atmosphere.co2Evolution === "tectonic" ? 1.2 : 1);
  return {
    timeMyr: t,
    landFraction: (1 - cfg.planet.oceanFraction) * (1 + 0.08 * Math.sin(t / 60 + phase)),
    continentCount: Math.max(1, Math.round(4 - 3 * cycle + noise * 2)),
    largestLandmassShare: largest,
    orogenKm: 20000 + 15000 * (1 + Math.sin(t / 40 + phase)),
    meanPlateSpeedCmYr: 3.5 * cfg.tectonics.mantleHeat + Math.sin(t / 30) * 0.8,
    plateCount: 8 + Math.round(4 * (1 - cycle) / 2 + noise * 2),
    co2Ppm: co2,
    estGlobalTempC: 14 + 3 * Math.log2(co2 / 280) - 6 * Math.max(0, largest - 0.7) + noise * 3,
  };
}

function deriveMarkers(metrics: Metrics[]): Marker[] {
  const out: Marker[] = [];
  let inSuper = false;
  let inSnow = false;
  metrics.forEach((m, i) => {
    const prev = metrics[i - 1];
    const next = metrics[i + 1];
    if (m.largestLandmassShare > 0.75 && !inSuper) out.push({ timeMyr: m.timeMyr, kind: "supercontinent", label: "Supercontinent assembled", lat: 10, lon: 20 });
    inSuper = m.largestLandmassShare > 0.75;
    if (m.estGlobalTempC < -5 && !inSnow) out.push({ timeMyr: m.timeMyr, kind: "snowball", label: "Snowball risk", lat: null, lon: null });
    inSnow = m.estGlobalTempC < -5;
    if (prev && next && m.continentCount > prev.continentCount && m.continentCount >= next.continentCount && m.continentCount >= 5)
      out.push({ timeMyr: m.timeMyr, kind: "dispersal", label: `Max dispersal (${m.continentCount} continents)`, lat: null, lon: null });
    if (prev && m.continentCount > prev.continentCount && m.continentCount < 5) out.push({ timeMyr: m.timeMyr, kind: "rift", label: "Rift event", lat: -5, lon: 40 });
    if (prev && m.continentCount < prev.continentCount) out.push({ timeMyr: m.timeMyr, kind: "collision", label: "Collision event", lat: 30, lon: -60 });
  });
  return out;
}

interface MockProject {
  info: ProjectInfo;
  metrics: Map<number, Metrics[]>;
  configs: Map<number, WorldConfig>;
  savedPath: string | null;
}

class Cancelled extends Error {
  constructor() {
    super("cancelled");
  }
}

const LS_SAVED = "terraforge.mock.saved";
const LS_ANN = "terraforge.mock.annotations";

function loadJson<T>(key: string, fallback: T): T {
  try {
    const s = localStorage.getItem(key);
    return s ? (JSON.parse(s) as T) : fallback;
  } catch {
    return fallback;
  }
}

function thumbnail(seed: number): string | null {
  if (typeof document === "undefined") return null;
  const c = document.createElement("canvas");
  c.width = 96;
  c.height = 48;
  const ctx = c.getContext("2d");
  if (!ctx) return null;
  const r = rng(seed);
  ctx.fillStyle = "#16305a";
  ctx.fillRect(0, 0, 96, 48);
  for (let i = 0; i < 7; i++) {
    ctx.fillStyle = `hsl(${90 + r() * 40}, 35%, ${30 + r() * 20}%)`;
    ctx.beginPath();
    ctx.ellipse(r() * 96, 8 + r() * 32, 6 + r() * 14, 4 + r() * 8, r() * 3, 0, Math.PI * 2);
    ctx.fill();
  }
  return c.toDataURL("image/png");
}

// ---------------------------------------------------------------------------------------------
// MockEngine
// ---------------------------------------------------------------------------------------------

export class MockEngine implements EngineAPI {
  /** Same as {@link registerMockProtocol}; reachable through the package's root export. */
  static registerProtocol(addProtocol: AddProtocolFn): void {
    registerMockProtocol(addProtocol);
  }

  private projects = new Map<string, MockProject>();
  private cancelled = new Set<string>();
  private jobCounter = 0;
  private saved: SavedProject[] = loadJson<SavedProject[]>(LS_SAVED, []);
  private savedRecipes = new Map<string, string>(loadJson<[string, string][]>(`${LS_SAVED}.recipes`, []));
  private chronicleEdits = new Map<string, ChronicleEdits>();
  private annotations = new Map<string, Annotations>(loadJson<[string, Annotations][]>(LS_ANN, []));

  private newJob(): string {
    return `mock-job-${++this.jobCounter}`;
  }

  private check(jobId: string): void {
    if (this.cancelled.has(jobId)) {
      this.cancelled.delete(jobId);
      throw new Cancelled();
    }
  }

  private project(id: string): MockProject {
    const p = this.projects.get(id);
    if (!p) throw new Error(`unknown project ${id}`);
    return p;
  }

  private branch(p: MockProject, id: number): BranchInfo {
    const b = p.info.branches.find((x) => x.id === id);
    if (!b) throw new Error(`unknown branch ${id}`);
    return b;
  }

  private world(id: string): MockWorld {
    const w = worlds.get(id);
    if (!w) throw new Error(`unknown world ${id}`);
    return w;
  }

  private persist(): void {
    try {
      localStorage.setItem(LS_SAVED, JSON.stringify(this.saved));
      localStorage.setItem(`${LS_SAVED}.recipes`, JSON.stringify([...this.savedRecipes]));
      localStorage.setItem(LS_ANN, JSON.stringify([...this.annotations]));
    } catch (e) {
      // Storage full or unavailable: the mock keeps working in memory, but say so.
      console.warn("Mock engine: saving to localStorage failed; projects/annotations are kept in memory only.", e);
    }
  }

  async info(): Promise<EngineInfo> {
    return { engineVersion: MOCK_VERSION, appVersion: "0.1.0", host: "wasm", threads: navigator.hardwareConcurrency || 4 };
  }

  async previewPlates(config: WorldConfig): Promise<WorldSummary> {
    await sleep(250);
    return buildWorld({ ...config, quality: "draft" }, 0, ["terrain"], 0).summary;
  }

  async createProject(config: WorldConfig, name: string): Promise<ProjectInfo> {
    await sleep(100);
    const id = `mp-${Date.now().toString(36)}-${(hashString(config.seed) % 10000).toString(36)}`;
    const info: ProjectInfo = {
      id,
      name: name || config.seed,
      config: structuredClone(config),
      branches: [{ id: 0, name: "main", parent: null, forkMyr: 0, endMyr: 0, worlds: [] }],
    };
    this.projects.set(id, { info, metrics: new Map([[0, []]]), configs: new Map([[0, structuredClone(config)]]), savedPath: null });
    return structuredClone(info);
  }

  async getProject(projectId: string): Promise<ProjectInfo> {
    return structuredClone(this.project(projectId).info);
  }

  private async simulate(p: MockProject, b: BranchInfo, untilMyr: number, onProgress: (e: ProgressEvent) => void): Promise<void> {
    const jobId = this.newJob();
    const cfg = p.configs.get(b.id) ?? p.info.config;
    const step = Math.max(1, cfg.timeline.frameIntervalMyr);
    const seed = hashString(cfg.seed);
    const list = p.metrics.get(b.id) ?? [];
    p.metrics.set(b.id, list);
    const start = b.endMyr;
    if (list.length === 0) list.push(metricsAt(seed, b, start, cfg));
    for (let t = start + step; t <= untilMyr + 1e-9; t += step) {
      await sleep(cfg.tectonics.quick ? 8 : 25);
      this.check(jobId);
      list.push(metricsAt(seed, b, t, cfg));
      b.endMyr = t;
      onProgress({ jobId, stage: "history", fraction: (t - start) / Math.max(1e-9, untilMyr - start), timeMyr: t });
    }
  }

  async runHistory(projectId: string, branchId: number, untilMyr: number, onProgress: (e: ProgressEvent) => void): Promise<void> {
    const p = this.project(projectId);
    await this.simulate(p, this.branch(p, branchId), untilMyr || p.info.config.timeline.durationMyr, onProgress);
  }

  async continueBranch(projectId: string, branchId: number, addMyr: number, onProgress: (e: ProgressEvent) => void): Promise<void> {
    const p = this.project(projectId);
    const b = this.branch(p, branchId);
    await this.simulate(p, b, b.endMyr + addMyr, onProgress);
  }

  async forkBranch(projectId: string, fromBranch: number, tMyr: number, config: WorldConfig, name: string): Promise<ProjectInfo> {
    const p = this.project(projectId);
    const parent = this.branch(p, fromBranch);
    const id = Math.max(...p.info.branches.map((b) => b.id)) + 1;
    const snapped = Math.min(parent.endMyr, Math.round(tMyr / config.timeline.frameIntervalMyr) * config.timeline.frameIntervalMyr);
    p.info.branches.push({ id, name: name || `fork-${id}`, parent: fromBranch, forkMyr: snapped, endMyr: snapped, worlds: [] });
    p.metrics.set(id, (p.metrics.get(fromBranch) ?? []).filter((m) => m.timeMyr <= snapped).map((m) => ({ ...m })));
    p.configs.set(id, structuredClone(config));
    return structuredClone(p.info);
  }

  async getTimeline(projectId: string, branchId: number): Promise<Timeline> {
    const p = this.project(projectId);
    const b = this.branch(p, branchId);
    const metrics = (p.metrics.get(branchId) ?? []).map((m) => ({ ...m }));
    return { branchId, metrics, markers: deriveMarkers(metrics), startMyr: 0, endMyr: b.endMyr };
  }

  async frameWorld(projectId: string, branchId: number, tMyr: number): Promise<WorldSummary> {
    await sleep(60);
    const p = this.project(projectId);
    const cfg = p.configs.get(branchId) ?? p.info.config;
    return buildWorld({ ...cfg, quality: "draft" }, tMyr, ["terrain"], branchId).summary;
  }

  private async phaseF(cfg: WorldConfig, tMyr: number, branchId: number, from: StageId, onProgress: (e: ProgressEvent) => void): Promise<WorldSummary> {
    const jobId = this.newJob();
    const all: StageId[] = ["terrain", "climate", "hydrology", "epoch", "biomes", "population"];
    const stages = all.filter((s) => s !== "population" || cfg.population.detail !== "off");
    for (const stage of stages.slice(Math.max(0, stages.indexOf(from)))) {
      for (let i = 1; i <= 8; i++) {
        await sleep(60);
        this.check(jobId);
        onProgress({ jobId, stage, fraction: i / 8, timeMyr: tMyr });
      }
    }
    return buildWorld(cfg, tMyr, stages, branchId).summary;
  }

  async finishWorld(projectId: string, branchId: number, tMyr: number, config: WorldConfig | null, onProgress: (e: ProgressEvent) => void): Promise<WorldSummary> {
    const p = this.project(projectId);
    const b = this.branch(p, branchId);
    const cfg = config ?? p.configs.get(branchId) ?? p.info.config;
    const s = await this.phaseF(cfg, tMyr, branchId, "terrain", onProgress);
    b.worlds.push({ worldId: s.id, timeMyr: tMyr });
    return s;
  }

  async rerunFrom(worldId: string, stage: StageId, config: WorldConfig, onProgress: (e: ProgressEvent) => void): Promise<WorldSummary> {
    const w = this.world(worldId);
    return this.phaseF(config, w.summary.timeMyr, 0, stage, onProgress);
  }

  async cancel(jobId: string): Promise<void> {
    this.cancelled.add(jobId);
  }

  async worldSummary(worldId: string): Promise<WorldSummary> {
    return structuredClone(this.world(worldId).summary);
  }

  async inspect(worldId: string, lat: number, lon: number): Promise<CellInfo> {
    const w = this.world(worldId);
    const p = toVec(lat, lon);
    const e = elevationAt(w, p);
    const pl = plateAt(w, p);
    const has = (s: string) => w.summary.stages.includes(s);
    const climate = has("climate");
    const temps = climate ? Array.from({ length: 12 }, (_, m) => temperatureAt(w, lat, e, m)) : null;
    const precs = climate ? Array.from({ length: 12 }, (_, m) => precipitationAt(w, p, lat, m)) : null;
    const ann = annualClimate(w, p, lat, e);
    const land = e >= 0;
    const near = has("population")
      ? settlementsOf(w)
          .map((s) => ({ name: s.name, distanceKm: (Math.acos(Math.min(1, dot(p, toVec(s.lat, s.lon)))) * w.summary.radiusKm) }))
          .sort((a, b) => a.distanceKm - b.distanceKm)[0] ?? null
      : null;
    const rh = hash32(Math.floor((lat + 90) * 10) * 4000 + Math.floor((lon + 180) * 10));
    return {
      cell: rh % w.summary.cells,
      lat,
      lon,
      elevation: e,
      plate: pl.id,
      crust: land || pl.id < w.continentalPlates ? "continental" : "oceanic",
      crustAgeMyr: land ? 1200 + (rh % 1800) : Math.round(pl.margin * 1500),
      boundary: pl.margin < 0.01 ? ["convergent", "divergent", "transform"][rh % 3]! : null,
      volcanic: null,
      temperature: temps,
      precipitation: precs,
      windAnnual: climate ? { speed: 3 + (rh % 70) / 10, bearingDeg: Math.abs(lat) < 30 ? 250 : 80 } : null,
      dischargeM3s: has("hydrology") && land ? (rh % 900) * 1.5 : null,
      riverOrder: has("hydrology") && land && rh % 4 === 0 ? 1 + (rh % 5) : null,
      lake: has("hydrology") && land && rh % 23 === 0 ? { id: rh % 100, name: `Lake ${makeName(rng(rh))}`, salt: false, endorheic: rh % 2 === 0 } : null,
      biome: has("biomes") ? (land ? BIOMES[biomeIndex(ann.t, ann.p, e)]![0] : "Ocean") : null,
      koppen: has("biomes") && land ? koppen(ann.t, ann.p) : null,
      nppGcM2: has("biomes") && land ? Math.round(Math.min(1, ann.p / 2500) * Math.max(0, (ann.t + 10) / 35) * 2200) : null,
      soil: has("biomes") && land ? rh % 12 : null,
      aridity: has("biomes") && land ? Math.round((ann.p / 1500) * 100) / 100 : null,
      populationPerKm2: has("population") && land ? Math.round((rh % 1000) / 7) / 10 : null,
      region: has("population") && land ? `${makeName(rng(pl.id + w.seed))}ia` : null,
      nearestSettlement: near ? { name: near.name, distanceKm: Math.round(near.distanceKm) } : null,
      landform: null,
    };
  }

  async vectors(worldId: string, kind: VectorKind): Promise<GeoJSON.FeatureCollection> {
    const w = this.world(worldId);
    let v = w.vectorCache.get(kind);
    if (!v) {
      v = buildVectors(w, kind);
      w.vectorCache.set(kind, v);
    }
    await sleep(30);
    return structuredClone(v);
  }

  async sun(worldId: string, dayOfYear: number, hourUtc: number, centerLat: number, centerLon: number): Promise<SunState> {
    const tilt = worlds.get(worldId)?.tiltDeg ?? 23.44;
    const decl = tilt * Math.sin((2 * Math.PI * (dayOfYear - 80)) / 365);
    let lon = (12 - hourUtc) * 15;
    lon = ((lon + 540) % 360) - 180;
    // Azimuth/elevation of the sun as seen from the map centre.
    const sun = toVec(decl, lon);
    const obs = toVec(centerLat, centerLon);
    const elevationDeg = 90 - Math.acos(Math.max(-1, Math.min(1, dot(sun, obs)))) / DEG;
    const la1 = centerLat * DEG;
    const la2 = decl * DEG;
    const dl = (lon - centerLon) * DEG;
    const y = Math.sin(dl) * Math.cos(la2);
    const x = Math.cos(la1) * Math.sin(la2) - Math.sin(la1) * Math.cos(la2) * Math.cos(dl);
    const azimuthDeg = ((Math.atan2(y, x) / DEG) + 360) % 360;
    return { lat: decl, lon, azimuthDeg, elevationDeg };
  }

  async chronicle(worldId: string): Promise<string> {
    const w = this.world(worldId);
    const r = rng(w.seed ^ 0x51);
    const eras = ["The First Fires", "Age of Rivers", "The Long Winter", "Bronze Kingdoms", "The Sundering"];
    let md = `# Chronicle of ${makeName(r, 3)}\n\n*Generated by the mock engine. Dates are in years before present.*\n\n`;
    let y = 20000;
    for (const era of eras) {
      md += `## ${era} (${y.toLocaleString()} – ${(y - 3000).toLocaleString()} BP)\n\n`;
      md += `The people of **${makeName(r)}** spread along the ${makeName(r)} river, founding *${makeName(r)}* and ${makeName(r)}.\n\n`;
      md += `- Population peaked near ${Math.round(r() * 900 + 100)}k\n- ${makeName(r)} and ${makeName(r)} fought over the coastal plains\n- A drought lasting ${Math.round(r() * 80 + 20)} years reshaped trade routes\n\n`;
      y -= 4000;
    }
    md += `---\n\n> "Every river remembers the mountain it came from." — proverb of ${makeName(r)}\n`;
    return md;
  }

  async chronicleDoc(worldId: string): Promise<ChronicleDoc> {
    const w = this.world(worldId);
    const r = rng(w.seed ^ 0x52);
    const names = ["The First Fires", "Age of Rivers", "The Long Winter"];
    const eras: ChronicleEra[] = names.map((n, i) => ({
      key: `era:${i}`, index: i, kind: "expansion", startKyrBp: 20 - i * 6, endKyrBp: 14 - i * 6,
      snapshotKyrBp: 14 - i * 6, seaLevelM: -60 + i * 30, iceKm2: 0, populationStart: 1000 * (i + 1),
      populationEnd: 1000 * (i + 2), paragraphs: [`In ${n} the people of ${makeName(r)} spread along the rivers.`],
      summary: [], notable: [], events: [], migrations: [],
    }));
    const doc: ChronicleDoc = {
      detail: "medium", title: `A History of ${makeName(r, 3)}`, historian: "the mock historian",
      worldName: makeName(r, 3), startKyrBp: 20, population: 1e6, preface: ["Mock engine chronicle."],
      backdrop: { paragraphs: ["The world was made long ago."], events: [], groups: [] }, eras, events: [], parts: [],
      places: [], migrations: [], names: Object.fromEntries(eras.map((e, i) => [e.key, names[i] ?? e.key])), forms: {},
    };
    return doc;
  }

  async getChronicleEdits(worldId: string): Promise<ChronicleEdits> {
    return structuredClone(this.chronicleEdits.get(worldId) ?? { renames: {}, notes: {} });
  }

  async saveChronicleEdits(worldId: string, edits: ChronicleEdits): Promise<void> {
    this.chronicleEdits.set(worldId, structuredClone(edits));
  }

  async getAnnotations(worldId: string): Promise<Annotations> {
    return structuredClone(this.annotations.get(worldId) ?? { type: "FeatureCollection", features: [] });
  }

  async saveAnnotations(worldId: string, annotations: Annotations): Promise<void> {
    this.annotations.set(worldId, structuredClone(annotations));
    this.persist();
  }

  async pickSavePath(defaultName: string): Promise<string | null> {
    return `C:/Users/mock/Documents/Terracana/${defaultName}`;
  }

  async pickDirectory(): Promise<string | null> {
    return "C:/Users/mock/Documents/Terracana/export";
  }

  async pickOpenPath(): Promise<string | null> {
    return this.saved[0]?.path ?? null;
  }

  async export(worldId: string, req: ExportRequest, onProgress: (e: ProgressEvent) => void): Promise<ExportResult> {
    this.world(worldId);
    const jobId = this.newJob();
    const started = performance.now();
    for (let i = 1; i <= 20; i++) {
      await sleep(40);
      this.check(jobId);
      onProgress({ jobId, stage: `export:${req.kind}`, fraction: i / 20 });
    }
    const multi: Partial<Record<ExportRequest["kind"], string[]>> = {
      cubeMap: ["px", "nx", "py", "ny", "pz", "nz"].map((f) => `face_${f}.png`),
      splatMaps: ["splat_0.png", "splat_1.png", "manifest.json"],
      terrainTiles: ["0/0/0.png", "1/0/0.png", "1/1/0.png", "tiles.json"],
      historyAnimation: Array.from({ length: 5 }, (_, i) => `frame_${String(i).padStart(4, "0")}.png`),
      dataCsv: ["fields.csv", "manifest.json"],
      stepMapPng: ["", ".svg"],
    };
    const files = multi[req.kind]
      ? multi[req.kind]!.map((f) => (f.startsWith(".") || f === "" ? req.outPath.replace(/\.\w+$/, "") + (f || ".png") : `${req.outPath}/${f}`))
      : [req.outPath];
    return { files, millis: Math.round(performance.now() - started) };
  }

  async listProjects(): Promise<SavedProject[]> {
    return structuredClone(this.saved);
  }

  async saveProject(projectId: string): Promise<SavedProject> {
    const p = this.project(projectId);
    const path = p.savedPath ?? `C:/Users/mock/Documents/Terracana/${p.info.name.replace(/[^\w-]+/g, "_")}.terracana`;
    p.savedPath = path;
    const entry: SavedProject = { id: p.info.id, name: p.info.name, path, modified: new Date().toISOString(), thumbnail: thumbnail(hashString(p.info.config.seed)) };
    this.saved = [entry, ...this.saved.filter((s) => s.path !== path)];
    this.savedRecipes.set(path, await this.recipe(projectId));
    this.persist();
    return entry;
  }

  async openProject(path: string): Promise<ProjectInfo> {
    const recipe = this.savedRecipes.get(path);
    if (!recipe) throw new Error(`no project at ${path}`);
    const info = await this.projectFromRecipe(recipe);
    this.project(info.id).savedPath = path;
    return info;
  }

  async projectVersion(_path: string): Promise<VersionCheck> {
    return { fileVersion: MOCK_VERSION, engineVersion: MOCK_VERSION, relation: "same", unmatchedChronicles: 0 };
  }

  async recipeVersion(_recipe: string): Promise<VersionCheck> {
    return { fileVersion: MOCK_VERSION, engineVersion: MOCK_VERSION, relation: "same", unmatchedChronicles: 0 };
  }

  async deleteProject(path: string): Promise<void> {
    this.saved = this.saved.filter((s) => s.path !== path);
    this.savedRecipes.delete(path);
    this.persist();
  }

  async recipe(projectId: string): Promise<string> {
    const p = this.project(projectId);
    const payload = {
      v: 1,
      name: p.info.name,
      config: p.info.config,
      branches: p.info.branches.map((b) => ({ id: b.id, name: b.name, parent: b.parent, forkMyr: b.forkMyr, endMyr: b.endMyr, config: p.configs.get(b.id) })),
    };
    return `TF1:${toBase64(JSON.stringify(payload))}`;
  }

  async projectFromRecipe(recipe: string): Promise<ProjectInfo> {
    const body = recipe.trim().replace(/^TF1:/, "");
    let payload: { name: string; config: WorldConfig; branches: { id: number; name: string; parent: number | null; forkMyr: number; endMyr: number; config?: WorldConfig }[] };
    try {
      payload = JSON.parse(fromBase64(body));
    } catch {
      throw new Error("invalid recipe string");
    }
    const info = await this.createProject(payload.config, payload.name);
    const p = this.project(info.id);
    const noop = () => {};
    for (const b of payload.branches) {
      if (b.parent == null) {
        await this.simulate(p, this.branch(p, 0), b.endMyr, noop);
      } else {
        const after = await this.forkBranch(info.id, b.parent, b.forkMyr, b.config ?? payload.config, b.name);
        const nb = after.branches[after.branches.length - 1]!;
        await this.simulate(p, this.branch(p, nb.id), b.endMyr, noop);
      }
    }
    return structuredClone(p.info);
  }

  tileUrl(worldId: string, layer: LayerId, _detail?: TileDetail, grid?: TileGrid): string {
    return `mock://${worldId}/${encodeURIComponent(layer)}/{z}/{x}/{y}${tileQuery(undefined, grid)}`;
  }
}
