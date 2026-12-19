import { engineKind } from "../engine";
import { cancelJob } from "../lib/jobs";
import { useShallow } from "zustand/react/shallow";
import { useStore } from "../store";
import { ProgressBar } from "./controls";
import { UpdateButton } from "./UpdateButton";

export function TopBar() {
  const project = useStore((s) => s.project);
  const projectName = useStore((s) => s.projectName);
  const job = useStore(useShallow((s) => (s.job ? { label: s.job.label, stage: s.job.stage, timeMyr: s.job.timeMyr, fraction: Math.round(s.job.fraction * 200) / 200, jobId: s.job.jobId } : null)));
  const info = useStore((s) => s.engineInfo);
  const world = useStore((s) => s.world);
  const worldKind = useStore((s) => s.worldKind);
  const worldRef = useStore((s) => s.worldRef);
  const setChronicle = useStore((s) => s.setChronicleOpen);
  const projectEras = useStore((s) => s.project?.config.population.eras);
  const timelineOpen = useStore((s) => s.timelineOpen);
  const setDock = useStore((s) => s.setTimelineDock);
  const hasChronicle = !!world && worldKind === "finished" && world.stages.includes("population") && (world.populationEras ?? projectEras);

  return (
    <header className="topbar">
      <div className="brand">
        <strong>Terracana</strong> <span className="brand-sub">World Builder</span>
        <span className="project-name">{project?.name ?? projectName}</span>
        {world && (
          <span className="chip">
            {worldKind === "finished" ? "Finished world" : worldKind === "frame" ? "History frame" : "Plate preview"}
            {worldRef ? ` · ${worldRef.timeMyr} Myr` : ""}
          </span>
        )}
      </div>

      <div className="status">
        {job ? (
          <>
            <span className="job-label">{job.label}</span>
            <span className="muted">
              {job.stage}
              {job.timeMyr != null ? ` · ${job.timeMyr.toFixed(0)} Myr` : ""}
            </span>
            <ProgressBar fraction={job.fraction} />
            <span className="muted small">{Math.round(job.fraction * 100)}%</span>
            <button className="danger small" onClick={() => void cancelJob()} disabled={!job.jobId}>
              Cancel
            </button>
          </>
        ) : (
          <span className="muted small">Ready</span>
        )}
      </div>

      <div className="topbar-right">
        <UpdateButton />
        <button className="small" disabled={!hasChronicle} onClick={() => setChronicle(!useStore.getState().chronicleOpen)} title="Historical eras of this world">
          Chronicle
        </button>
        <button className="small" onClick={() => setDock({ open: !timelineOpen })}>
          {timelineOpen ? "Hide timeline" : "Timeline"}
        </button>
        <span className="engine-info muted small" title={info ? `app ${info.appVersion}` : ""}>
          {engineKind !== "native" && <span className="badge">{engineKind === "wasm" ? "WEB" : "MOCK"}</span>}
          {info ? `engine ${info.engineVersion} · ${info.host} · ${info.threads} threads` : "engine…"}
        </span>
      </div>
    </header>
  );
}
