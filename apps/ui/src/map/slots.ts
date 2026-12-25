import type { AddLayerObject, GeoJSONSource, Map as MlMap } from "maplibre-gl";
import { shownProjection, toMapData } from "./mapCoords";

/**
 * Layer ordering: base raster → overlay raster → hillshade → fills → lines → symbols.
 * Invisible background layers act as anchors so layers can be added in any order.
 */
export type Slot = "base" | "overlay" | "hillshade" | "fill" | "line" | "symbol";

const ANCHORS: Record<Slot, string> = {
  base: "slot-overlay",
  overlay: "slot-hillshade",
  hillshade: "slot-fill",
  fill: "slot-line",
  line: "slot-symbol",
  symbol: "slot-top",
};

export const SLOT_LAYERS: AddLayerObject[] = ["slot-overlay", "slot-hillshade", "slot-fill", "slot-line", "slot-symbol", "slot-top"].map((id) => ({
  id,
  type: "background",
  layout: { visibility: "none" },
}));

export function addLayerAt(map: MlMap, layer: AddLayerObject, slot: Slot): void {
  if (map.getLayer(layer.id)) return;
  map.addLayer(layer, ANCHORS[slot]);
  if (layer.type === "circle") map.setPaintProperty(layer.id, "circle-pitch-alignment", circleAlignment());
}

/** Circles lie on the globe's surface; on the equirectangular map they face the screen, so its stretch keeps them round. */
const circleAlignment = () => (shownProjection() === "equirectangular" ? "viewport" : "map");

export function setVisible(map: MlMap, id: string, visible: boolean): void {
  if (map.getLayer(id)) map.setLayoutProperty(id, "visibility", visible ? "visible" : "none");
}

/**
 * Sources with long straight lines. MapLibre simplifies those to their two ends and then leaves out
 * some of their pieces at tile borders, so these few points are kept as they are.
 */
const STRAIGHT_LINES = new Set(["v-graticule", "detail-regions", "ann", "draft", "setup"]);

export function ensureGeoJson(map: MlMap, id: string): void {
  if (map.getSource(id)) return;
  map.addSource(id, { type: "geojson", data: { type: "FeatureCollection", features: [] }, ...(STRAIGHT_LINES.has(id) ? { tolerance: 0 } : {}) });
}

type Data = GeoJSON.FeatureCollection | GeoJSON.Feature;

/** What each GeoJSON source shows, in true coordinates. */
const shownData = new WeakMap<MlMap, Map<string, Data>>();

/** Puts `data` (true coordinates) on the map. */
export function setGeoJson(map: MlMap, id: string, data: Data): void {
  const src = map.getSource(id);
  if (src?.type !== "geojson") return;
  let all = shownData.get(map);
  if (!all) shownData.set(map, (all = new Map()));
  all.set(id, data);
  (src as GeoJSONSource).setData(toMapData(data));
}

/** Redraws the overlays after the projection changed. */
export function refreshCoordinates(map: MlMap): void {
  for (const [id, data] of shownData.get(map) ?? []) setGeoJson(map, id, data);
  for (const id of map.getLayersOrder()) if (map.getLayer(id)?.type === "circle") map.setPaintProperty(id, "circle-pitch-alignment", circleAlignment());
}
