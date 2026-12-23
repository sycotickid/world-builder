import type { Slice } from "./slice";
import type { InspectorSlice, MapSlice } from "./types";

const DETAIL_KEY = "terracana.detailRelief";

/** Saved choice, else on for desktop and for browsers reporting ≥ 4 GB of memory. */
function defaultDetailRelief(): boolean {
  try {
    const v = globalThis.localStorage?.getItem(DETAIL_KEY);
    if (v === "1" || v === "0") return v === "1";
  } catch {
    // storage unavailable
  }
  if (typeof window !== "undefined" && "__TAURI_INTERNALS__" in window) return true;
  const mem = (globalThis.navigator as { deviceMemory?: number } | undefined)?.deviceMemory;
  return mem === undefined || mem >= 4;
}

export function saveDetailRelief(on: boolean): void {
  try {
    globalThis.localStorage?.setItem(DETAIL_KEY, on ? "1" : "0");
  } catch {
    // storage unavailable
  }
}

export const createMapSlice: Slice<MapSlice> = (set) => ({
  baseLayer: "elevation",
  month: 0,
  stepM: 500,
  baseOpacity: 1,
  overlayLayer: null,
  overlayOpacity: 0.6,
  hillshade: true,
  hillshadeExaggeration: 0.45,
  terrain3d: false,
  terrainExaggeration: 1.5,
  detailRelief: defaultDetailRelief(),
  detailVersion: 0,
  detailPending: 0,
  detailRegions: [],
  regionCandidate: null,
  regionDrag: null,
  projection: "globe",
  flatProjection: "equirectangular",
  vectors: {
    coastline: true,
    contours: false,
    rivers: true,
    lakes: true,
    plates: false,
    jets: false,
    settlements: true,
    routes: false,
    regions: false,
    migrations: false,
    graticule: false,
    labels: true,
  },
  contourStep: 500,
  sunEnabled: false,
  dayOfYear: 172,
  hourUtc: 12,
  terminator: false,
  sunState: null,
  glyphsAvailable: null,
  setMap: (p) => set(p),
  toggleVector: (v, on) => set((s) => ({ vectors: { ...s.vectors, [v]: on } })),
  tool: "inspect",
  setTool: (tool) => set({ tool, draft: [], measure: [] }),
});

export const createInspectorSlice: Slice<InspectorSlice> = (set) => ({
  cell: null,
  cellLoading: false,
  setCell: (cell, cellLoading = false) => set({ cell, cellLoading }),
});
