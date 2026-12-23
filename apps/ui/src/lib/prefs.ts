/**
 * UI preferences persisted across launches (layout and view choices only: nothing that depends on
 * a world or project). Versioned key; storage failures are ignored.
 */
import { useChronicle } from "../features/chronicle/state";
import { type AppState, useStore } from "../store";

export const PREFS_KEY = "terracana.ui.v1";

type StorePrefs = Pick<AppState, "timelineHeight" | "hillshade" | "hillshadeExaggeration" | "projection" | "flatProjection" | "vectors" | "contourStep">;
export interface Prefs extends Partial<StorePrefs> {
  chronicleWidth?: number;
}

const STORE_KEYS = ["timelineHeight", "hillshade", "hillshadeExaggeration", "projection", "flatProjection", "vectors", "contourStep"] as const satisfies readonly (keyof StorePrefs)[];

export function pickPrefs(s: AppState, chronicleWidth: number): Prefs {
  const out: Prefs = { chronicleWidth };
  for (const k of STORE_KEYS) (out as Record<string, unknown>)[k] = s[k];
  return out;
}

/** Validated subset of stored prefs (unknown keys and wrong types are dropped). */
export function parsePrefs(raw: string | null, defaults: AppState): Prefs {
  if (!raw) return {};
  let v: unknown;
  try {
    v = JSON.parse(raw);
  } catch {
    return {};
  }
  if (!v || typeof v !== "object") return {};
  const o = v as Record<string, unknown>;
  const out: Prefs = {};
  for (const k of STORE_KEYS) {
    const d = defaults[k];
    const x = o[k];
    if (x === undefined || typeof x !== typeof d) continue;
    if (k === "vectors") {
      // Keep only known toggles; new toggles get their defaults.
      const merged = { ...defaults.vectors };
      for (const key of Object.keys(merged) as (keyof typeof merged)[]) {
        const b = (x as Record<string, unknown>)[key];
        if (typeof b === "boolean") merged[key] = b;
      }
      out.vectors = merged;
    } else if (k === "projection") {
      if (x === "globe" || x === "equirectangular" || x === "mercator") out.projection = x;
    } else if (k === "flatProjection") {
      if (x === "equirectangular" || x === "mercator") out.flatProjection = x;
    } else (out as Record<string, unknown>)[k] = x;
  }
  // Settings saved with a 2D map on display, or before there were two, return to that one.
  if (out.projection && out.projection !== "globe") out.flatProjection = out.projection;
  if (typeof o["chronicleWidth"] === "number") out.chronicleWidth = o["chronicleWidth"];
  return out;
}

/** Applies stored prefs and keeps them saved (throttled). Returns an unsubscribe function. */
export function installPrefsPersistence(storage: Storage | undefined = globalThis.localStorage): () => void {
  if (!storage) return () => undefined;
  let raw: string | null = null;
  try {
    raw = storage.getItem(PREFS_KEY);
  } catch {
    // storage unavailable
  }
  const { chronicleWidth, ...rest } = parsePrefs(raw, useStore.getState());
  if (rest.timelineHeight !== undefined) useStore.getState().setTimelineDock({ height: rest.timelineHeight });
  const { timelineHeight: _h, ...mapPrefs } = rest;
  useStore.setState(mapPrefs);
  if (chronicleWidth !== undefined) useChronicle.setState({ width: Math.max(300, Math.min(900, chronicleWidth)) });

  let timer: ReturnType<typeof setTimeout> | undefined;
  let last = "";
  const save = () => {
    timer = undefined;
    const json = JSON.stringify(pickPrefs(useStore.getState(), useChronicle.getState().width));
    if (json === last) return;
    last = json;
    try {
      storage.setItem(PREFS_KEY, json);
    } catch {
      // quota or storage unavailable
    }
  };
  const queue = () => {
    if (timer === undefined) timer = setTimeout(save, 500);
  };
  const a = useStore.subscribe((s, p) => {
    if (STORE_KEYS.some((k) => s[k] !== p[k])) queue();
  });
  const b = useChronicle.subscribe((s, p) => s.width !== p.width && queue());
  return () => {
    a();
    b();
    clearTimeout(timer);
  };
}
