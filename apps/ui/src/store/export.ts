import type { Slice } from "./slice";
import { DEFAULT_EXPORT_KIND, type ExportSlice } from "./types";

export const createExportSlice: Slice<ExportSlice> = (set) => ({
  exportDraft: {
    kind: DEFAULT_EXPORT_KIND,
    projection: "equirectangular",
    width: 4096,
    height: 2048,
    normalize: true,
    includeBathymetry: true,
    stepM: 500,
    layer: "satellite",
    vectors: ["coastline", "rivers", "lakes", "labels"],
    hillshade: true,
    centerLat: 0,
    centerLon: 0,
    radiusDeg: 30,
    outPath: "",
  },
  setExport: (p) => set((s) => ({ exportDraft: { ...s.exportDraft, ...p } })),
  exportResult: null,
  setExportResult: (exportResult) => set({ exportResult }),
});
