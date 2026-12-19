import type { ExportRequest } from "@terraforge/engine-api";
import { engine } from "../../engine";
import { safeFileName } from "../../lib/files";
import { attempt, runJob } from "../../lib/jobs";
import { store } from "../../store";
import { frameFor } from "../timeline/actions";
import { KINDS } from "./kinds";

/** Timeline "Export frame": preset the Export tab to a history frame at `t`. */
export function prepareFrameExport(t: number): void {
  const { branchId } = store();
  store().setExport({ kind: "historyFrame", branchId, fromMyr: t, toMyr: t, layer: "plates", outPath: "" });
  store().setExportResult(null);
  store().setTab("export");
}

export async function chooseOutput(): Promise<void> {
  const d = store().exportDraft;
  const meta = KINDS[d.kind];
  const base = safeFileName(store().project?.name ?? "world");
  const path = meta.ext
    ? await attempt("Save dialog", () => engine.pickSavePath(`${base}-${d.kind}.${meta.ext}`, [{ name: meta.label, extensions: [meta.ext!] }]))
    : await attempt("Folder dialog", () => engine.pickDirectory());
  if (path) store().setExport({ outPath: path });
}

/** Strips options that don't apply to the chosen kind. */
export function buildRequest(): ExportRequest {
  const d = store().exportDraft;
  const opts = new Set(KINDS[d.kind].opts);
  const req: ExportRequest = { kind: d.kind, projection: d.kind === "cubeMap" ? "cubeFaces" : d.projection, width: d.width, height: d.height, outPath: d.outPath };
  if (opts.has("layer") && d.layer) req.layer = d.layer;
  if (opts.has("projection") && (req.projection === "orthographic" || req.projection === "azimuthalEquidistant")) {
    req.centerLat = d.centerLat ?? 0;
    req.centerLon = d.centerLon ?? 0;
    if (req.projection === "azimuthalEquidistant") req.radiusDeg = d.radiusDeg ?? 30;
  }
  if ((opts.has("crop") || d.kind === "vectorGeoJson") && d.crop) req.crop = d.crop;
  if (opts.has("heightmap")) {
    req.normalize = !!d.normalize;
    req.includeBathymetry = !!d.includeBathymetry;
  }
  if (opts.has("step")) req.stepM = d.stepM ?? 500;
  if (opts.has("vectors")) req.vectors = d.vectors ?? [];
  if (opts.has("title") && d.title) req.title = d.title;
  if (opts.has("hillshade")) req.hillshade = !!d.hillshade;
  if (opts.has("detail") && d.detailErosion) req.detailErosion = true;
  if (opts.has("history")) {
    req.branchId = d.branchId ?? store().branchId;
    req.fromMyr = d.fromMyr ?? store().scrubMyr;
    if (opts.has("range")) req.toMyr = d.toMyr ?? req.fromMyr;
  }
  return req;
}

export async function runExport(): Promise<void> {
  const req = buildRequest();
  if (!req.outPath) {
    store().pushToast("error", "Choose an output path first.");
    return;
  }
  // History exports render from a frame of the chosen branch/time: register it without touching
  // the map, and export against that frame (never the finished world on display).
  let worldId: string | null;
  if (KINDS[req.kind].opts.includes("history")) {
    const t = req.fromMyr ?? 0;
    const frame = await attempt(`Frame ${t} Myr`, () => frameFor(req.branchId ?? store().branchId, t));
    if (!frame) return;
    worldId = frame.id;
  } else {
    worldId = store().world?.id ?? null;
  }
  if (!worldId) {
    store().pushToast("error", "Nothing to export: no world is loaded.");
    return;
  }
  const id = worldId;
  store().setExportResult(null);
  const res = await runJob("export", `Export ${KINDS[req.kind].label}`, (onP) => engine.export(id, req, onP));
  if (res) {
    store().setExportResult(res);
    store().pushToast("success", `Exported ${res.files.length} file${res.files.length === 1 ? "" : "s"} in ${(res.millis / 1000).toFixed(1)} s`);
  }
}
