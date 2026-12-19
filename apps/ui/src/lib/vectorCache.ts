import { engine } from "../engine";

const cache = new Map<string, Promise<GeoJSON.FeatureCollection>>();
const MAX = 80;
/** Era snapshot vectors (`era-*:<kyr>`) live in their own small cache, so scrubbing the
 * chronicle ribbon never evicts the world's base vectors. */
const eraCache = new Map<string, Promise<GeoJSON.FeatureCollection>>();
const ERA_MAX = 48;

/** Memoised `engine.vectors`; failed fetches are not cached. */
export function fetchVectors(worldId: string, kind: string): Promise<GeoJSON.FeatureCollection> {
  const key = `${worldId}|${kind}`;
  const [c, max] = kind.startsWith("era-") ? [eraCache, ERA_MAX] : [cache, MAX];
  let p = c.get(key);
  if (p) {
    // Least recently used goes first.
    c.delete(key);
    c.set(key, p);
  } else {
    p = engine.vectors(worldId, kind);
    p.catch(() => c.delete(key));
    c.set(key, p);
    if (c.size > max) c.delete(c.keys().next().value as string);
  }
  return p;
}

/** Drops a world's cached vectors (after chronicle renames). */
export function invalidateVectors(worldId: string): void {
  for (const c of [cache, eraCache]) for (const k of [...c.keys()]) if (k.startsWith(`${worldId}|`)) c.delete(k);
}

/** Drops every cached collection (the project was replaced or the engine restarted). */
export function clearVectors(): void {
  cache.clear();
  eraCache.clear();
}

export const EMPTY_FC: GeoJSON.FeatureCollection = { type: "FeatureCollection", features: [] };
