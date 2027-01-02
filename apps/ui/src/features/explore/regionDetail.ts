import type { DetailAreaOption, DetailRegion, DetailRegionPlan, ExportKind } from "@terraforge/engine-api";
import { engine, engineKind } from "../../engine";
import { fitBounds } from "../../map/instance";
import { errorText } from "../../lib/errors";
import { store } from "../../store";
import type { Bounds, RegionCandidate } from "../../store/types";
import { exportUsesRelief, KINDS, REGION_MAX_PIXEL_KM } from "../export/kinds";

/** Finest resolution of a high-detail area (km), `worldcore::detail_view::REGION_FINEST_KM`. */
export const REGION_KM = 0.0625;
/** Largest export side (px) "Export this area" presets (the web build holds the file in memory). */
const exportMaxSide = () => (engineKind === "wasm" ? 16384 : 65536);

/** Per cascade level: its resolution (m), the coarsest export pixel (km) that uses it, and the pixel "Export this area" presets. */
const LEVELS = [
  { resM: 4000, maxPixelKm: 2.6, presetPixelKm: 2.5 },
  { resM: 1000, maxPixelKm: 0.9, presetPixelKm: 0.8 },
  { resM: 250, maxPixelKm: 0.35, presetPixelKm: 0.25 },
  { resM: 62.5, maxPixelKm: REGION_MAX_PIXEL_KM, presetPixelKm: REGION_KM },
];

/** The level a resolution (m) belongs to. */
function levelOf(resM: number) {
  return LEVELS.find((level) => resM >= level.resM * 0.75) ?? LEVELS[LEVELS.length - 1]!;
}

/** The coarsest export pixel (km) that uses detail of a resolution (m). */
export function maxPixelKm(resM: number): number {
  return levelOf(resM).maxPixelKm;
}

/** Resolution (m) an export solves by itself at a pixel size, outside high-detail areas (the web stops at 1 km). */
export function exportOwnResM(pixelKm: number): number {
  const own = LEVELS.slice(0, engineKind === "wasm" ? 2 : 3);
  return (own.filter((level) => pixelKm <= level.maxPixelKm).pop() ?? own[0]!).resM;
}

/** Whether the engine can generate high-detail regions. */
export function regionsSupported(): boolean {
  return typeof engine.detailRegionGenerate === "function" && typeof engine.detailRegionPlan === "function";
}

/** Whether the engine can pause high-detail regions. */
export function regionPauseSupported(): boolean {
  return typeof engine.detailRegionPause === "function";
}

/** Longitude in [-180, 180). */
export function wrapLon(lon: number): number {
  return ((((lon + 180) % 360) + 360) % 360) - 180;
}

const round = (v: number, digits: number) => Math.round(v * 10 ** digits) / 10 ** digits;

/**
 * `[west, south, east, north]` with west in [-180, 180) and east = west + the box's width, so a
 * box across the antimeridian keeps its width (east may exceed 180; the engine accepts both forms).
 */
export function normalizeBounds([w, s, e, n]: Bounds, digits = 4): Bounds {
  let span = e - w;
  if (span < 0) span += 360;
  span = Math.min(360, span);
  const west = round(wrapLon(w), digits);
  return [west, round(Math.max(-89.9, Math.min(s, n)), digits), round(west + span, digits), round(Math.min(89.9, Math.max(s, n)), digits)];
}

/**
 * `[west, south, east, north]` of two corner positions (lon, lat), in either order. Corners more
 * than 180° apart in longitude are the two sides of the antimeridian.
 */
export function boundsOf(a: [number, number], b: [number, number]): Bounds {
  let west = Math.min(a[0], b[0]);
  let east = Math.max(a[0], b[0]);
  if (east - west > 180) [west, east] = [east, west + 360];
  return normalizeBounds([west, Math.min(a[1], b[1]), east, Math.max(a[1], b[1])]);
}

/** Ground size (km) of a box: width along its widest parallel, and height. */
export function boxSizeKm([w, s, e, n]: Bounds, radiusKm: number): { widthKm: number; heightKm: number } {
  const kmPerDeg = (Math.PI * radiusKm) / 180;
  const widest = s <= 0 && n >= 0 ? 0 : Math.min(Math.abs(s), Math.abs(n));
  const span = e < w ? e + 360 - w : e - w;
  return { widthKm: span * kmPerDeg * Math.cos((widest * Math.PI) / 180), heightKm: (n - s) * kmPerDeg };
}

/** Whether (lon, lat) lies in a box (longitudes modulo 360°). */
function inside([w, s, e, n]: Bounds, lon: number, lat: number): boolean {
  if (lat < s || lat > n) return false;
  const east = e < w ? e + 360 : e;
  return [-360, 0, 360].some((shift) => lon + shift >= w && lon + shift <= east);
}

/** Share of `area` (sampled on a grid) inside any of `regions`. */
export function coveredShare(regions: DetailRegion[], area: Bounds): number {
  if (!regions.length) return 0;
  const [w, s, e, n] = area;
  const east = e < w ? e + 360 : e;
  const k = 24;
  let hit = 0;
  for (let i = 0; i < k; i++) {
    for (let j = 0; j < k; j++) {
      const lon = w + ((east - w) * (j + 0.5)) / k;
      const lat = s + ((n - s) * (i + 0.5)) / k;
      if (regions.some((r) => inside(r.bounds, lon, lat))) hit++;
    }
  }
  return hit / (k * k);
}

/** High-detail state of an area of the current world: ready share, and areas still solving over it. */
export function areaDetail(regions: DetailRegion[], worldId: string | undefined, area: Bounds | null): { ready: number; solving: DetailRegion[] } {
  if (!worldId || !area) return { ready: 0, solving: [] };
  const mine = regions.filter((r) => r.worldId === worldId);
  const ready = coveredShare(
    mine.filter((r) => r.state === "ready"),
    area,
  );
  const solving = mine.filter((r) => (r.state === "queued" || r.state === "solving") && coveredShare([r], area) > 0);
  return { ready, solving };
}

/** Asks the engine what high detail for `bounds` would take; the panel shows the answer for confirmation. */
export async function proposeRegion(bounds: Bounds): Promise<void> {
  const s = store();
  const worldId = s.world?.id;
  if (!worldId || !engine.detailRegionPlan) return;
  s.setMap({ regionCandidate: { bounds, plan: null, error: null } });
  try {
    const plan = await engine.detailRegionPlan(worldId, bounds);
    if (store().regionCandidate?.bounds !== bounds) return;
    store().setMap({ regionCandidate: { bounds, plan, error: null } });
  } catch (e) {
    if (store().regionCandidate?.bounds !== bounds) return;
    store().setMap({ regionCandidate: { bounds, plan: null, error: errorText(e) } });
  }
}

export function discardCandidate(): void {
  store().setMap({ regionCandidate: null });
}

/** Starts solving the proposed area (once: a second press while the engine starts it is ignored). */
export async function generateCandidate(): Promise<DetailRegion | null> {
  const s = store();
  const candidate = s.regionCandidate;
  const worldId = s.world?.id;
  if (!candidate || candidate.generating || !worldId || !engine.detailRegionGenerate) return null;
  s.setMap({ regionCandidate: { ...candidate, generating: true } });
  try {
    const level = chosenOption(candidate)?.level;
    const region = await (level === undefined ? engine.detailRegionGenerate(worldId, candidate.bounds) : engine.detailRegionGenerate(worldId, candidate.bounds, level));
    const now = store();
    now.setMap({
      regionCandidate: null,
      detailRegions: [...now.detailRegions.filter((r) => r.id !== region.id), region],
    });
    void refreshRegions();
    for (const old of now.detailRegions.filter((r) => (r.state === "failed" || r.state === "outdated") && r.worldId === worldId && sameBounds(r.bounds, candidate.bounds))) void removeRegion(old.id);
    return region;
  } catch (e) {
    store().setMap({ regionCandidate: { ...candidate, generating: false, error: errorText(e) } });
    return null;
  }
}

/** Plans and immediately generates high detail for `bounds` (export dialog). */
export async function generateRegion(bounds: Bounds): Promise<DetailRegion | null> {
  await proposeRegion(bounds);
  const c = store().regionCandidate;
  if (!c?.plan || c.plan.refused) return null;
  return generateCandidate();
}

const sameBounds = (a: Bounds, b: Bounds) => a.every((v, i) => v === b[i]);

/** The option the proposed area would be generated with. */
export function chosenOption(candidate: RegionCandidate): DetailAreaOption | undefined {
  const level = candidate.level ?? candidate.plan?.level;
  return candidate.plan?.options.find((option) => option.level === level);
}

export function chooseLevel(level: number): void {
  const s = store();
  if (s.regionCandidate) s.setMap({ regionCandidate: { ...s.regionCandidate, level } });
}

/** Proposes the rugged or high land closest to a flat area instead, and shows it. */
export function proposeNearest(plan: DetailRegionPlan): void {
  if (!plan.nearest) return;
  fitBounds(plan.nearest.bounds);
  void proposeRegion(plan.nearest.bounds);
}

/** Plans a failed, outdated or dropped area again over the same bounds; generating it replaces the failed row. */
export function generateAgain(region: DetailRegion): Promise<void> {
  return proposeRegion(region.bounds);
}

/** Pauses or resumes an area. */
export async function pauseRegion(id: number, paused: boolean): Promise<void> {
  try {
    await engine.detailRegionPause?.(id, paused);
  } catch (e) {
    store().pushToast("error", `Couldn't ${paused ? "pause" : "resume"} the high-detail area: ${errorText(e)}`);
  }
  await refreshRegions();
}

/** Cancels (if still solving) and removes a region. */
export async function removeRegion(id: number): Promise<void> {
  try {
    await engine.detailRegionRemove?.(id);
  } catch (e) {
    store().pushToast("error", `Couldn't remove the high-detail area: ${errorText(e)}`);
  }
  const s = store();
  s.setMap({ detailRegions: s.detailRegions.filter((r) => r.id !== id) });
}

/** Re-reads the regions from the engine. */
export async function refreshRegions(): Promise<void> {
  if (!engine.detailStatus) return;
  try {
    const st = await engine.detailStatus();
    setRegions(st.regions ?? []);
  } catch {
    // engine busy or gone; the next status poll retries
  }
}

/** Stores the engine's regions when they changed. */
export function setRegions(regions: DetailRegion[]): void {
  const s = store();
  if (JSON.stringify(s.detailRegions) !== JSON.stringify(regions)) s.setMap({ detailRegions: regions });
}

/**
 * Export size (px) that shows all detail of a resolution (m) over `bounds`, measured at its center
 * like the export dialog's pixel size, and capped at the largest side.
 */
export function regionExportSize([w, s, e, n]: Bounds, radiusKm: number, resM = REGION_KM * 1000, maxSide = exportMaxSide()): { width: number; height: number } {
  const kmPerDeg = (Math.PI * radiusKm) / 180;
  const span = e < w ? e + 360 - w : e - w;
  const pixelKm = levelOf(resM).presetPixelKm;
  const widthPx = (span * kmPerDeg * Math.cos((((s + n) / 2) * Math.PI) / 180)) / pixelKm;
  const heightPx = ((n - s) * kmPerDeg) / pixelKm;
  const scale = Math.min(1, maxSide / Math.max(widthPx, heightPx));
  return { width: Math.max(16, Math.ceil(widthPx * scale)), height: Math.max(16, Math.ceil(heightPx * scale)) };
}

/** Radius (km) of the world on the map; exports and sizes of areas are measured on it. */
export function worldRadiusKm(): number {
  const world = store().world;
  if (!world) throw new Error("No world is open.");
  return world.radiusKm;
}

/**
 * "Export this area": the Export tab with the area as the crop, detail erosion on and pixels that suit
 * the area's resolution. Keeps the chosen kind if it uses detail relief, else a 16-bit PNG heightmap.
 */
export function exportRegion(region: DetailRegion, bounds: Bounds = region.bounds): void {
  const s = store();
  const current = s.exportDraft.kind;
  const kind: ExportKind = KINDS[current].opts.includes("detail") ? current : "heightmapPng16";
  const croppable = s.exportDraft.projection === "equirectangular" || s.exportDraft.projection === "mercator";
  s.setExport({
    kind,
    projection: croppable ? s.exportDraft.projection : "equirectangular",
    crop: bounds,
    detailErosion: true,
    ...(exportUsesRelief({ ...s.exportDraft, kind }) ? {} : { hillshade: true }),
    ...regionExportSize(bounds, worldRadiusKm(), region.resM),
    outPath: kind === current ? s.exportDraft.outPath : "",
  });
  s.setExportResult(null);
  s.setTab("export");
}

/** Whether a box crosses the 180° meridian (export crops cannot). */
export function crossesAntimeridian([west, , east]: Bounds): boolean {
  return east > 180 || east < west;
}

/** A box as export crops: itself, or its parts west and east of the 180° meridian. */
export function exportParts(bounds: Bounds): { label: string; bounds: Bounds }[] {
  if (!crossesAntimeridian(bounds)) return [{ label: "", bounds }];
  const [west, , east] = normalizeBounds(bounds);
  const [, south, , north] = bounds;
  return [
    { label: "west of 180°", bounds: [west, south, 180, north] },
    { label: "east of 180°", bounds: [-180, south, round(east - 360, 4), north] },
  ];
}

export function formatDuration(seconds: number): string {
  if (seconds < 90) return `${Math.max(1, Math.round(seconds))} s`;
  if (seconds < 5400) return `${Math.round(seconds / 60)} min`;
  if (seconds < 36_000) return `${(seconds / 3600).toFixed(1)} h`;
  if (seconds < 172_800) return `${Math.round(seconds / 3600)} h`;
  return `${(seconds / 86_400).toFixed(1)} days`;
}

/** A distance or side in whole kilometers, with thousands separators. */
export const formatKm = (km: number) => Math.round(km).toLocaleString("en-US");

export function formatBytes(bytes: number): string {
  const mb = bytes / (1 << 20);
  return mb < 1000 ? `${Math.round(mb)} MB` : `${(mb / 1024).toFixed(1)} GB`;
}

/** What generating one resolution takes ("about 2.1 h, 3.7 GB on disk"). */
export function optionCost(option: Pick<DetailAreaOption, "patches" | "estimateSeconds" | "bytes" | "stored">): string {
  const place = option.stored && engineKind !== "wasm" ? " on disk" : "";
  const solve = option.patches.reduce((a, b) => a + b, 0);
  return `${solve === 0 ? "already solved" : `about ${formatDuration(option.estimateSeconds)}`}, ${formatBytes(option.bytes)}${place}`;
}

/** One-line summary of a plan (at one of its options; default: the suggested one) for the confirmation row. */
export function planSummary(plan: DetailRegionPlan, option: Pick<DetailAreaOption, "resM" | "patches" | "estimateSeconds" | "bytes" | "stored"> = plan): string {
  const size = `${formatKm(plan.widthKm)} × ${formatKm(plan.heightKm)} km at ${resolutionText(option.resM / 1000)}`;
  const solve = option.patches.reduce((a, b) => a + b, 0);
  const benefit = ` ${benefitText(plan.benefit)}`;
  if (solve === 0) return `${size}: already solved, ready at once.${benefit}`;
  return `${size}: ${solve} patch${solve === 1 ? "" : "es"} to solve, ${optionCost(option)}.${benefit}`;
}

/** Share of an area below which its plan warns that high detail changes little of it. */
export const LOW_BENEFIT = 0.3;

/**
 * How much of an area's relief detail erosion reshapes, said of `subject`: the mean detail-erosion
 * weight over the area (`RegionPlan.benefit`, the measure export reports use too).
 */
export function benefitText(benefit: number, subject = "it"): string {
  const pct = benefit < 0.005 ? "less than 1" : `about ${Math.round(benefit * 100)}`;
  if (benefit >= 0.995) return `Detail erosion reshapes all of ${subject}: it is rugged or high land throughout.`;
  if (benefit < LOW_BENEFIT) return `Detail erosion reshapes only ${pct}% of ${subject}: it changes rugged and high land only, and low land and water keep their plain surface.`;
  return `Detail erosion reshapes ${pct}% of ${subject}; low land and water keep their plain surface.`;
}

/** Text for a resolution in km ("62.5 m", "250 m", "1 km"). */
export function resolutionText(km: number): string {
  return km >= 1 ? `${km} km` : `${Math.round(km * 10000) / 10} m`;
}
