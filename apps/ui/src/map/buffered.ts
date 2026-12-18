import type { AddLayerObject, MapSourceDataEvent, Map as MlMap, SourceSpecification } from "maplibre-gl";
import { addLayerAt, type Slot } from "./slots";

/**
 * Double-buffered tiled sources.
 *
 * `RasterTileSource.setTiles` reloads tiles in place, but MapLibre does not abort the in-flight
 * request of a tile it reloads, so a late response for the old URL can overwrite the new one
 * (very visible while scrubbing the timeline). Instead, every URL change adds a fresh source
 * (+ layer) above the previous one; the previous one is removed once the new source has loaded,
 * so the map never flashes empty and never shows stale tiles.
 */
interface Entry {
  src: string;
  layer: string | null;
  url: string;
  loaded: boolean;
  dispose: () => void;
}

interface Buffer {
  current: Entry | null;
  stale: Entry[];
}

const buffers = new WeakMap<MlMap, Map<string, Buffer>>();
let seq = 0;

function bufferOf(map: MlMap, key: string): Buffer {
  let m = buffers.get(map);
  if (!m) buffers.set(map, (m = new Map()));
  let b = m.get(key);
  if (!b) m.set(key, (b = { current: null, stale: [] }));
  return b;
}

function drop(map: MlMap, e: Entry): void {
  e.dispose();
  if (e.layer && map.getLayer(e.layer)) map.removeLayer(e.layer);
  if (map.getSource(e.src)) map.removeSource(e.src);
}

export interface SwapOptions {
  source: (url: string) => SourceSpecification;
  /** Builds the layer drawing this source; omit for sources used by terrain only. */
  layer?: (sourceId: string, layerId: string) => AddLayerObject;
  slot?: Slot;
  /** Called before old entries are removed (e.g. to re-point terrain). */
  onLoaded?: (e: { src: string; layer: string | null }) => void;
}

/** Points `key` at `url` (null removes everything). Returns the ids now current. */
export function swapSource(map: MlMap, key: string, url: string | null, opts: SwapOptions): { src: string; layer: string | null } | null {
  const b = bufferOf(map, key);
  if (!url) {
    for (const e of [...b.stale, ...(b.current ? [b.current] : [])]) drop(map, e);
    b.current = null;
    b.stale = [];
    return null;
  }
  if (b.current?.url === url) return b.current;

  // A previous swap that never finished loading is useless as a fallback: drop it now.
  if (b.current && !b.current.loaded) drop(map, b.current);
  else if (b.current) b.stale.push(b.current);

  const n = ++seq;
  const src = `${key}-src-${n}`;
  const layer = opts.layer ? `${key}-${n}` : null;
  map.addSource(src, opts.source(url));
  if (layer && opts.layer) addLayerAt(map, opts.layer(src, layer), opts.slot ?? "base");

  const finish = () => {
    if (entry.loaded || b.current !== entry) return;
    entry.loaded = true;
    entry.dispose();
    opts.onLoaded?.({ src, layer });
    for (const e of b.stale) drop(map, e);
    b.stale = [];
  };
  const onData = (e: MapSourceDataEvent) => {
    if (e.sourceId === src && map.getSource(src) && map.isSourceLoaded(src)) finish();
  };
  const timer = window.setTimeout(finish, 15000);
  const entry: Entry = {
    src,
    layer,
    url,
    loaded: false,
    dispose: () => {
      map.off("sourcedata", onData);
      window.clearTimeout(timer);
    },
  };
  map.on("sourcedata", onData);
  b.current = entry;
  return entry;
}

/** Layer id currently drawn for `key` (the newest one), if any. */
export function currentLayer(map: MlMap, key: string): string | null {
  return buffers.get(map)?.get(key)?.current?.layer ?? null;
}

/** Every layer id (current and still-visible stale ones) for `key`, for paint updates. */
export function allLayers(map: MlMap, key: string): string[] {
  const b = buffers.get(map)?.get(key);
  if (!b) return [];
  return [...b.stale, ...(b.current ? [b.current] : [])].map((e) => e.layer).filter((l): l is string => !!l && !!map.getLayer(l));
}
