import { engine } from "../../engine";
import { errorText } from "../../lib/errors";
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
    const wrapped = ((((lon + 180) % 360) + 360) % 360) - 180;
    const cell = await engine.inspect(world.id, lat, wrapped);
    if (my === token) store().setCell(cell);
  } catch (e) {
    if (my === token) store().setCell(null);
    store().pushToast("error", `Inspect: ${errorText(e)}`);
  }
}
