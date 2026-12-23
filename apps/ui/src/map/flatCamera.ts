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
/** Rounding left over when a zoom is reached in steps. */
const ZOOM_NOISE = 1e-9;

const sizeOf = (map: MlMap): Size => {
  const box = map.getContainer();
  return { width: box.clientWidth, height: box.clientHeight };
};

/**
 * A turned 2D map is held closer than asked for, so the asked zoom is kept: it comes back as the
 * view turns back, also after a switch to the other 2D map. `given` is the zoom last allowed.
 */
interface ZoomLimit {
  asked: number;
  given: number | null;
}
const zoomLimits = new WeakMap<MlMap, ZoomLimit>();
/** The asked zoom of a view zoomed out as far as it goes. */
const WHOLE_WORLD = -Infinity;

const lowestZoom = (size: Size) => Math.max(MIN_ZOOM, fullZoom(size));

/** Shows `projection`, keeping the place in view. Returns a function that stops following the map. */
export function applyProjection(map: MlMap, projection: MapProjection, sizeBefore: Size | null): () => void {
  map.stop();
  const before = shownProjection();
  const center = fromMap(map.getCenter());
  const zoomBefore = map.getZoom();
  const limitBefore = isFlat(before) ? zoomLimits.get(map) : undefined;
  const askedBefore = limitBefore?.given === zoomBefore ? limitBefore.asked : zoomBefore;
  const wasFull =
    askedBefore === WHOLE_WORLD ||
    (sizeBefore !== null && askedBefore <= (isFlat(before) ? fullZoom(sizeBefore) : wholeGlobeZoom(sizeBefore)) + FULL_SLACK);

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

  const zoomLimit: ZoomLimit = { asked: zoomBefore, given: zoomBefore };
  zoomLimits.set(map, zoomLimit);
  const limit: NonNullable<Parameters<MlMap["setTransformConstrain"]>[0]> = (at, zoom) => {
    const wanted = zoom ?? map.getZoom();
    const allow = (asked: number) => limitView(projection, sizeOf(map), at.lat, Math.min(asked, map.getMaxZoom()), map.getBearing());
    if (wanted !== zoomLimit.given && wanted !== zoomLimit.asked) {
      // The wheel stops at the limit, so reaching it means as far out as possible.
      zoomLimit.asked = wanted <= allow(WHOLE_WORLD).zoom + ZOOM_NOISE ? WHOLE_WORLD : wanted;
    }
    const view = allow(zoomLimit.asked);
    zoomLimit.given = view.zoom;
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
  zoomLimit.asked = wasFull ? WHOLE_WORLD : askedBefore;
  map.jumpTo({ center: toMap(center), zoom: wasFull ? full : askedBefore });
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
