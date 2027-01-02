import { useShallow } from "zustand/react/shallow";
import type { DetailRegion, DetailRegionPlan } from "@terraforge/engine-api";
import { ProgressBar } from "../../components/controls";
import { fitBounds, viewCrop } from "../../map/instance";
import { useStore } from "../../store";
import {
  benefitText,
  boxSizeKm,
  chooseLevel,
  chosenOption,
  discardCandidate,
  exportParts,
  exportRegion,
  formatBytes,
  formatKm,
  generateAgain,
  generateCandidate,
  LOW_BENEFIT,
  optionCost,
  pauseRegion,
  planSummary,
  proposeNearest,
  proposeRegion,
  regionPauseSupported,
  removeRegion,
  resolutionText,
} from "./regionDetail";

function regionLabel(r: DetailRegion): string {
  const resolution = resolutionText(r.resM / 1000);
  if (r.state === "ready") return `High detail ready · ${resolution}`;
  if (r.state === "saved") return `High detail saved · ${resolution}`;
  if (r.state === "outdated") return `Made by another version of the app: generate it again · ${resolution}`;
  if (r.state === "paused") return `Paused ${r.done}/${r.total} · ${resolution}`;
  if (r.state === "failed") return r.error ?? "Solving failed";
  if (r.state === "queued") return "Queued";
  return `Solving ${r.done}/${r.total} · ${resolution}`;
}

/** The resolutions an area can be solved at; those that are not practical say why. */
function ResolutionChoice({ plan, level }: { plan: DetailRegionPlan; level: number | undefined }) {
  return (
    <fieldset className="region-options">
      <legend>Resolution</legend>
      {plan.options.map((option) => (
        <label key={option.level}>
          <input type="radio" name="region-resolution" checked={option.level === level} disabled={!!option.refused} onChange={() => chooseLevel(option.level)} />
          <span>
            {resolutionText(option.resM / 1000)}: {option.refused ?? optionCost(option)}
          </span>
        </label>
      ))}
    </fieldset>
  );
}

/** Nothing in the area would change: says so, and leads to land where something would. */
function FlatLand({ plan }: { plan: DetailRegionPlan }) {
  return (
    <>
      <p className="hint">
        {formatKm(plan.widthKm)} × {formatKm(plan.heightKm)} km: this area is too flat or under water, so high detail would change nothing here. It adds valleys and ridges to hills, mountains and high plateaus only.
      </p>
      {plan.nearest && (
        <button className="small" onClick={() => proposeNearest(plan)}>
          Go to the nearest rugged or high land ({formatKm(plan.nearest.distanceKm)} km away)
        </button>
      )}
    </>
  );
}

/**
 * "High-detail area" controls (Layers → Relief & view): pick the current view or draw a rectangle,
 * confirm the engine's estimate, then follow the solve with a progress bar and cancel. Generated
 * areas are outlined on the map, refine its tiles, and export with "Export this area".
 * Areas of other worlds are listed too, since they share the memory and disk budget.
 */
export function RegionDetailControls() {
  const s = useStore(
    useShallow((st) => ({
      worldId: st.world?.id,
      radiusKm: st.world?.radiusKm,
      candidate: st.regionCandidate,
      regions: st.detailRegions,
      drag: st.regionDrag,
      tool: st.tool,
      setTool: st.setTool,
      detailRelief: st.detailRelief,
    })),
  );
  const drawing = s.tool === "detail-area";
  const c = s.candidate;
  const option = c ? chosenOption(c) : undefined;
  const refused = option ? option.refused : c?.plan?.refused;
  const dragSize = s.drag && s.radiusKm ? boxSizeKm(s.drag, s.radiusKm) : null;

  return (
    <div className="region-detail" aria-label="High-detail areas">
      <p className="hint">Solve the terrain detail of any area, from a valley to the whole world, so deep zoom and exports of it stay sharp. The larger the area, the coarser the detail that is practical. Only rugged and high land changes; low land and water keep their plain surface.</p>
      {!s.detailRelief && <p className="hint">Turn on Detailed mountains to see high-detail areas on the map; exports use them either way.</p>}
      <div className="region-actions">
        <button
          disabled={!s.worldId}
          onClick={() => {
            const b = viewCrop();
            if (b) void proposeRegion(b);
          }}
        >
          Generate high detail for this area
        </button>
        <button className={drawing ? "active" : ""} aria-pressed={drawing} disabled={!s.worldId} onClick={() => s.setTool(drawing ? "inspect" : "detail-area")}>
          {drawing ? "Drawing… (Esc)" : "Draw area"}
        </button>
      </div>
      {drawing && <p className="hint">{dragSize ? `${formatKm(dragSize.widthKm)} × ${formatKm(dragSize.heightKm)} km` : "Drag a rectangle on the map."}</p>}
      {c && (
        <div className="region-candidate" role="group" aria-label="Proposed high-detail area">
          {!c.plan && !c.error && <p className="hint">Estimating…</p>}
          {c.plan && (!c.plan.refused || option) && !c.plan.flat && <p className={c.plan.benefit < LOW_BENEFIT ? "small warn" : "small"}>{planSummary(c.plan, option)}</p>}
          {c.plan && !c.plan.flat && c.plan.options.length > 1 && <ResolutionChoice plan={c.plan} level={option?.level} />}
          {c.plan?.flat && <FlatLand plan={c.plan} />}
          {!c.plan?.flat && (refused || c.error) && <p className="hint error">{refused ?? c.error}</p>}
          <div className="region-actions">
            {!c.plan?.flat && (
              <button className="primary" disabled={!c.plan || !!refused || !!c.generating} onClick={() => void generateCandidate()}>
                {c.generating ? "Starting…" : "Generate"}
              </button>
            )}
            <button onClick={discardCandidate}>Discard</button>
          </div>
        </div>
      )}
      {s.regions.length > 0 && (
        <ul className="region-list">
          {s.regions.map((r) => {
            const mine = r.worldId === s.worldId;
            const size = `${formatKm(r.widthKm)} × ${formatKm(r.heightKm)} km${r.storedBytes > 0 ? ` · ${formatBytes(r.storedBytes)}` : ""}`;
            const busy = r.state === "queued" || r.state === "solving";
            return (
              <li key={r.id} className="region-row">
                {mine ? (
                  <button className={`link region-label${r.state === "failed" || r.state === "outdated" ? " error" : ""}`} onClick={() => fitBounds(r.bounds)} title="Zoom to this area">
                    {regionLabel(r)} · {size}
                  </button>
                ) : (
                  <span className="muted small region-label">
                    Another world{r.worldLabel ? ` (${r.worldLabel})` : ""}: {regionLabel(r)} · {size}
                  </span>
                )}
                <div className="region-actions">
                  {mine &&
                    r.state === "ready" &&
                    exportParts(r.bounds).map((part) => (
                      <button key={part.label} className="small" onClick={() => exportRegion(r, part.bounds)}>
                        {part.label ? `Export the part ${part.label}` : "Export this area"}
                      </button>
                    ))}
                  {mine && (r.state === "failed" || r.state === "outdated") && (
                    <button className="small" onClick={() => void generateAgain(r)}>
                      Generate again
                    </button>
                  )}
                  {regionPauseSupported() && (busy || (mine && r.state === "paused")) && (
                    <button className="small" onClick={() => void pauseRegion(r.id, busy)}>
                      {busy ? "Pause" : "Resume"}
                    </button>
                  )}
                  <button className="small" onClick={() => void removeRegion(r.id)}>
                    {busy ? "Cancel" : "Remove"}
                  </button>
                </div>
                {r.state === "paused" && r.error && <p className="hint warn">{r.error}</p>}
                {busy && (
                  <div className="job-inline" role="status">
                    <span className="muted small">
                      {r.done} of {r.total} patches solved
                    </span>
                    <ProgressBar fraction={r.total ? r.done / r.total : 0} label="High-detail progress" />
                  </div>
                )}
                {busy && r.waiting && <p className="hint">{r.waiting}</p>}
                {mine && r.state === "ready" && r.benefit < LOW_BENEFIT && <p className="hint">{benefitText(r.benefit, "this area")}</p>}
              </li>
            );
          })}
        </ul>
      )}
    </div>
  );
}
