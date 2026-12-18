/**
 * User annotations live in one GeoJSON FeatureCollection per world (`engine.saveAnnotations`).
 *
 * - Drawn features: `properties = { id, annType, name, color, style, size }`.
 * - Auto-label overrides: `properties = { id, override: { key, hidden?, text?, moved? } }` with a
 *   Point geometry at the label's (possibly moved) position.
 */

export type AnnType = "pin" | "text" | "line" | "polygon";
export type AnnStyle = "solid" | "dashed" | "dotted";

export interface AnnProps {
  id: string;
  annType: AnnType;
  name: string;
  color: string;
  style: AnnStyle;
  size: number;
}

export interface LabelOverride {
  key: string;
  hidden?: boolean;
  text?: string;
  moved?: boolean;
}

export const ANN_COLORS = ["#ffd166", "#ef476f", "#06d6a0", "#4cc9f0", "#f8f9fa", "#c77dff", "#ff8c42"];

export function newId(prefix = "a"): string {
  return `${prefix}-${Date.now().toString(36)}-${Math.floor(Math.random() * 1e6).toString(36)}`;
}

export function annProps(f: GeoJSON.Feature): AnnProps | null {
  const p = f.properties;
  if (!p || p["override"] || typeof p["id"] !== "string" || typeof p["annType"] !== "string") return null;
  return p as unknown as AnnProps;
}

export function overrideOf(f: GeoJSON.Feature): LabelOverride | null {
  const o = f.properties?.["override"] as LabelOverride | undefined;
  return o && typeof o.key === "string" ? o : null;
}

/** Stable identity for an auto label: `id` property if the engine provides one, else kind + text. */
export function labelKey(f: GeoJSON.Feature): string {
  const p = f.properties ?? {};
  if (p["id"] != null) return String(p["id"]);
  return `${String(p["kind"] ?? "label")}:${String(p["text"] ?? "")}`;
}

/** Applies hide/rename/move overrides to the engine's auto labels. */
export function applyOverrides(labels: GeoJSON.FeatureCollection, annotations: GeoJSON.FeatureCollection): GeoJSON.FeatureCollection {
  const overrides = new Map<string, { o: LabelOverride; geom: GeoJSON.Geometry | null }>();
  for (const f of annotations.features) {
    const o = overrideOf(f);
    if (o) overrides.set(o.key, { o, geom: f.geometry });
  }
  const features: GeoJSON.Feature[] = [];
  for (const f of labels.features) {
    const key = labelKey(f);
    const ov = overrides.get(key);
    if (ov?.o.hidden) continue;
    features.push({
      ...f,
      geometry: ov?.o.moved && ov.geom ? ov.geom : f.geometry,
      properties: { ...f.properties, key, text: ov?.o.text ?? f.properties?.["text"] },
    });
  }
  return { type: "FeatureCollection", features };
}

export function featurePoints(g: GeoJSON.Geometry | null): [number, number][] {
  if (!g) return [];
  switch (g.type) {
    case "Point":
      return [g.coordinates as [number, number]];
    case "LineString":
    case "MultiPoint":
      return g.coordinates as [number, number][];
    case "Polygon":
      return (g.coordinates[0] ?? []) as [number, number][];
    default:
      return [];
  }
}

/** Translates any simple geometry so that its first vertex / centroid lands at `to`. */
export function translateGeometry(g: GeoJSON.Geometry, to: [number, number]): GeoJSON.Geometry {
  const pts = featurePoints(g);
  if (!pts.length) return g;
  const c = g.type === "Point" ? pts[0]! : pts.reduce((a, p) => [a[0] + p[0] / pts.length, a[1] + p[1] / pts.length] as [number, number], [0, 0]);
  const dx = to[0] - c[0];
  const dy = to[1] - c[1];
  const mv = (p: GeoJSON.Position): [number, number] => [p[0]! + dx, Math.max(-89.9, Math.min(89.9, p[1]! + dy))];
  switch (g.type) {
    case "Point":
      return { type: "Point", coordinates: mv(g.coordinates) };
    case "LineString":
      return { type: "LineString", coordinates: g.coordinates.map(mv) };
    case "Polygon":
      return { type: "Polygon", coordinates: g.coordinates.map((r) => r.map(mv)) };
    default:
      return g;
  }
}
