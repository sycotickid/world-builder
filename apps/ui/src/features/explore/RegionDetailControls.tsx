import { useShallow } from "zustand/react/shallow";
import type { DetailRegion } from "@terraforge/engine-api";
import { ProgressBar } from "../../components/controls";
import { fitBounds, viewBounds } from "../../map/instance";
import { useStore } from "../../store";
import { boxSizeKm, discardCandidate, exportParts, exportRegion, generateCandidate, planSummary, proposeRegion, removeRegion } from "./regionDetail";

function regionLabel(r: DetailRegion): string {
  if (r.state === "ready") return `High detail ready · ${r.resM} m`;
  if (r.state === "failed") return r.error ?? "Solving failed";
  if (r.state === "queued") return "Queued";
  return `Solving ${r.done}/${r.total} · ${r.resM} m`;
}

/**
 * "High-detail area" controls (Layers → Relief & view): pick the current view or draw a rectangle,
 * confirm the engine's estimate, then follow the solve with a progress bar and cancel. Generated
 * areas are outlined on the map, refine tiles from zoom 11, and export with "Export this area".
 * Areas of other worlds are listed too, since they share the memory budget.
 */
export function RegionDetailControls() {
  const s = useStore(
    useShallow((st) => ({
      worldId: st.world?.id,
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
  const dragSize = s.drag ? boxSizeKm(s.drag) : null;

  return (
    <div className="region-detail" aria-label="High-detail areas">
      <p className="hint">Zoomed in on a small area? Solve its terrain at 62.5 m so deep zoom and exports of it stay sharp.</p>
      {!s.detailRelief && <p className="hint">Turn on Detailed mountains to see high-detail areas on the map; exports use them either way.</p>}
      <div className="row gap">
        <button
          disabled={!s.worldId}
          onClick={() => {
            const b = viewBounds();
            if (b) void proposeRegion(b);
          }}
        >
          Generate high detail for this area
        </button>
        <button className={drawing ? "active" : ""} aria-pressed={drawing} disabled={!s.worldId} onClick={() => s.setTool(drawing ? "inspect" : "detail-area")}>
          {drawing ? "Drawing… (Esc)" : "Draw area"}
        </button>
      </div>
      {drawing && <p className="hint">{dragSize ? `${Math.round(dragSize.widthKm)} × ${Math.round(dragSize.heightKm)} km` : "Drag a rectangle on the map."}</p>}
      {c && (
        <div className="region-candidate" role="group" aria-label="Proposed high-detail area">
          {!c.plan && !c.error && <p className="hint">Estimating…</p>}
          {c.plan && !c.plan.refused && <p className="small">{planSummary(c.plan)}</p>}
          {(c.plan?.refused || c.error) && <p className="hint error">{c.plan?.refused ?? c.error}</p>}
          <div className="row gap">
            <button className="primary" disabled={!c.plan || !!c.plan.refused || !!c.generating} onClick={() => void generateCandidate()}>
              {c.generating ? "Starting…" : "Generate"}
            </button>
            <button onClick={discardCandidate}>Discard</button>
          </div>
        </div>
      )}
      {s.regions.length > 0 && (
        <ul className="region-list">
          {s.regions.map((r) => {
            const mine = r.worldId === s.worldId;
            const { widthKm, heightKm } = boxSizeKm(r.bounds);
            const size = `${Math.round(widthKm)} × ${Math.round(heightKm)} km`;
            const busy = r.state === "queued" || r.state === "solving";
            return (
              <li key={r.id}>
                <div className="row gap">
                  {mine ? (
                    <button className={`link grow${r.state === "failed" ? " error" : ""}`} onClick={() => fitBounds(r.bounds)} title="Zoom to this area">
                      {regionLabel(r)} · {size}
                    </button>
                  ) : (
                    <span className="muted small grow">
                      Another world: {regionLabel(r)} · {size}
                    </span>
                  )}
                  {mine &&
                    r.state === "ready" &&
                    exportParts(r.bounds).map((part) => (
                      <button key={part.label} className="small" onClick={() => exportRegion(r, part.bounds)}>
                        {part.label ? `Export the part ${part.label}` : "Export this area"}
                      </button>
                    ))}
                  <button className="small" onClick={() => void removeRegion(r.id)}>
                    {busy ? "Cancel" : "Remove"}
                  </button>
                </div>
                {busy && (
                  <div className="job-inline" role="status">
                    <span className="muted small">
                      {r.done} of {r.total} patches solved
                    </span>
                    <ProgressBar fraction={r.total ? r.done / r.total : 0} label="High-detail progress" />
                  </div>
                )}
              </li>
            );
          })}
        </ul>
      )}
    </div>
  );
}
