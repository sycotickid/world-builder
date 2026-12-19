import type { ChronicleEdits, ExportKind } from "@terraforge/engine-api";
import { engine } from "../../engine";
import { errorText } from "../../lib/errors";
import { attempt, runJob } from "../../lib/jobs";
import { invalidateVectors } from "../../lib/vectorCache";
import { getMap } from "../../map/instance";
import { store } from "../../store";
import { KINDS } from "../export/kinds";
import { openFinished, showFrame, snapTime } from "../timeline/actions";
import { chron, locate } from "./state";

let loadToken = 0;

/** Loads the chronicle document and edits of a finished world (no-op if already loaded or
 * loading; a failed load is retried). */
export async function loadChronicle(worldId: string | null): Promise<void> {
  if (!worldId || (chron().worldId === worldId && !chron().error)) return;
  const my = ++loadToken;
  chron().set({ worldId, doc: null, error: null, era: null, selected: null, highlight: null, playing: false, animKyr: null, home: { branchId: store().branchId, timeMyr: store().scrubMyr } });
  try {
    const [doc, edits] = await Promise.all([engine.chronicleDoc(worldId), engine.getChronicleEdits(worldId)]);
    if (my !== loadToken) return;
    chron().set({ doc, edits: edits });
  } catch (e) {
    if (my !== loadToken) return;
    chron().set({ error: errorText(e) });
  }
}

/** Saves edits; renames re-label map vectors, the inspector and exports. */
export async function saveEdits(next: ChronicleEdits): Promise<void> {
  const { worldId } = chron();
  if (!worldId) return;
  const prev = chron().edits;
  chron().set({ edits: next });
  try {
    await engine.saveChronicleEdits(worldId, { renames: next.renames, notes: next.notes, civilizations: next.civilizations });
    // Names regenerated from civilization edits come back from the host.
    const fresh = await engine.getChronicleEdits(worldId);
    const namesChanged = JSON.stringify([prev.renames, prev.derived ?? {}]) !== JSON.stringify([fresh.renames, fresh.derived ?? {}]);
    chron().set({ edits: fresh });
    if (namesChanged) {
      invalidateVectors(worldId);
      chron().set({ namesVersion: chron().namesVersion + 1 });
    }
  } catch (e) {
    chron().set({ edits: prev });
    store().pushToast("error", `Saving chronicle edits: ${errorText(e)}`);
  }
}

/** Flies to an entry and highlights it. */
export function flyToKey(key: string): void {
  const { doc } = chron();
  if (!doc) return;
  const at = locate(doc, key);
  const map = getMap();
  if (!at || !map) return;
  if ("lat" in at) {
    chron().set({ highlight: at });
    map.flyTo({ center: [at.lon, at.lat], zoom: Math.max(4, map.getZoom()), essential: true });
  } else {
    const [a, b, c, d] = at.bbox;
    chron().set({ highlight: null });
    const wrap = (l: number) => ((((l + 180) % 360) + 360) % 360) - 180;
    const w = wrap(b);
    map.fitBounds(
      [
        [w, a],
        [w + (d - b), c],
      ],
      { padding: 40, maxZoom: 6, essential: true },
    );
  }
}

/** Backdrop events open the plate-history timeline at their frame. */
export async function jumpToPlateTime(timeMyr: number): Promise<void> {
  const t = snapTime(timeMyr);
  store().setScrub(t);
  store().setTimelineDock({ open: true });
  await showFrame(t);
}

/** Returns from a plate-history frame to the chronicle's finished world. */
export async function backToWorld(): Promise<void> {
  const { worldId, home } = chron();
  if (worldId && home) await openFinished(worldId, home.branchId, home.timeMyr);
}

/** Markdown / JSON / PDF export of the chronicle with the user's edits. */
export async function exportChronicle(kind: Extract<ExportKind, "chronicle" | "chronicleJson" | "chronicleBook">): Promise<void> {
  const { worldId, doc } = chron();
  if (!worldId) return;
  const meta = KINDS[kind];
  const base = (doc?.title ?? store().project?.name ?? "chronicle").replace(/[^\w-]+/g, "_");
  const path = await attempt("Save dialog", () => engine.pickSavePath(`${base}.${meta.ext}`, [{ name: meta.label, extensions: [meta.ext!] }]));
  if (!path) return;
  const res = await runJob("export", `Export ${meta.label}`, (onP) => engine.export(worldId, { kind, projection: "equirectangular", width: 2048, height: 1024, outPath: path }, onP));
  if (res) store().pushToast("success", `Exported ${meta.label} in ${(res.millis / 1000).toFixed(1)} s`);
}
