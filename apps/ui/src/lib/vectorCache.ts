import { engine } from "../engine";

const cache = new Map<string, Promise<GeoJSON.FeatureCollection>>();
const MAX = 80;

/** Memoised `engine.vectors`; failed fetches are not cached. */
export function fetchVectors(worldId: string, kind: string): Promise<GeoJSON.FeatureCollection> {
  const key = `${worldId}|${kind}`;
  let p = cache.get(key);
  if (!p) {
    p = engine.vectors(worldId, kind);
    p.catch(() => cache.delete(key));
    cache.set(key, p);
    if (cache.size > MAX) cache.delete(cache.keys().next().value as string);
  }
  return p;
}

/** Drops a world's cached vectors (after chronicle renames). */
export function invalidateVectors(worldId: string): void {
  for (const k of [...cache.keys()]) if (k.startsWith(`${worldId}|`)) cache.delete(k);
}

export const EMPTY_FC: GeoJSON.FeatureCollection = { type: "FeatureCollection", features: [] };
