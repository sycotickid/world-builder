import { ProgressBar } from "../../components/controls";
import { cancelJob } from "../../lib/jobs";
import { useStore } from "../../store";
import { PHASE_F_STAGES } from "./actions";

const NAMES: Record<string, string> = {
  terrain: "Terrain & isostasy",
  climate: "Atmosphere & climate",
  hydrology: "Rivers, lakes & erosion",
  epoch: "Recent epoch",
  biomes: "Biomes, Köppen & soils",
  population: "Population",
};

/** Stage list for a running Phase F job ("Finish world here" / re-run). */
export function PhaseFProgress() {
  const job = useStore((s) => s.job);
  const detail = useStore((s) => s.project?.config.population.detail ?? s.config.population.detail);
  if (!job || job.kind !== "finish") return null;
  const stages = PHASE_F_STAGES.filter((s) => s !== "population" || detail !== "off");
  const currentIdx = stages.indexOf(job.stage as (typeof stages)[number]);
  return (
    <div className="phasef">
      <h3>{job.label}</h3>
      <ol>
        {stages.map((s, i) => {
          const done = currentIdx > i || (currentIdx === i && job.fraction >= 1);
          const active = currentIdx === i && !done;
          return (
            <li key={s} className={done ? "done" : active ? "active" : ""}>
              <span className="dot">{done ? "✓" : i + 1}</span>
              <span className="grow">{NAMES[s] ?? s}</span>
              {active && <span className="muted small">{Math.round(job.fraction * 100)}%</span>}
            </li>
          );
        })}
      </ol>
      {currentIdx < 0 && <p className="muted small">{job.stage}</p>}
      <ProgressBar fraction={currentIdx < 0 ? job.fraction : (currentIdx + job.fraction) / stages.length} />
      <button className="danger small" disabled={!job.jobId} onClick={() => void cancelJob()}>
        Cancel
      </button>
    </div>
  );
}
