import { useShallow } from "zustand/react/shallow";
import { ProgressBar } from "../../components/controls";
import { viewBounds } from "../../map/instance";
import { useStore } from "../../store";
import type { Bounds } from "../../store/types";
import { generateRegion, planSummary, regionCovering, removeRegion } from "../explore/regionDetail";

/**
 * Export dialog row for fine rasters (≤ ~90 m/px with detail erosion): whether the exported area
 * has high detail, its progress, or a button to generate it for the crop (or the current view).
 */
export function ExportRegionDetail({ bounds }: { bounds: Bounds | null }) {
  const s = useStore(useShallow((st) => ({ worldId: st.world?.id, regions: st.detailRegions, candidate: st.regionCandidate })));
  const area = bounds ?? viewBounds();
  const region = regionCovering(s.regions, s.worldId, area ?? undefined);
  const problem = s.candidate && s.candidate.bounds === area ? (s.candidate.plan?.refused ?? s.candidate.error) : null;

  if (region?.state === "ready") return <p className="hint">High detail (62.5 m) is ready for this area.</p>;
  if (region)
    return (
      <div className="job-inline" aria-label="High-detail progress for the export area">
        <span className="muted small">
          Solving high detail {region.done}/{region.total}…{" "}
          <button className="link" onClick={() => void removeRegion(region.id)}>
            Cancel
          </button>
        </span>
        <ProgressBar fraction={region.total ? region.done / region.total : 0} label="High-detail progress" />
      </div>
    );
  return (
    <div>
      <p className="hint">This area is exported from 250 m relief, interpolated. Generate high detail first for a sharp export.</p>
      <button disabled={!s.worldId || !area} onClick={() => area && void generateRegion(area)}>
        Generate high detail for this area
      </button>
      {s.candidate?.plan && !s.candidate.plan.refused && s.candidate.bounds === area && <p className="hint">{planSummary(s.candidate.plan)}</p>}
      {problem && <p className="hint error">{problem}</p>}
    </div>
  );
}
