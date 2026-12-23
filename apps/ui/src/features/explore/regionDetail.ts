import type { DetailRegion, DetailRegionPlan, ExportKind } from "@terraforge/engine-api";
import { engine } from "../../engine";
import { errorText } from "../../lib/errors";
import { store } from "../../store";
import type { Bounds } from "../../store/types";
import { exportUsesRelief, KINDS } from "../export/kinds";

/** Finest resolution of a high-detail area (km), `worldcore::detail_view::REGION_FINEST_KM`. */
export const REGION_KM = 0.0625;
/** Largest export side (px) "Export this area" presets. */
const EXPORT_MAX_SIDE = 8192;

/** Whether the engine can generate high-detail regions. */
export function regionsSupported(): boolean {
  return typeof engine.detailRegionGenerate === "function" && typeof engine.detailRegionPlan === "function";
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
    const region = await engine.detailRegionGenerate(worldId, candidate.bounds);
    const now = store();
    now.setMap({
      regionCandidate: null,
      detailRegions: [...now.detailRegions.filter((r) => r.id !== region.id), region],
    });
    void refreshRegions();
    for (const old of now.detailRegions.filter((r) => r.state === "failed" && r.worldId === worldId && sameBounds(r.bounds, candidate.bounds))) void removeRegion(old.id);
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

/** Plans a failed or dropped area again over the same bounds; generating it replaces the failed row. */
export function generateAgain(region: DetailRegion): Promise<void> {
  return proposeRegion(region.bounds);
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
 * Export size (px) that puts one pixel on one 62.5 m cell of `bounds` at its centre (where the
 * export dialog measures pixel size), capped at 8192 per side.
 */
export function regionExportSize([w, s, e, n]: Bounds, radiusKm: number): { width: number; height: number } {
  const kmPerDeg = (Math.PI * radiusKm) / 180;
  const span = e < w ? e + 360 - w : e - w;
  const widthPx = (span * kmPerDeg * Math.cos((((s + n) / 2) * Math.PI) / 180)) / REGION_KM;
  const heightPx = ((n - s) * kmPerDeg) / REGION_KM;
  const scale = Math.min(1, EXPORT_MAX_SIDE / Math.max(widthPx, heightPx));
  return { width: Math.max(16, Math.ceil(widthPx * scale)), height: Math.max(16, Math.ceil(heightPx * scale)) };
}

/** Radius (km) of the world on the map; exports and sizes of areas are measured on it. */
export function worldRadiusKm(): number {
  const world = store().world;
  if (!world) throw new Error("No world is open.");
  return world.radiusKm;
}

/**
 * "Export this area": the Export tab with the area as the crop, detail erosion on and one pixel per
 * 62.5 m cell. Keeps the chosen kind if it uses detail relief, else a 16-bit PNG heightmap.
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
    ...regionExportSize(bounds, worldRadiusKm()),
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
  const [west, south, east, north] = normalizeBounds(bounds);
  return [
    { label: "west of 180°", bounds: [west, south, 180, north] },
    { label: "east of 180°", bounds: [-180, south, round(east - 360, 4), north] },
  ];
}

export function formatDuration(seconds: number): string {
  if (seconds < 90) return `${Math.max(1, Math.round(seconds))} s`;
  if (seconds < 5400) return `${Math.round(seconds / 60)} min`;
  return `${(seconds / 3600).toFixed(1)} h`;
}

/** One-line summary of a plan for the confirmation row. */
export function planSummary(plan: DetailRegionPlan): string {
  const size = `${Math.round(plan.widthKm)} × ${Math.round(plan.heightKm)} km at ${plan.resM} m`;
  const solve = plan.patches.reduce((a, b) => a + b, 0);
  const benefit = ` ${benefitText(plan.benefit, "it", plan.lowland)}`;
  if (solve === 0) return `${size}: already solved, ready at once.${benefit}`;
  const mb = Math.round(plan.bytes / (1 << 20));
  return `${size}: ${solve} patch${solve === 1 ? "" : "es"} to solve, about ${formatDuration(plan.estimateSeconds)}, ${mb} MB.${benefit}`;
}

/** Share of an area below which its plan warns that high detail changes little of it. */
export const LOW_BENEFIT = 0.3;

/** Share of an area high detail reshapes: detail erosion and the lowland layer together. */
export function totalBenefit(area: { benefit: number; lowland?: number }): number {
  return area.benefit + (area.lowland ?? 0);
}

/**
 * How much of an area's relief high detail reshapes, said of `subject`: the mean detail-erosion
 * weight over the area (`RegionPlan.benefit`, the measure export reports use too) and the lowland
 * layer's share (`RegionPlan.lowland`).
 */
export function benefitText(benefit: number, subject = "it", lowland = 0): string {
  if (lowland > 0) return lowlandBenefitText(benefit, lowland, subject);
  const pct = Math.max(1, Math.round(benefit * 100));
  if (benefit >= 0.995) return `Detail erosion reshapes all of ${subject}: it is rugged land throughout.`;
  if (benefit < LOW_BENEFIT) return `Detail erosion reshapes only about ${pct}% of ${subject}: it changes rugged land only, and low land and water keep their plain surface.`;
  return `Detail erosion reshapes about ${pct}% of ${subject}; low land and water keep their plain surface.`;
}

function lowlandBenefitText(benefit: number, lowland: number, subject: string): string {
  const pct = (share: number) => `${Math.max(1, Math.round(share * 100))}%`;
  const total = benefit + lowland;
  const parts = [benefit > 0 ? `detail erosion on rugged land about ${pct(benefit)}` : null, `valleys and floodplains on lower land about ${pct(lowland)}`].filter(Boolean).join(", ");
  const rest = total >= 0.995 ? "" : "; water and flat land keep their plain surface";
  return `High detail reshapes about ${pct(total)} of ${subject} (${parts})${rest}.`;
}

/** Text for a resolution in km ("62.5 m", "250 m", "1 km"). */
export function resolutionText(km: number): string {
  return km >= 1 ? `${km} km` : `${Math.round(km * 10000) / 10} m`;
}
