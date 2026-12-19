import { engine } from "../../engine";
import { errorText } from "../../lib/errors";
import { wrapLon } from "../../lib/geo";
import { store } from "../../store";

let token = 0;

/** Inspects the cell under a map click and opens the Inspector tab. */
export async function inspectAt(lon: number, lat: number): Promise<void> {
  const world = store().world;
  if (!world) {
    store().pushToast("info", "No world on the map yet. Preview plates, scrub the timeline or finish a world first.");
    return;
  }
  const my = ++token;
  store().setCell(store().cell, true);
  if (store().tab !== "inspector") store().setTab("inspector");
  try {
    const cell = await engine.inspect(world.id, lat, wrapLon(lon));
    if (my === token) store().setCell(cell);
  } catch (e) {
    if (my !== token) return;
    store().setCell(null);
    store().pushToast("error", `Inspect: ${errorText(e)}`);
  }
}

/**
 * After the displayed world changes, re-inspects the same spot on the new world (scrubbing keeps
 * the readout), or clears the cell when there is no world. Errors clear it silently.
 */
export async function refreshInspect(): Promise<void> {
  const { world, cell } = store();
  const my = ++token;
  if (!world || !cell) {
    if (cell) store().setCell(null);
    return;
  }
  try {
    const fresh = await engine.inspect(world.id, cell.lat, wrapLon(cell.lon));
    if (my === token && store().world?.id === world.id) store().setCell(fresh);
  } catch {
    if (my === token) store().setCell(null);
  }
}
