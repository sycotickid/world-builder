import { useEffect, useMemo, useState } from "react";
import { Section } from "../../components/controls";
import { ANN_COLORS, type AnnProps, annProps, type AnnStyle, applyOverrides, featurePoints, labelKey, overrideOf } from "../../lib/annotations";
import { centroid, formatKm, formatKm2, pathLengthKm, sphericalAreaKm2 } from "../../lib/geo";
import { fetchVectors } from "../../lib/vectorCache";
import { flyTo } from "../../map/instance";
import { type MapTool, useStore } from "../../store";
import { clearLabelOverride, finishDraft, saveNow, setLabelOverride } from "./actions";
import { clickable } from "../../lib/a11y";

const DRAW_TOOLS: [MapTool, string, string][] = [
  ["inspect", "Select", "Click annotations or auto labels to select them"],
  ["pin", "Pin", "Click to drop a pin"],
  ["text", "Text", "Click to place a text label"],
  ["line", "Line", "Click vertices; double-click or Enter to finish"],
  ["polygon", "Polygon", "Click vertices; double-click or Enter to close"],
  ["move", "Move", "Click the new position for the selected item"],
];

interface SearchHit {
  name: string;
  kind: string;
  lon: number;
  lat: number;
}

function useSearchIndex(worldId: string | null, annotations: GeoJSON.FeatureCollection, enabled: boolean): SearchHit[] {
  const [remote, setRemote] = useState<SearchHit[]>([]);
  useEffect(() => {
    setRemote([]);
    if (!worldId || !enabled) return;
    let alive = true;
    const pick = (fc: GeoJSON.FeatureCollection, nameProp: string, kind: (f: GeoJSON.Feature) => string) =>
      fc.features.flatMap((f) => {
        const name = f.properties?.[nameProp];
        const pts = featurePoints(f.geometry);
        if (typeof name !== "string" || !pts.length) return [];
        const [lon, lat] = f.geometry.type === "Point" ? pts[0]! : centroid(pts);
        return [{ name, kind: kind(f), lon, lat }];
      });
    Promise.allSettled([fetchVectors(worldId, "labels"), fetchVectors(worldId, "settlements")]).then(([labels, settlements]) => {
      if (!alive) return;
      const hits: SearchHit[] = [];
      if (labels.status === "fulfilled") hits.push(...pick(applyOverrides(labels.value, annotations), "text", (f) => String(f.properties?.["kind"] ?? "label")));
      if (settlements.status === "fulfilled") hits.push(...pick(settlements.value, "name", (f) => `settlement · tier ${f.properties?.["tier"] ?? "?"}`));
      setRemote(hits);
    });
    return () => {
      alive = false;
    };
  }, [worldId, annotations, enabled]);

  return useMemo(() => {
    const own = annotations.features.flatMap((f) => {
      const p = annProps(f);
      const pts = featurePoints(f.geometry);
      if (!p || !pts.length) return [];
      const [lon, lat] = f.geometry.type === "Point" ? pts[0]! : centroid(pts);
      return [{ name: p.name, kind: `annotation · ${p.annType}`, lon, lat }];
    });
    return [...own, ...remote];
  }, [annotations, remote]);
}

function AnnotationEditor({ f }: { f: GeoJSON.Feature }) {
  const p = annProps(f)!;
  const edit = useStore((s) => s.editAnnotations);
  const select = useStore((s) => s.selectAnn);
  const radiusKm = useStore((s) => s.world?.radiusKm ?? 6371);
  const patch = (q: Partial<AnnProps>) => edit((fs) => fs.map((x) => (x.properties?.["id"] === p.id ? { ...x, properties: { ...x.properties, ...q } } : x)));
  const pts = featurePoints(f.geometry);
  return (
    <div className="subpanel">
      <div className="subpanel-head">
        <strong>{p.annType}</strong>
        <span className="row gap">
          <button className="small" onClick={() => pts[0] && flyTo(...centroid(pts))}>
            Zoom
          </button>
          <button
            className="danger small"
            onClick={() => {
              edit((fs) => fs.filter((x) => x.properties?.["id"] !== p.id));
              select(null);
            }}
          >
            Delete
          </button>
        </span>
      </div>
      <div className="field">
        <label>Name</label>
        <input aria-label="Name" value={p.name} onChange={(e) => patch({ name: e.target.value })} autoFocus />
      </div>
      <div className="field">
        <label>Colour</label>
        <div className="row gap">
          {ANN_COLORS.map((c) => (
            <button key={c} className={`swatch ${c === p.color ? "active" : ""}`} style={{ background: c }} onClick={() => patch({ color: c })} aria-label={c} />
          ))}
          <input aria-label="Custom colour" type="color" value={p.color} onChange={(e) => patch({ color: e.target.value })} />
        </div>
      </div>
      <div className="row gap">
        {(p.annType === "line" || p.annType === "polygon") && (
          <div className="field">
            <label>Style</label>
            <select aria-label="Style" value={p.style} onChange={(e) => patch({ style: e.target.value as AnnStyle })}>
              <option value="solid">Solid</option>
              <option value="dashed">Dashed</option>
              <option value="dotted">Dotted</option>
            </select>
          </div>
        )}
        <div className="field">
          <label>{p.annType === "text" ? "Text size" : p.annType === "pin" ? "Pin size" : "Width"}</label>
          <input aria-label={p.annType === "text" ? "Text size" : p.annType === "pin" ? "Pin size" : "Width"} type="number" min={1} max={12} value={p.size} onChange={(e) => patch({ size: Number(e.target.value) })} />
        </div>
      </div>
      {p.annType === "line" && <p className="hint">Length {formatKm(pathLengthKm(pts, radiusKm))}</p>}
      {p.annType === "polygon" && <p className="hint">Area {formatKm2(sphericalAreaKm2(pts.slice(0, -1), radiusKm))}</p>}
    </div>
  );
}

function AutoLabelEditor({ labelKeyStr, labels }: { labelKeyStr: string; labels: GeoJSON.FeatureCollection | null }) {
  const annotations = useStore((s) => s.annotations);
  const tool = useStore((s) => s.tool);
  const setTool = useStore((s) => s.setTool);
  const raw = labels?.features.find((f) => labelKey(f) === labelKeyStr);
  const ov = annotations.features.map(overrideOf).find((o) => o?.key === labelKeyStr) ?? null;
  const original = String(raw?.properties?.["text"] ?? labelKeyStr);
  return (
    <div className="subpanel">
      <div className="subpanel-head">
        <strong>Auto label · {String(raw?.properties?.["kind"] ?? "")}</strong>
        {ov && (
          <button className="small" onClick={() => clearLabelOverride(labelKeyStr)}>
            Reset
          </button>
        )}
      </div>
      <div className="field">
        <label>Text</label>
        <input aria-label="Text" value={ov?.text ?? original} onChange={(e) => setLabelOverride(labelKeyStr, { text: e.target.value === original ? undefined : e.target.value })} />
      </div>
      <div className="row gap">
        <button onClick={() => setLabelOverride(labelKeyStr, { hidden: !ov?.hidden })}>{ov?.hidden ? "Show" : "Hide"}</button>
        <button className={tool === "move" ? "active" : ""} onClick={() => setTool(tool === "move" ? "inspect" : "move")}>
          Move…
        </button>
      </div>
    </div>
  );
}

export function LabelsPanel() {
  const world = useStore((s) => s.world);
  const worldKind = useStore((s) => s.worldKind);
  const annotations = useStore((s) => s.annotations);
  const annotationsWorld = useStore((s) => s.annotationsWorld);
  const selectedAnn = useStore((s) => s.selectedAnn);
  const selectAnn = useStore((s) => s.selectAnn);
  const selectedLabel = useStore((s) => s.selectedLabel);
  const selectLabel = useStore((s) => s.selectLabel);
  const tool = useStore((s) => s.tool);
  const setTool = useStore((s) => s.setTool);
  const draft = useStore((s) => s.draft);
  const measure = useStore((s) => s.measure);
  const setMeasure = useStore((s) => s.setMeasure);
  const radiusKm = world?.radiusKm ?? 6371;
  const [query, setQuery] = useState("");
  const [labels, setLabels] = useState<GeoJSON.FeatureCollection | null>(null);
  const [labelFilter, setLabelFilter] = useState("");
  const editable = worldKind === "finished" && annotationsWorld === world?.id;
  const index = useSearchIndex(world?.id ?? null, annotations, query.length > 0);

  useEffect(() => {
    setLabels(null);
    if (!world || worldKind !== "finished") return;
    fetchVectors(world.id, "labels").then(setLabels, () => setLabels(null));
  }, [world, worldKind]);

  const hits = useMemo(() => {
    const q = query.trim().toLowerCase();
    if (!q) return [];
    return index.filter((h) => h.name.toLowerCase().includes(q)).slice(0, 30);
  }, [index, query]);

  const own = annotations.features.filter((f) => annProps(f));
  const selFeature = own.find((f) => f.properties?.["id"] === selectedAnn);
  const overrides = new Map(annotations.features.map(overrideOf).filter((o) => o !== null).map((o) => [o.key, o]));
  const autoList = (labels?.features ?? []).filter((f) => String(f.properties?.["text"] ?? "").toLowerCase().includes(labelFilter.toLowerCase())).slice(0, 200);

  const measureLen = pathLengthKm(measure, radiusKm);
  const measureArea = tool === "measure-area" ? sphericalAreaKm2(measure, radiusKm) : 0;

  return (
    <div>
      <Section title="Search">
        <input aria-label="Find a named feature" className="search" placeholder="Find a named feature…" value={query} onChange={(e) => setQuery(e.target.value)} disabled={!world} />
        {hits.length > 0 && (
          <ul className="list compact">
            {hits.map((h, i) => (
              <li key={i} {...clickable(() => flyTo(h.lon, h.lat, 4))}>
                <span>{h.name}</span>
                <span className="muted small">{h.kind}</span>
              </li>
            ))}
          </ul>
        )}
        {query && hits.length === 0 && <p className="hint">No matches.</p>}
      </Section>

      <Section title="Measure">
        <div className="row gap">
          <button className={tool === "measure-line" ? "active" : ""} disabled={!world} onClick={() => setTool(tool === "measure-line" ? "inspect" : "measure-line")}>
            Distance
          </button>
          <button className={tool === "measure-area" ? "active" : ""} disabled={!world} onClick={() => setTool(tool === "measure-area" ? "inspect" : "measure-area")}>
            Area
          </button>
          {measure.length > 0 && (
            <button className="small" onClick={() => setMeasure([])}>
              Clear
            </button>
          )}
        </div>
        {tool.startsWith("measure") && (
          <p className="hint">
            {measure.length < 2 ? "Click points on the map (great-circle segments)." : `${tool === "measure-area" ? "Perimeter" : "Distance"} ${formatKm(tool === "measure-area" ? pathLengthKm([...measure, measure[0]!], radiusKm) : measureLen)}`}
            {tool === "measure-area" && measure.length >= 3 && (
              <>
                <br />
                Area {formatKm2(measureArea)}
              </>
            )}
            <br />
            <span className="muted">Planet radius {Math.round(radiusKm).toLocaleString()} km</span>
          </p>
        )}
      </Section>

      <Section title="Annotations" actions={editable ? <button className="small" onClick={() => void saveNow()}>Save</button> : undefined}>
        {!editable ? (
          <p className="hint">Annotations are stored with finished worlds. Finish a world (Timeline → Finish world here) to draw on it.</p>
        ) : (
          <>
            <div className="toolbar">
              {DRAW_TOOLS.map(([t, name, tip]) => (
                <button key={t} className={tool === t ? "active" : ""} title={tip} onClick={() => setTool(t)}>
                  {name}
                </button>
              ))}
            </div>
            {(tool === "line" || tool === "polygon") && (
              <p className="hint">
                {draft.length} vertices · double-click or{" "}
                <button className="link" onClick={finishDraft}>
                  finish
                </button>{" "}
                · Esc cancels
              </p>
            )}
            {selFeature && <AnnotationEditor f={selFeature} />}
            {selectedLabel && <AutoLabelEditor labelKeyStr={selectedLabel} labels={labels} />}
            <ul className="list compact">
              {own.map((f) => {
                const p = annProps(f)!;
                return (
                  <li key={p.id} className={p.id === selectedAnn ? "selected" : ""} {...clickable(() => selectAnn(p.id), p.id === selectedAnn)}>
                    <span>
                      <span className="swatch-dot" style={{ background: p.color }} /> {p.name || "(unnamed)"}
                    </span>
                    <span className="muted small">{p.annType}</span>
                  </li>
                );
              })}
              {own.length === 0 && <li className="muted small">No annotations yet.</li>}
            </ul>
          </>
        )}
      </Section>

      {editable && labels && (
        <Section title={`Auto labels (${labels.features.length})`}>
          <input aria-label="Filter" className="search" placeholder="Filter…" value={labelFilter} onChange={(e) => setLabelFilter(e.target.value)} />
          <ul className="list compact scroll">
            {autoList.map((f) => {
              const key = labelKey(f);
              const ov = overrides.get(key);
              return (
                <li key={key} className={`${key === selectedLabel ? "selected" : ""} ${ov?.hidden ? "dim" : ""}`} {...clickable(() => selectLabel(key), key === selectedLabel)}>
                  <span>
                    {ov?.text ?? String(f.properties?.["text"] ?? "")}
                    {ov?.text ? <span className="muted small"> (renamed)</span> : null}
                  </span>
                  <span className="row gap">
                    <span className="muted small">{String(f.properties?.["kind"] ?? "")}</span>
                    <button
                      className="small"
                      onClick={(e) => {
                        e.stopPropagation();
                        setLabelOverride(key, { hidden: !ov?.hidden });
                      }}
                    >
                      {ov?.hidden ? "Show" : "Hide"}
                    </button>
                  </span>
                </li>
              );
            })}
          </ul>
        </Section>
      )}
    </div>
  );
}

