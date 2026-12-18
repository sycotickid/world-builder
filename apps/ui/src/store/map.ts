import type { Slice } from "./slice";
import type { InspectorSlice, MapSlice } from "./types";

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
  projection: "globe",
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
