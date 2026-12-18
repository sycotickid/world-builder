import { create } from "zustand";
import { createExportSlice } from "./export";
import { createLabelsSlice } from "./labels";
import { createInspectorSlice, createMapSlice } from "./map";
import { createProjectSlice } from "./project";
import { createSetupSlice } from "./setup";
import type { AppState } from "./types";
import { createUiSlice } from "./ui";

export * from "./types";

export const useStore = create<AppState>()((...a) => ({
  ...createUiSlice(...a),
  ...createSetupSlice(...a),
  ...createProjectSlice(...a),
  ...createMapSlice(...a),
  ...createInspectorSlice(...a),
  ...createLabelsSlice(...a),
  ...createExportSlice(...a),
}));

/** Non-React access for event handlers and async flows. */
export const store = () => useStore.getState();
