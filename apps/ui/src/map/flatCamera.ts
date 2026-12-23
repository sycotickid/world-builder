/** Switches the map between the globe and the 2D maps, and keeps the 2D maps' camera in bounds. */
import type { Map as MlMap } from "maplibre-gl";
import { fullZoom, limitView, type MapProjection, maxTilt, rowStretch, type Size, wholeGlobeZoom } from "./flatMaps";
import { dropOtherGrids } from "./buffered";
import { fromMap, isFlat, setShownProjection, shownProjection, tileGrid, toMap } from "./mapCoords";
import { refreshCoordinates } from "./slots";
import { installStretch } from "./stretch";

export const MAX_TILT = 80;
/** MapLibre's lowest zoom. */
const MIN_ZOOM = -2;
/** Zoom difference that still counts as fully zoomed out. */
const FULL_SLACK = 0.005;

const sizeOf = (map: MlMap): Size => {
  const box = map.getContainer();
  return { width: box.clientWidth, height: box.clientHeight };
};

const lowestZoom = (size: Size) => Math.max(MIN_ZOOM, fullZoom(size));

/** Shows `projection`, keeping the place in view. Returns a function that stops following the map. */
export function applyProjection(map: MlMap, projection: MapProjection, sizeBefore: Size | null): () => void {
  map.stop();
  const before = shownProjection();
  const center = fromMap(map.getCenter());
  const zoomBefore = map.getZoom();
  const wasFull = sizeBefore !== null && zoomBefore <= (isFlat(before) ? fullZoom(sizeBefore) : wholeGlobeZoom(sizeBefore)) + FULL_SLACK;

  setShownProjection(projection);
  if (tileGrid(before) !== tileGrid(projection)) {
    dropOtherGrids(map, tileGrid(projection));
    refreshCoordinates(map);
  }

  if (!isFlat(projection)) {
    map.setMinZoom(null);
    map.setMaxPitch(MAX_TILT);
    map.setTransformConstrain(null);
    map.setProjection({ type: "globe" });
    map.resize();
    map.jumpTo({ center: toMap(center), zoom: wasFull && isFlat(before) ? wholeGlobeZoom(sizeOf(map)) : zoomBefore });
    return () => undefined;
  }

  // A turned view is held closer than asked for; the asked zoom comes back as the view turns back.
  let asked = 0;
  let given: number | null = null;
  const limit: NonNullable<Parameters<MlMap["setTransformConstrain"]>[0]> = (at, zoom) => {
    const wanted = zoom ?? map.getZoom();
    if (wanted !== given) asked = wanted;
    const view = limitView(projection, sizeOf(map), at.lat, Math.min(asked, map.getMaxZoom()), map.getBearing());
    given = view.zoom;
    const allowed = map.getCenter();
    allowed.lng = at.lng;
    allowed.lat = view.mapLat;
    return { center: allowed, zoom: view.zoom };
  };
  let full = fullZoom(sizeOf(map));
  const limitTilt = () => map.setMaxPitch(Math.floor(maxTilt(sizeOf(map), map.getZoom(), map.getBearing(), MAX_TILT)));
  // MapLibre applies limits to moves and zooms but not to turns; setting a new function applies it.
  const applyLimit = () => map.setTransformConstrain((at, zoom) => limit(at, zoom));
  const onRotate = () => {
    applyLimit();
    limitTilt();
  };
  const onResize = () => {
    const wasAtFull = map.getZoom() <= Math.max(full, fullZoom(sizeOf(map))) + FULL_SLACK;
    full = fullZoom(sizeOf(map));
    map.setMinZoom(lowestZoom(sizeOf(map)));
    if (wasAtFull) map.jumpTo({ zoom: full });
    onRotate();
  };

  map.setMinZoom(MIN_ZOOM);
  map.setProjection({ type: "mercator" });
  installStretch(map.transform, (size, zoom) => (shownProjection() === "equirectangular" ? rowStretch(size, zoom) : 1));
  applyLimit();
  map.resize();
  map.jumpTo({ center: toMap(center), zoom: wasFull ? full : zoomBefore });
  onResize();
  map.on("resize", onResize);
  map.on("zoom", limitTilt);
  map.on("rotate", onRotate);
  return () => {
    map.off("resize", onResize);
    map.off("zoom", limitTilt);
    map.off("rotate", onRotate);
  };
}
