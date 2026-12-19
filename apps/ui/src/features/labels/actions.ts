import { engine } from "../../engine";
import { ANN_COLORS, type AnnProps, type AnnType, type LabelOverride, newId, overrideOf, translateGeometry } from "../../lib/annotations";
import { errorText } from "../../lib/errors";
import { store } from "../../store";

type Pos = [number, number];

function nextColor(): string {
  return ANN_COLORS[store().annotations.features.length % ANN_COLORS.length]!;
}

function add(annType: AnnType, geometry: GeoJSON.Geometry, name: string): void {
  const props: AnnProps = { id: newId(), annType, name, color: nextColor(), style: "solid", size: annType === "text" ? 5 : annType === "pin" ? 4 : 2 };
  store().editAnnotations((fs) => [...fs, { type: "Feature", geometry, properties: { ...props } }]);
  store().selectAnn(props.id);
}

export function addPoint(annType: "pin" | "text", pos: Pos): void {
  const n = store().annotations.features.filter((f) => f.properties?.["annType"] === annType).length + 1;
  add(annType, { type: "Point", coordinates: pos }, annType === "pin" ? `Pin ${n}` : `Label ${n}`);
}

/** Commits the line/polygon being drawn. */
export function finishDraft(): void {
  const { tool, draft } = store();
  if (tool === "line" && draft.length >= 2) add("line", { type: "LineString", coordinates: draft }, "Line");
  else if (tool === "polygon" && draft.length >= 3) add("polygon", { type: "Polygon", coordinates: [[...draft, draft[0]!]] }, "Area");
  store().setDraft([]);
}

export function moveSelectedTo(pos: Pos): void {
  const { selectedAnn, selectedLabel } = store();
  if (selectedAnn) {
    store().editAnnotations((fs) =>
      fs.map((f) => (f.properties?.["id"] === selectedAnn && f.geometry ? { ...f, geometry: translateGeometry(f.geometry, pos) } : f)),
    );
  } else if (selectedLabel) {
    setLabelOverride(selectedLabel, { moved: true }, pos);
  } else {
    store().pushToast("info", "Select an annotation or auto label first, then click where it should go.");
  }
}

/** Creates or updates the override feature for an auto label. */
export function setLabelOverride(key: string, patch: Partial<LabelOverride>, pos?: Pos): void {
  store().editAnnotations((fs) => {
    const i = fs.findIndex((f) => overrideOf(f)?.key === key);
    const prev = i >= 0 ? fs[i]! : null;
    const o: LabelOverride = { ...(prev ? overrideOf(prev) : null), ...patch, key };
    const geometry: GeoJSON.Geometry | null = pos ? { type: "Point", coordinates: pos } : (prev?.geometry ?? null);
    const f: GeoJSON.Feature = { type: "Feature", geometry: geometry as GeoJSON.Geometry, properties: { id: prev?.properties?.["id"] ?? newId("o"), override: o } };
    const empty = !o.hidden && o.text === undefined && !o.moved;
    if (i >= 0) return empty ? fs.filter((_, j) => j !== i) : fs.map((x, j) => (j === i ? f : x));
    return empty ? fs : [...fs, f];
  });
}

export function clearLabelOverride(key: string): void {
  store().editAnnotations((fs) => fs.filter((f) => overrideOf(f)?.key !== key));
}

const EMPTY: GeoJSON.FeatureCollection = { type: "FeatureCollection", features: [] };

let saveTimer: ReturnType<typeof setTimeout> | undefined;
/** Edits waiting for the debounce, captured with the world they belong to. */
let pendingSave: { worldId: string; fc: GeoJSON.FeatureCollection } | null = null;
let loadToken = 0;

/**
 * Debounced persistence of the annotation collection. The world id and collection are captured
 * now, so a world switch inside the debounce window still saves them to the right world.
 */
export function scheduleSave(): void {
  const { annotationsWorld, annotations } = store();
  if (!annotationsWorld) return;
  pendingSave = { worldId: annotationsWorld, fc: annotations };
  clearTimeout(saveTimer);
  saveTimer = setTimeout(() => void flushSave(), 800);
}

/** Writes debounced edits immediately (world switch, app close). */
export async function flushSave(): Promise<boolean> {
  clearTimeout(saveTimer);
  const p = pendingSave;
  pendingSave = null;
  if (!p) return true;
  return write(p.worldId, p.fc);
}

/** Drops debounced edits without writing them (their world no longer exists in the engine). */
export function discardPendingSave(): void {
  clearTimeout(saveTimer);
  pendingSave = null;
}

/** Saves the current world's annotations now (the Save button). */
export async function saveNow(): Promise<boolean> {
  clearTimeout(saveTimer);
  pendingSave = null;
  const { annotationsWorld, annotations } = store();
  if (!annotationsWorld) return false;
  return write(annotationsWorld, annotations);
}

async function write(worldId: string, fc: GeoJSON.FeatureCollection): Promise<boolean> {
  try {
    await engine.saveAnnotations(worldId, fc);
    return true;
  } catch (e) {
    store().pushToast("error", `Saving annotations: ${errorText(e)}`);
    return false;
  }
}

/**
 * Loads the annotations of `worldId` (null: none). Until they arrive the collection is empty and not
 * bound to any world, so nothing is saved under the wrong id; results for a world that is no
 * longer displayed, or for a superseded request, are dropped.
 */
export async function loadAnnotations(worldId: string | null): Promise<void> {
  const my = ++loadToken;
  store().selectAnn(null);
  store().setAnnotations(EMPTY, null);
  if (!worldId) return;
  let fc = EMPTY;
  try {
    const got = await engine.getAnnotations(worldId);
    if (got?.features) fc = got;
  } catch {
    // Worlds without stored annotations start empty.
  }
  if (my !== loadToken || store().world?.id !== worldId) return;
  store().setAnnotations(fc, worldId);
}
