import { CROPPABLE_PROJECTIONS, type ExportKind, type ProjectionId } from "@terraforge/engine-api";
import { Num, ProgressBar, Section, Select, Toggle } from "../../components/controls";
import { engineKind } from "../../engine";
import { wrapLon } from "../../lib/geo";
import { viewCenter, viewCrop } from "../../map/instance";
import { useShallow } from "zustand/react/shallow";
import { useStore } from "../../store";
import { chooseOutput, runExport } from "./actions";
import { ExportRegionDetail, exportDetailText } from "./ExportRegionDetail";
import { coveredShare, crossesAntimeridian, exportOwnResM, exportParts } from "../explore/regionDetail";
import { cropApplies, detailEstimate, exportPixelKm, EXPORT_VECTORS, isCentered, KIND_GROUPS, KINDS, kindDefaults, projectionLabel, PROJECTIONS, RESOLUTIONS } from "./kinds";

export function ExportPanel() {
  const d = useStore((s) => s.exportDraft);
  const set = useStore((s) => s.setExport);
  const setResult = useStore((s) => s.setExportResult);
  const result = useStore((s) => s.exportResult);
  const job = useStore(useShallow((s) => (s.job ? { kind: s.job.kind, stage: s.job.stage, fraction: Math.round(s.job.fraction * 200) / 200 } : null)));
  const world = useStore((s) => s.world);
  const worldKind = useStore((s) => s.worldKind);
  const project = useStore((s) => s.project);
  const meta = KINDS[d.kind];
  const has = (o: (typeof meta.opts)[number]) => meta.opts.includes(o);
  const resKey = `${d.width}x${d.height}`;
  const isHistory = has("history");
  const needsFinished = !isHistory && d.kind !== "worldFile";
  const cropOn = cropApplies(d);
  const regions = useStore((s) => s.detailRegions);
  const solved = world ? regions.filter((r) => r.worldId === world.id && r.state === "ready" && r.resM <= exportOwnResM(exportPixelKm(d, world.radiusKm))) : [];
  const solvedShare = cropOn && d.crop ? coveredShare(solved, d.crop) : 0;
  const crossing = cropOn && !!d.crop && crossesAntimeridian(d.crop);

  return (
    <div>
      <Section title="Export">
        <div className="field">
          <label htmlFor="exp-kind">Kind</label>
          <select
            id="exp-kind"
            value={d.kind}
            onChange={(e) => {
              const kind = e.target.value as ExportKind;
              // Each kind starts from its own defaults; the previous kind's result is cleared.
              const defaults = kindDefaults(kind);
              set({ kind, outPath: "", ...(defaults.layer ? { layer: defaults.layer } : {}) });
              setResult(null);
            }}
          >
            {KIND_GROUPS.map((g) => (
              <optgroup key={g} label={g}>
                {(Object.keys(KINDS) as ExportKind[])
                  .filter((k) => KINDS[k].group === g)
                  .map((k) => (
                    <option key={k} value={k}>
                      {KINDS[k].label}
                    </option>
                  ))}
              </optgroup>
            ))}
          </select>
          {meta.note && <p className="hint">{meta.note}</p>}
        </div>
        <p className="hint">
          Source:{" "}
          {world ? (
            <>
              {worldKind === "finished" ? "finished world" : worldKind === "frame" ? "history frame" : "plate preview"} <code>{world.id}</code>
            </>
          ) : (
            "none"
          )}
          {needsFinished && worldKind !== "finished" && world && <span className="warn"> · this export expects a finished world</span>}
        </p>

        {has("layer") && meta.layers && (
          <Select label="Layer" value={d.layer ?? meta.layers[0]!} options={meta.layers.map((l) => [l, l] as const)} onChange={(layer) => set({ layer })} />
        )}

        {has("history") && (
          <div className="row gap">
            <div className="field">
              <label>Branch</label>
              <select aria-label="Branch" value={d.branchId ?? 0} onChange={(e) => set({ branchId: Number(e.target.value) })}>
                {project?.branches.map((b) => (
                  <option key={b.id} value={b.id}>
                    {b.name}
                  </option>
                ))}
              </select>
            </div>
            <div className="field">
              <label>{has("range") ? "From (Myr)" : "Time (Myr)"}</label>
              <input aria-label={has("range") ? "From (Myr)" : "Time (Myr)"} type="number" value={d.fromMyr ?? 0} onChange={(e) => set({ fromMyr: Number(e.target.value) })} />
            </div>
            {has("range") && (
              <div className="field">
                <label>To (Myr)</label>
                <input aria-label="To (Myr)" type="number" value={d.toMyr ?? 0} onChange={(e) => set({ toMyr: Number(e.target.value) })} />
              </div>
            )}
          </div>
        )}
      </Section>

      {(has("projection") || has("resolution") || has("crop")) && (
        <Section title="Geometry">
          {has("projection") && d.kind !== "cubeMap" && (
            <Select
              label="Projection"
              value={d.projection}
              options={PROJECTIONS}
              onChange={(projection: ProjectionId) => set({ projection })}
            />
          )}
          {has("projection") && isCentered(d.projection) && (
            <>
              <div className="row gap">
                <div className="field">
                  <label>Centre lat</label>
                  <input aria-label="Centre lat" type="number" value={d.centerLat ?? 0} step={0.1} onChange={(e) => set({ centerLat: Number(e.target.value) })} />
                </div>
                <div className="field">
                  <label>Centre lon</label>
                  <input aria-label="Centre lon" type="number" value={d.centerLon ?? 0} step={0.1} onChange={(e) => set({ centerLon: Number(e.target.value) })} />
                </div>
                <button
                  className="small self-end"
                  onClick={() => {
                    const c = viewCenter();
                    if (c) set({ centerLat: Math.round(c[1] * 100) / 100, centerLon: Math.round(wrapLon(c[0]) * 100) / 100 });
                  }}
                >
                  Map centre
                </button>
              </div>
              {d.projection === "azimuthalEquidistant" && (
                <Num label="Radius" unit="°" min={1} max={180} step={1} value={d.radiusDeg ?? 30} onChange={(radiusDeg) => set({ radiusDeg })} tip="Angular radius of the regional crop around the centre." />
              )}
            </>
          )}
          {has("resolution") && (
            <>
              <div className="field">
                <label>Resolution</label>
                <select aria-label="Resolution"
                  value={RESOLUTIONS.some((r) => `${r.w}x${r.h}` === resKey) ? resKey : "custom"}
                  onChange={(e) => {
                    const r = RESOLUTIONS.find((x) => `${x.w}x${x.h}` === e.target.value);
                    if (r) set({ width: r.w, height: r.h });
                  }}
                >
                  {RESOLUTIONS.map((r) => (
                    <option key={r.label} value={`${r.w}x${r.h}`}>
                      {r.label}
                    </option>
                  ))}
                  <option value="custom">Custom</option>
                </select>
              </div>
              <div className="row gap">
                <div className="field">
                  <label>Width</label>
                  <input aria-label="Width" type="number" min={16} value={d.width} onChange={(e) => set({ width: Math.max(16, Math.round(Number(e.target.value))) })} />
                </div>
                <div className="field">
                  <label>Height</label>
                  <input aria-label="Height" type="number" min={16} value={d.height} onChange={(e) => set({ height: Math.max(16, Math.round(Number(e.target.value))) })} />
                </div>
              </div>
            </>
          )}
          {has("crop") && (
            <>
              <Toggle
                label="Crop to current map view"
                checked={cropOn && !!d.crop}
                disabled={!cropOn}
                onChange={(on) => set({ crop: on ? (viewCrop() ?? undefined) : undefined })}
              />
              {!cropOn && (
                <p className="hint">
                  Cropping isn't available in the {projectionLabel(d.projection)} projection. Choose {CROPPABLE_PROJECTIONS.map(projectionLabel).join(" or ")} to crop{d.crop ? "; your crop is kept" : ""}.
                </p>
              )}
              {cropOn && d.crop && (
                <p className="hint">
                  W {d.crop[0]}° S {d.crop[1]}° E {d.crop[2]}° N {d.crop[3]}°{" "}
                  <button className="link" onClick={() => set({ crop: viewCrop() ?? undefined })}>
                    update from view
                  </button>
                </p>
              )}
            </>
          )}
          <ExportRegionDetail />
        </Section>
      )}

      {(has("heightmap") || has("step") || has("vectors") || has("title") || has("hillshade") || has("detail")) && (
        <Section title="Options">
          {has("heightmap") && (
            <>
              <Toggle
                label="Normalize to full range"
                checked={!!d.normalize}
                onChange={(normalize) => set({ normalize })}
                tip="Stretch min…max elevation to the full integer range. Off writes metres (with a fixed offset for integer formats)."
              />
              <Toggle label="Include bathymetry" checked={!!d.includeBathymetry} onChange={(includeBathymetry) => set({ includeBathymetry })} tip="Off clamps the sea floor to sea level." />
            </>
          )}
          {has("step") && <Num label="Step" unit="m" min={10} max={5000} step={10} value={d.stepM ?? 500} onChange={(stepM) => set({ stepM })} />}
          {has("vectors") && (
            <div className="field">
              <label>Vectors</label>
              <div className="checks">
                {EXPORT_VECTORS.map((v) => (
                  <label key={v} className="toggle">
                    <input
                      type="checkbox"
                      checked={d.vectors?.includes(v) ?? false}
                      onChange={(e) => set({ vectors: e.target.checked ? [...(d.vectors ?? []), v] : (d.vectors ?? []).filter((x) => x !== v) })}
                    />
                    <span>{v}</span>
                  </label>
                ))}
              </div>
            </div>
          )}
          {has("title") && (
            <div className="field">
              <label htmlFor="exp-title">Title</label>
              <input id="exp-title" value={d.title ?? ""} placeholder={project?.name} onChange={(e) => set({ title: e.target.value })} />
            </div>
          )}
          {has("hillshade") && <Toggle label="Blend hillshade" checked={!!d.hillshade} onChange={(hillshade) => set({ hillshade })} />}
          {has("detail") && (
            <>
              <Toggle
                label="Detail erosion"
                checked={!!d.detailErosion}
                onChange={(detailErosion) => set({ detailErosion })}
                tip="Ridge-and-spur mountains with dendritic valleys from a stream-power erosion solve (≤ 2 km per pixel only). Much slower than a plain export."
              />
              {d.detailErosion && world && <p className="hint">{detailEstimate(d, engineKind === "wasm", world.radiusKm, solvedShare).text}</p>}
            </>
          )}
        </Section>
      )}

      <Section title="Output">
        <div className="row gap">
          <input aria-label="Output path" className="grow" readOnly value={d.outPath} placeholder={meta.ext ? `file.${meta.ext}` : "folder"} />
          <button onClick={() => void chooseOutput()}>{meta.ext ? "Save as…" : "Folder…"}</button>
        </div>
        {job?.kind === "export" && (
          <div className="job-inline">
            <span className="muted small">{job.stage}</span>
            <ProgressBar fraction={job.fraction} />
          </div>
        )}
        {crossing && d.crop && (
          <div className="region-export">
            <p className="hint warn" role="status">
              Export is off: the crop crosses the 180° meridian, which an export crop cannot. Export the parts on each side separately.
            </p>
            {exportParts(d.crop).map((part) => (
              <button key={part.label} className="small" onClick={() => set({ crop: part.bounds })}>
                Crop to the part {part.label}
              </button>
            ))}
          </div>
        )}
        <button className="primary" disabled={!!job || !d.outPath || crossing} onClick={() => void runExport()}>
          Export
        </button>
        {result && (
          <div className="result">
            <p className="muted small">
              {result.files.length} file(s) · {(result.millis / 1000).toFixed(1)} s
            </p>
            {result.detail && <p className="small">{exportDetailText(result.detail)}</p>}
            <ul className="files">
              {result.files.map((f) => (
                <li key={f}>
                  <code>{f}</code>
                </li>
              ))}
            </ul>
          </div>
        )}
      </Section>
    </div>
  );
}
