import { useShallow } from "zustand/react/shallow";
import { ProgressBar } from "../../components/controls";
import { fitBounds, viewBounds } from "../../map/instance";
import { useStore } from "../../store";
import { discardCandidate, generateCandidate, planSummary, proposeRegion, removeRegion } from "./regionDetail";

/**
 * "High-detail area" controls (Layers → Relief & view): pick the current view or draw a rectangle,
 * confirm the engine's estimate, then follow the solve with a progress bar and cancel. Generated
 * areas are outlined on the map and refine tiles from zoom 11 and detail-erosion exports.
 */
export function RegionDetailControls() {
  const s = useStore(
    useShallow((st) => ({
      worldId: st.world?.id,
      candidate: st.regionCandidate,
      regions: st.detailRegions,
      tool: st.tool,
      setTool: st.setTool,
    })),
  );
  const mine = s.regions.filter((r) => r.worldId === s.worldId);
  const drawing = s.tool === "detail-area";
  const c = s.candidate;

  return (
    <div className="region-detail" aria-label="High-detail areas">
      <p className="hint">Zoomed in on a small area? Solve its terrain at 62.5 m so deep zoom and exports of it stay sharp.</p>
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
      {drawing && <p className="hint">Drag a rectangle on the map.</p>}
      {c && (
        <div className="region-candidate" role="group" aria-label="Proposed high-detail area">
          {!c.plan && !c.error && <p className="hint">Estimating…</p>}
          {c.plan && !c.plan.refused && <p className="small">{planSummary(c.plan)}</p>}
          {(c.plan?.refused || c.error) && <p className="hint error">{c.plan?.refused ?? c.error}</p>}
          <div className="row gap">
            <button className="primary" disabled={!c.plan || !!c.plan.refused} onClick={() => void generateCandidate()}>
              Generate
            </button>
            <button onClick={discardCandidate}>Discard</button>
          </div>
        </div>
      )}
      {mine.length > 0 && (
        <ul className="region-list">
          {mine.map((r) => (
            <li key={r.id}>
              <div className="row gap">
                <button className="link grow" onClick={() => fitBounds(r.bounds)} title="Zoom to this area">
                  {r.state === "ready" ? "High detail ready" : r.state === "queued" ? "Queued" : `Solving ${r.done}/${r.total}`} · {r.resM} m
                </button>
                <button className="small" onClick={() => void removeRegion(r.id)}>
                  {r.state === "ready" ? "Remove" : "Cancel"}
                </button>
              </div>
              {r.state !== "ready" && <ProgressBar fraction={r.total ? r.done / r.total : 0} label="High-detail progress" />}
            </li>
          ))}
        </ul>
      )}
    </div>
  );
}
