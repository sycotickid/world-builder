import { defaultConfig, type WorldConfig, type WorldSummary } from "@terraforge/engine-api";
import { create } from "zustand";

export interface MapOverlays {
  hillshade: boolean;
  terrain3d: boolean;
  terrainExaggeration: number;
}

export interface AppStore {
  config: WorldConfig;
  setConfig: (fn: (c: WorldConfig) => void) => void;

  worldId: string;
  summary: WorldSummary | null;
  setWorld: (s: WorldSummary) => void;

  layer: string;
  setLayer: (l: string) => void;

  overlays: MapOverlays;
  setOverlays: (o: Partial<MapOverlays>) => void;

  busy: string | null;
  setBusy: (b: string | null) => void;
  error: string | null;
  setError: (e: string | null) => void;
}

export const useStore = create<AppStore>((set) => ({
  config: defaultConfig(),
  setConfig: (fn) =>
    set((s) => {
      const c = structuredClone(s.config);
      fn(c);
      return { config: c };
    }),

  worldId: "none",
  summary: null,
  setWorld: (summary) => set({ summary, worldId: summary.id }),

  layer: "elevation",
  setLayer: (layer) => set({ layer }),

  overlays: { hillshade: true, terrain3d: false, terrainExaggeration: 1.5 },
  setOverlays: (o) => set((s) => ({ overlays: { ...s.overlays, ...o } })),

  busy: null,
  setBusy: (busy) => set({ busy }),
  error: null,
  setError: (error) => set({ error }),
}));
