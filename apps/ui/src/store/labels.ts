import type { Slice } from "./slice";
import type { LabelsSlice } from "./types";

export const createLabelsSlice: Slice<LabelsSlice> = (set) => ({
  annotations: { type: "FeatureCollection", features: [] },
  annotationsWorld: null,
  setAnnotations: (annotations, worldId) =>
    set((s) => ({ annotations, annotationsWorld: worldId === undefined ? s.annotationsWorld : worldId })),
  editAnnotations: (fn) => set((s) => ({ annotations: { type: "FeatureCollection", features: fn([...s.annotations.features]) } })),
  selectedAnn: null,
  selectAnn: (selectedAnn) => set({ selectedAnn, selectedLabel: null }),
  selectedLabel: null,
  selectLabel: (selectedLabel) => set({ selectedLabel, selectedAnn: null }),
  draft: [],
  setDraft: (draft) => set({ draft }),
  measure: [],
  setMeasure: (measure) => set({ measure }),
});
