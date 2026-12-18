import type { Slice } from "./slice";
import type { ProjectSlice } from "./types";

export const createProjectSlice: Slice<ProjectSlice> = (set) => ({
  project: null,
  setProject: (project) => set({ project }),
  branchId: 0,
  setBranch: (branchId) => set({ branchId }),
  timeline: null,
  setTimeline: (timeline) => set({ timeline }),
  scrubMyr: 0,
  setScrub: (scrubMyr) => set({ scrubMyr }),
  world: null,
  worldKind: null,
  worldRef: null,
  showWorld: (world, worldKind, worldRef = null) => set({ world, worldKind, worldRef }),
});
