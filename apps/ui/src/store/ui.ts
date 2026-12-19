import type { Slice } from "./slice";
import type { UiSlice } from "./types";

let toastId = 0;
let lastJobUpdate = 0;

export const createUiSlice: Slice<UiSlice> = (set, get) => ({
  tab: "setup",
  setTab: (tab) => {
    // Placement/drawing tools belong to their tab; fall back to inspect when leaving it.
    const tool = get().tool;
    const setupTools = tool === "seed" || tool === "spawn";
    const labelTools = !setupTools && tool !== "inspect";
    const reset = (setupTools && tab !== "setup") || (labelTools && tab !== "labels");
    set(reset ? { tab, tool: "inspect", draft: [], measure: [] } : { tab });
  },

  toasts: [],
  pushToast: (kind, text) => {
    // Identical toast already showing: don't stack duplicates.
    if (get().toasts.some((t) => t.kind === kind && t.text === text)) return;
    const id = ++toastId;
    set((s) => ({ toasts: [...s.toasts.slice(-4), { id, kind, text }] }));
    if (kind !== "error") setTimeout(() => get().dismissToast(id), 4500);
  },
  dismissToast: (id) => set((s) => ({ toasts: s.toasts.filter((t) => t.id !== id) })),

  job: null,
  startJob: (kind, label) => set({ job: { kind, label, stage: "starting", fraction: 0, jobId: null, timeMyr: null, stagesSeen: [] } }),
  updateJob: (e) => {
    // Progress arrives many times a second: publish at most ~10 Hz unless the stage changes or it ends.
    const j = get().job;
    const now = Date.now();
    if (j && j.stage === e.stage && e.fraction < 1 && now - lastJobUpdate < 100 && j.jobId === e.jobId) return;
    lastJobUpdate = now;
    set((s) =>
      s.job
        ? {
            job: {
              ...s.job,
              jobId: e.jobId,
              stage: e.stage,
              fraction: e.fraction,
              timeMyr: e.timeMyr ?? s.job.timeMyr,
              stagesSeen: s.job.stagesSeen.includes(e.stage) ? s.job.stagesSeen : [...s.job.stagesSeen, e.stage],
            },
          }
        : {},
    );
  },
  endJob: () => set({ job: null }),

  timelineOpen: true,
  timelineHeight: 270,
  setTimelineDock: ({ open, height }) =>
    set((s) => ({ timelineOpen: open ?? s.timelineOpen, timelineHeight: Math.max(140, Math.min(520, height ?? s.timelineHeight)) })),

  chronicleOpen: false,
  setChronicleOpen: (chronicleOpen) => set({ chronicleOpen }),

  engineInfo: null,
  setEngineInfo: (engineInfo) => set({ engineInfo }),
});
