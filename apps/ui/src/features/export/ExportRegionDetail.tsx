import { useShallow } from "zustand/react/shallow";
import { ProgressBar } from "../../components/controls";
import { engineKind } from "../../engine";
import { useStore } from "../../store";
import type { Bounds } from "../../store/types";
import { areaDetail, benefitText, LOW_BENEFIT, totalBenefit, boxSizeKm, coveredShare, crossesAntimeridian, exportParts, exportRegion, generateRegion, planSummary, regionExportSize, regionsSupported, removeRegion, resolutionText } from "../explore/regionDetail";
import { cropApplies, exportPixelKm, exportUsesRelief, KINDS, REGION_MAX_PIXEL_KM } from "./kinds";

const sameBounds = (a: Bounds | null | undefined, b: Bounds | null | undefined) => !!a && !!b && a.every((v, i) => v === b[i]);

/** Resolution exports solve themselves outside high-detail areas (the web stops at 1 km). */
export function baseDetailText(): string {
  return engineKind === "wasm" ? "1 km" : "250 m";
}

/**
 * Export dialog row for high-detail areas: whether the export's crop gets the 62.5 m relief and,
 * when it would not, why (detail erosion off, pixels too coarse, a kind without detail relief,
 * still solving) with the one-click fix; or a button to generate high detail for the crop.
 */
export function ExportRegionDetail() {
  const s = useStore(
    useShallow((st) => ({
      draft: st.exportDraft,
      setExport: st.setExport,
      worldId: st.world?.id,
      radiusKm: st.world?.radiusKm,
      regions: st.detailRegions,
    })),
  );
  if (!s.worldId || !s.radiusKm || !regionsSupported()) return null;
  const radiusKm = s.radiusKm;
  const d = s.draft;
  const meta = KINDS[d.kind];
  const area: Bounds | null = cropApplies(d) && d.crop ? d.crop : null;
  const ready = s.regions.filter((r) => r.worldId === s.worldId && r.state === "ready");
  const base = baseDetailText();

  if (!area) {
    if (!ready.length) return null;
    if (!meta.opts.includes("detail")) return <NoDetailRelief label={meta.label} />;
    return (
      <div className="region-export" aria-label="High-detail areas for export">
        <p className="hint">High-detail areas sharpen only an export cropped to them.</p>
        {ready.flatMap((r, index) =>
          exportParts(r.bounds).map((part) => {
            const { widthKm, heightKm } = boxSizeKm(part.bounds, radiusKm);
            return (
              <button key={`${r.id}${part.label}`} className="small" onClick={() => exportRegion(r, part.bounds)}>
                Export high-detail area {index + 1}
                {part.label && ` ${part.label}`} ({Math.round(widthKm)} × {Math.round(heightKm)} km)
              </button>
            );
          }),
        )}
      </div>
    );
  }

  if (crossesAntimeridian(area)) return null;
  const { ready: share, solving } = areaDetail(s.regions, s.worldId, area);
  const usesDetail = meta.opts.includes("detail");
  const px = exportPixelKm(d, radiusKm);

  if (share > 0 && !usesDetail) return <NoDetailRelief label={meta.label} />;
  if (!usesDetail) return null;
  if (!exportUsesRelief(d))
    return share > 0 ? (
      <div className="region-export">
        <p className="hint warn" role="status">
          This layer has no relief in it, so the high-detail area does not change the file. Blend hillshade adds the relief.
        </p>
        <button className="small" onClick={() => s.setExport({ hillshade: true })}>
          Blend hillshade
        </button>
      </div>
    ) : null;

  if (solving.length) {
    const r = solving[0]!;
    return (
      <div className="job-inline" aria-label="High-detail progress for the export area">
        <span className="muted small">
          High detail is still solving here ({r.done}/{r.total}). Exporting now gives {base} relief there; wait until it is ready.{" "}
          <button className="link" onClick={() => void removeRegion(r.id)}>
            Cancel
          </button>
        </span>
        <ProgressBar fraction={r.total ? r.done / r.total : 0} label="High-detail progress" />
      </div>
    );
  }

  if (share > 0) {
    const size = regionExportSize(area, radiusKm);
    const sizeReaches = exportPixelKm({ ...d, ...size }, radiusKm) <= REGION_MAX_PIXEL_KM;
    const covering = ready.filter((r) => coveredShare([r], area) > 0);
    if (!d.detailErosion)
      return (
        <div className="region-export">
          <p className="hint warn" role="status">
            This area has 62.5 m high detail, but Detail erosion is off: the file would be interpolated from the plain terrain.
          </p>
          <button className="small" onClick={() => s.setExport({ detailErosion: true, ...(px > REGION_MAX_PIXEL_KM ? size : {}) })}>
            Use high detail
          </button>
        </div>
      );
    if (px > REGION_MAX_PIXEL_KM && sizeReaches)
      return (
        <div className="region-export">
          <p className="hint warn" role="status">
            At {Math.round(px * 1000)} m per pixel the 62.5 m detail is not used (it needs ≤ {REGION_MAX_PIXEL_KM * 1000} m per pixel).
          </p>
          <button className="small" onClick={() => s.setExport(size)}>
            Set {size.width} × {size.height} px
          </button>
        </div>
      );
    if (px > REGION_MAX_PIXEL_KM)
      return (
        <div className="region-export">
          <p className="hint warn" role="status">
            At {Math.round(px * 1000)} m per pixel the 62.5 m detail is not used, and this crop is too wide for ≤ {REGION_MAX_PIXEL_KM * 1000} m per pixel within {size.width} × {size.height} px. Export just the high-detail area instead.
          </p>
          {covering.flatMap((r) =>
            exportParts(r.bounds).map((part) => {
              const { widthKm, heightKm } = boxSizeKm(part.bounds, radiusKm);
              return (
                <button key={`${r.id}${part.label}`} className="small" onClick={() => exportRegion(r, part.bounds)}>
                  Export just the high-detail area{part.label && ` ${part.label}`} ({Math.round(widthKm)} × {Math.round(heightKm)} km)
                </button>
              );
            }),
          )}
        </div>
      );
    const pct = Math.round(share * 100);
    const rugged = covering.length === 1 ? ` ${benefitText(covering[0]!.benefit, "that area", covering[0]!.lowland)}` : covering.some((r) => (r.lowland ?? 0) > 0) ? " Water and flat land keep their plain surface." : " Only rugged land gets it; low land and water keep their plain surface.";
    if (pct >= 100)
      return (
        <p className="hint" role="status">
          The high-detail area covers the whole image: 62.5 m detail erosion.{rugged} The export result says exactly what the file contains.
        </p>
      );
    return <GenerateOffer area={area} text={`The high-detail area covers about ${pct}% of the image (62.5 m detail erosion); the rest gets ${base}.${rugged} Generate high detail for the whole crop for a sharp export.`} />;
  }

  if (px > REGION_MAX_PIXEL_KM) return null;
  return <GenerateOffer area={area} text={`This area has no high detail: it is exported from ${base} relief, interpolated. Generate high detail first for a sharp export.`} />;
}

function NoDetailRelief({ label }: { label: string }) {
  return (
    <p className="hint warn" role="status">
      {label} does not use detail relief, so high-detail areas are not in this file. Heightmaps, colour maps and normal maps use them.
    </p>
  );
}

/** Explanation and a button that generates high detail for the export's crop. */
function GenerateOffer({ area, text }: { area: Bounds; text: string }) {
  const candidate = useStore((st) => st.regionCandidate);
  const c = sameBounds(candidate?.bounds, area) ? candidate : null;
  const problem = c ? (c.plan?.refused ?? c.error) : null;
  return (
    <div className="region-export">
      <p className="hint">{text}</p>
      <button className="small" disabled={!!c?.generating} onClick={() => void generateRegion(area)}>
        Generate high detail for this area
      </button>
      {c?.plan && !c.plan.refused && <p className={totalBenefit(c.plan) < LOW_BENEFIT ? "hint warn" : "hint"}>{planSummary(c.plan)}</p>}
      {problem && <p className="hint error">{problem}</p>}
    </div>
  );
}

/** What an exported file's relief really is (from the engine's report). */
export function exportDetailText(detail: { km: number | null; levels: { km: number | null; share: number; lowland?: boolean }[] }): string {
  const lowland = detail.levels.some((l) => l.lowland);
  const plain = lowland ? "plain surface (flat land, water, or low relief outside high-detail areas)" : "no detail erosion (low relief or water)";
  const name = (l: { km: number | null; lowland?: boolean }) => (l.km === null ? plain : l.lowland ? `${resolutionText(l.km)} lowland valleys and floodplains` : `${resolutionText(l.km)} detail erosion`);
  if (detail.levels.length <= 1) return `Relief in the file: ${name(detail.levels[0] ?? { km: detail.km })}.`;
  const parts = detail.levels.map((l) => `${name(l)} over ${Math.round(l.share * 100)}%`);
  return `Relief in the file: ${parts.join(", ")}.`;
}
