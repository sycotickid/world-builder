import type { AddLayerObject, Map as MlMap } from "maplibre-gl";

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
}

export function setVisible(map: MlMap, id: string, visible: boolean): void {
  if (map.getLayer(id)) map.setLayoutProperty(id, "visibility", visible ? "visible" : "none");
}

export function ensureGeoJson(map: MlMap, id: string): void {
  if (!map.getSource(id)) map.addSource(id, { type: "geojson", data: { type: "FeatureCollection", features: [] } });
}

export function setGeoJson(map: MlMap, id: string, data: GeoJSON.FeatureCollection | GeoJSON.Feature): void {
  const src = map.getSource(id);
  if (src && src.type === "geojson") (src as import("maplibre-gl").GeoJSONSource).setData(data);
}
