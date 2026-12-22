import type { DetailRegion, DetailRegionPlan } from "@terraforge/engine-api";
import { engine } from "../../engine";
import { errorText } from "../../lib/errors";
import { store } from "../../store";
import type { Bounds } from "../../store/types";

/** Whether the engine can generate high-detail regions. */
export function regionsSupported(): boolean {
  return typeof engine.detailRegionGenerate === "function" && typeof engine.detailRegionPlan === "function";
}

/** `[west, south, east, north]` of two corner positions (lon, lat). */
export function boundsOf(a: [number, number], b: [number, number]): Bounds {
  const r = (v: number) => Math.round(v * 10000) / 10000;
  return [r(Math.min(a[0], b[0])), r(Math.max(-89.9, Math.min(a[1], b[1]))), r(Math.max(a[0], b[0])), r(Math.min(89.9, Math.max(a[1], b[1])))];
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

/** Starts solving the proposed area. */
export async function generateCandidate(): Promise<DetailRegion | null> {
  const s = store();
  const candidate = s.regionCandidate;
  const worldId = s.world?.id;
  if (!candidate || !worldId || !engine.detailRegionGenerate) return null;
  try {
    const region = await engine.detailRegionGenerate(worldId, candidate.bounds);
    const now = store();
    now.setMap({
      regionCandidate: null,
      detailRegions: [...now.detailRegions.filter((r) => r.id !== region.id), region],
    });
    void refreshRegions();
    return region;
  } catch (e) {
    store().setMap({ regionCandidate: { ...candidate, error: errorText(e) } });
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
    // engine busy or gone; the map's status poll retries
  }
}

/** Stores the engine's regions when they changed. */
export function setRegions(regions: DetailRegion[]): void {
  const s = store();
  if (JSON.stringify(s.detailRegions) !== JSON.stringify(regions)) s.setMap({ detailRegions: regions });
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
  if (solve === 0) return `${size}: already solved, ready at once.`;
  const mb = Math.round(plan.bytes / (1 << 20));
  return `${size}: ${solve} patch${solve === 1 ? "" : "es"} to solve, about ${formatDuration(plan.estimateSeconds)}, ${mb} MB.`;
}

/** Region of the current world containing `bounds` (or null). */
export function regionCovering(regions: DetailRegion[], worldId: string | undefined, bounds: Bounds | undefined): DetailRegion | null {
  if (!worldId || !bounds) return null;
  return (
    regions.find(
      (r) => r.worldId === worldId && r.bounds[0] <= bounds[0] + 1e-6 && r.bounds[1] <= bounds[1] + 1e-6 && r.bounds[2] >= bounds[2] - 1e-6 && r.bounds[3] >= bounds[3] - 1e-6,
    ) ?? null
  );
}
