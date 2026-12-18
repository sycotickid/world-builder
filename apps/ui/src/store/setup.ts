import { defaultConfig } from "@terraforge/engine-api";
import type { Slice } from "./slice";
import type { SetupSlice } from "./types";

export const createSetupSlice: Slice<SetupSlice> = (set) => ({
  config: defaultConfig(),
  setConfig: (fn) =>
    set((s) => {
      const c = structuredClone(s.config);
      fn(c);
      return { config: c };
    }),
  replaceConfig: (config) => set({ config: structuredClone(config), selectedSeed: null }),
  projectName: "Untitled world",
  setProjectName: (projectName) => set({ projectName }),
  selectedSeed: null,
  selectSeed: (selectedSeed) => set({ selectedSeed }),
});
