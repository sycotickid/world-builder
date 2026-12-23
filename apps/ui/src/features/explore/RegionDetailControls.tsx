import { useShallow } from "zustand/react/shallow";
import type { DetailRegion } from "@terraforge/engine-api";
import { ProgressBar } from "../../components/controls";
import { fitBounds, viewBounds } from "../../map/instance";
import { useStore } from "../../store";
import { benefitText, boxSizeKm, discardCandidate, exportParts, exportRegion, generateAgain, generateCandidate, LOW_BENEFIT, planSummary, proposeRegion, removeRegion, totalBenefit } from "./regionDetail";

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
  const dragSize = s.drag && s.radiusKm ? boxSizeKm(s.drag, s.radiusKm) : null;

  return (
    <div className="region-detail" aria-label="High-detail areas">
      <p className="hint">Zoomed in on a small area? Solve its terrain at 62.5 m so deep zoom and exports of it stay sharp. Rugged land gets detail erosion, and lower land with relief gets valleys and floodplains; water and flat land keep their plain surface.</p>
      {!s.detailRelief && <p className="hint">Turn on Detailed mountains to see high-detail areas on the map; exports use them either way.</p>}
      <div className="region-actions">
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
          {c.plan && !c.plan.refused && <p className={totalBenefit(c.plan) < LOW_BENEFIT ? "small warn" : "small"}>{planSummary(c.plan)}</p>}
          {(c.plan?.refused || c.error) && <p className="hint error">{c.plan?.refused ?? c.error}</p>}
          <div className="region-actions">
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
            const size = `${Math.round(r.widthKm)} × ${Math.round(r.heightKm)} km`;
            const busy = r.state === "queued" || r.state === "solving";
            return (
              <li key={r.id} className="region-row">
                {mine ? (
                  <button className={`link region-label${r.state === "failed" ? " error" : ""}`} onClick={() => fitBounds(r.bounds)} title="Zoom to this area">
                    {regionLabel(r)} · {size}
                  </button>
                ) : (
                  <span className="muted small region-label">
                    Another world: {regionLabel(r)} · {size}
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
                  {mine && r.state === "failed" && (
                    <button className="small" onClick={() => void generateAgain(r)}>
                      Generate again
                    </button>
                  )}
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
                {mine && r.state === "ready" && totalBenefit(r) < LOW_BENEFIT && <p className="hint">{benefitText(r.benefit, "this area", r.lowland)}</p>}
              </li>
            );
          })}
        </ul>
      )}
    </div>
  );
}
