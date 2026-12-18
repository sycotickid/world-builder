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


let saveTimer = 0;

/** Debounced persistence of the annotation collection for the current world. */
export function scheduleSave(): void {
  window.clearTimeout(saveTimer);
  saveTimer = window.setTimeout(() => void saveNow(), 800);
}

export async function saveNow(): Promise<boolean> {
  window.clearTimeout(saveTimer);
  const { annotationsWorld, annotations } = store();
  if (!annotationsWorld) return false;
  try {
    await engine.saveAnnotations(annotationsWorld, annotations);
    return true;
  } catch (e) {
    store().pushToast("error", `Saving annotations: ${errorText(e)}`);
    return false;
  }
}

export async function loadAnnotations(worldId: string | null): Promise<void> {
  store().selectAnn(null);
  if (!worldId) {
    store().setAnnotations({ type: "FeatureCollection", features: [] }, null);
    return;
  }
  try {
    const fc = await engine.getAnnotations(worldId);
    if (store().world?.id === worldId) store().setAnnotations(fc?.features ? fc : { type: "FeatureCollection", features: [] }, worldId);
  } catch {
    // Worlds without stored annotations (e.g. history frames) start empty.
    store().setAnnotations({ type: "FeatureCollection", features: [] }, worldId);
  }
}
