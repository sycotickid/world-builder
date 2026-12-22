import type { BranchInfo, Marker, Metrics } from "@terraforge/engine-api";
import { type KeyboardEvent as ReactKeyboardEvent, type PointerEvent as ReactPointerEvent, lazy, Suspense, useEffect, useLayoutEffect, useMemo, useState } from "react";
import { Segmented } from "../../components/controls";
import { flyTo } from "../../map/instance";
import { useStore } from "../../store";
import { prepareFrameExport } from "../export/actions";
import { useDragResize } from "../../lib/useDragResize";
import { cancelScheduledFrame, continueHere, finishHere, openFinished, resumeHistory, scheduleFrame, snapTime, switchBranch } from "./actions";

const ForkDialog = lazy(() => import("./ForkDialog").then((m) => ({ default: m.ForkDialog })));

const GUTTER = 128;
const ROW = 20;
const LANE = 16;

interface MetricRow {
  key: keyof Metrics;
  name: string;
  color: string;
  fmt: (v: number) => string;
}

const METRICS: MetricRow[] = [
  { key: "landFraction", name: "Land", color: "#7bc96f", fmt: (v) => `${(v * 100).toFixed(0)}%` },
  { key: "continentCount", name: "Continents", color: "#f6c85f", fmt: (v) => v.toFixed(0) },
  { key: "largestLandmassShare", name: "Largest share", color: "#ff8c42", fmt: (v) => `${(v * 100).toFixed(0)}%` },
  { key: "co2Ppm", name: "CO₂", color: "#a78bfa", fmt: (v) => `${v.toFixed(0)} ppm` },
  { key: "estGlobalTempC", name: "Temperature", color: "#ef476f", fmt: (v) => `${v.toFixed(1)} °C` },
];

const MARKER_STYLE: Record<Marker["kind"], { icon: string; color: string; name: string }> = {
  supercontinent: { icon: "◉", color: "#ff8c42", name: "Supercontinent" },
  dispersal: { icon: "✳", color: "#4cc9f0", name: "Max dispersal" },
  snowball: { icon: "❄", color: "#e0f2ff", name: "Snowball risk" },
  rift: { icon: "⋀", color: "#ef476f", name: "Rift" },
  collision: { icon: "✕", color: "#ffd166", name: "Collision" },
  reorganisation: { icon: "↻", color: "#90e0ef", name: "Plate reorganisation" },
  subduction: { icon: "⌄", color: "#c77dff", name: "Subduction begins" },
  lip: { icon: "▲", color: "#e76f51", name: "Large igneous province" },
};

/**
 * Width of an element attached through the returned callback ref. Re-observes whenever the element
 * changes (the chart unmounts while the dock is hidden).
 */
function useWidth(): [number, (el: HTMLDivElement | null) => void] {
  const [w, setW] = useState(600);
  const [el, setEl] = useState<HTMLDivElement | null>(null);
  useLayoutEffect(() => {
    if (!el) return;
    setW(Math.max(100, el.getBoundingClientRect().width || 600));
    const ro = new ResizeObserver(([e]) => e && setW(Math.max(100, e.contentRect.width)));
    ro.observe(el);
    return () => ro.disconnect();
  }, [el]);
  return [w, setEl];
}

/** Enter/Space activation for SVG and other non-button clickables. */
function onActivate(fn: () => void) {
  return (e: ReactKeyboardEvent) => {
    if (e.key === "Enter" || e.key === " ") {
      e.preventDefault();
      e.stopPropagation();
      fn();
    }
  };
}

function niceTicks(max: number, px: number): number[] {
  const target = Math.max(2, Math.floor(px / 80));
  const raw = max / target;
  const mag = 10 ** Math.floor(Math.log10(Math.max(raw, 1e-9)));
  const step = [1, 2, 5, 10].map((m) => m * mag).find((s) => s >= raw) ?? raw;
  const out: number[] = [];
  for (let t = 0; t <= max + 1e-9; t += step) out.push(Math.round(t * 100) / 100);
  return out;
}

function sparkPath(metrics: Metrics[], key: keyof Metrics, x: (t: number) => number, h: number): { d: string; min: number; max: number } {
  const vals = metrics.map((m) => m[key]);
  let min = Math.min(...vals);
  let max = Math.max(...vals);
  if (!Number.isFinite(min)) return { d: "", min: 0, max: 0 };
  if (max - min < 1e-9) {
    min -= 1;
    max += 1;
  }
  const y = (v: number) => h - 3 - ((v - min) / (max - min)) * (h - 6);
  const d = metrics.map((m, i) => `${i ? "L" : "M"}${x(m.timeMyr).toFixed(1)},${y(m[key]).toFixed(1)}`).join("");
  return { d, min, max };
}

function nearest(metrics: Metrics[], t: number): Metrics | undefined {
  let best: Metrics | undefined;
  for (const m of metrics) if (!best || Math.abs(m.timeMyr - t) < Math.abs(best.timeMyr - t)) best = m;
  return best;
}

/** Lane order: depth-first from the root so children sit under their parents. */
function laneOrder(branches: BranchInfo[]): BranchInfo[] {
  const out: BranchInfo[] = [];
  const visit = (parent: number | null) => {
    for (const b of branches.filter((x) => x.parent === parent).sort((a, c) => a.forkMyr - c.forkMyr || a.id - c.id)) {
      out.push(b);
      visit(b.id);
    }
  };
  visit(null);
  for (const b of branches) if (!out.includes(b)) out.push(b);
  return out;
}

export function TimelinePanel() {
  const open = useStore((s) => s.timelineOpen);
  const height = useStore((s) => s.timelineHeight);
  const setDock = useStore((s) => s.setTimelineDock);
  const project = useStore((s) => s.project);
  const timeline = useStore((s) => s.timeline);
  const branchId = useStore((s) => s.branchId);
  const scrub = useStore((s) => s.scrubMyr);
  const setScrub = useStore((s) => s.setScrub);
  const world = useStore((s) => s.world);
  const worldKind = useStore((s) => s.worldKind);
  const worldRef = useStore((s) => s.worldRef);
  const baseLayer = useStore((s) => s.baseLayer);
  const setMap = useStore((s) => s.setMap);
  const busy = useStore((s) => s.job !== null);
  const [addMyr, setAddMyr] = useState(100);
  const [forkOpen, setForkOpen] = useState(false);
  const closeFork = () => setForkOpen(false);
  const [width, chartRef] = useWidth();

  const branches = useMemo(() => laneOrder(project?.branches ?? []), [project]);
  const branch = project?.branches.find((b) => b.id === branchId);
  const maxT = Math.max(1, project?.config.timeline.durationMyr ?? 0, ...branches.map((b) => b.endMyr), timeline?.endMyr ?? 0);
  const x = (t: number) => (t / maxT) * (width - 28) + 8;
  const metrics = timeline?.metrics ?? [];
  const current = nearest(metrics, scrub);

  useEffect(() => cancelScheduledFrame, []);

  const scrubTo = (t: number) => {
    const s = snapTime(t);
    setScrub(s);
    scheduleFrame(s);
  };

  const onPointer = (e: ReactPointerEvent<SVGSVGElement>) => {
    if (e.type === "pointerdown") (e.target as Element).setPointerCapture?.(e.pointerId);
    else if (!(e.buttons & 1)) return;
    if (!timeline) return;
    const rect = e.currentTarget.getBoundingClientRect();
    scrubTo(((e.clientX - rect.left - 8) / (width - 28)) * maxT);
  };

  const startResize = useDragResize((_dx, dy, h0: number) => setDock({ height: h0 - dy }), () => height);

  const onChartKey = (e: ReactKeyboardEvent<SVGSVGElement>) => {
    if (!timeline) return;
    const step = project?.config.timeline.frameIntervalMyr ?? 1;
    const big = e.shiftKey ? 10 : 1;
    const to =
      e.key === "ArrowLeft" ? scrub - step * big : e.key === "ArrowRight" ? scrub + step * big : e.key === "Home" ? timeline.startMyr : e.key === "End" ? timeline.endMyr : null;
    if (to === null) return;
    e.preventDefault();
    scrubTo(to);
  };

  if (!open) return null;

  const markersY = 14;
  const axisY = 30;
  const sparkTop = axisY + 18;
  const laneTop = sparkTop + METRICS.length * ROW + 8;
  const svgH = laneTop + Math.max(1, branches.length) * LANE + 6;
  const ticks = niceTicks(maxT, width);
  const canAct = !!project && !!timeline && !busy && timeline.endMyr > 0;
  const incomplete = !!project && !!branch && branch.parent === null && branch.endMyr < project.config.timeline.durationMyr;

  return (
    <section className="timeline" style={{ height }}>
      <div className="timeline-resize" onPointerDown={startResize} title="Drag to resize" role="separator" aria-orientation="horizontal" aria-label="Resize timeline" />
      <header className="timeline-head">
        <strong>Timeline</strong>
        {project ? (
          <>
            <select value={branchId} onChange={(e) => switchBranch(Number(e.target.value))} title="Branch" aria-label="Branch">
              {branches.map((b) => (
                <option key={b.id} value={b.id}>
                  {b.name}
                </option>
              ))}
            </select>
            <span className="time-readout">{scrub.toFixed(0)} Myr</span>
            <Segmented
              value={baseLayer}
              options={[
                ["plates", "Plates"],
                ["elevation", "Elevation"],
              ]}
              onChange={(v) => setMap({ baseLayer: v })}
            />
            <span className="spacer" />
            {incomplete && (
              <button disabled={busy} onClick={() => void resumeHistory()} title="Run the branch up to the configured duration">
                Resume
              </button>
            )}
            <button className="accent" disabled={!canAct} onClick={() => void finishHere(scrub)} title="Run Phase F (terrain, climate, water, biomes, people) at this time">
              Finish world here
            </button>
            <span className="inline-group">
              <button disabled={!canAct} onClick={() => void continueHere(addMyr)} title="Extend this branch with the same parameters">
                Continue
              </button>
              <input type="number" min={5} step={5} value={addMyr} onChange={(e) => setAddMyr(Number(e.target.value))} aria-label="Myr to continue by" />
              <span className="muted small">Myr</span>
            </span>
            <button disabled={!canAct} onClick={() => setForkOpen(true)} title="Start a new branch from this time with changed parameters">
              Fork…
            </button>
            <button disabled={!canAct} onClick={() => prepareFrameExport(scrub)} title="Export plates, crust age and elevation for this frame">
              Export frame
            </button>
          </>
        ) : (
          <span className="muted small">Create a project in Setup to build its history.</span>
        )}
        <button className="icon" onClick={() => setDock({ open: false })} title="Hide timeline" aria-label="Hide timeline">
          ▾
        </button>
      </header>

      {!project && <div className="timeline-empty muted">No history yet. Set up a planet, then “Create & run history”.</div>}
      <div className="timeline-body" style={{ display: project ? undefined : "none" }}>
        <div className="timeline-gutter" style={{ width: GUTTER }}>
          <div style={{ height: sparkTop }} className="gutter-head muted small">
            {current ? `t = ${current.timeMyr.toFixed(0)} Myr · ${current.plateCount} plates` : ""}
          </div>
          {METRICS.map((m) => (
            <div key={m.key} className="gutter-row" style={{ height: ROW }}>
              <span style={{ color: m.color }}>{m.name}</span>
              <span>{current ? m.fmt(current[m.key]) : "–"}</span>
            </div>
          ))}
          <div style={{ height: 8 }} />
          {branches.map((b) => (
            <button
              key={b.id}
              type="button"
              className={`gutter-row lane-name ${b.id === branchId ? "active" : ""}`}
              style={{ height: LANE }}
              aria-pressed={b.id === branchId}
              onClick={() => switchBranch(b.id)}
            >
              {b.name}
            </button>
          ))}
        </div>

        <div className="timeline-chart" ref={chartRef}>
          <svg
            width={width}
            height={svgH}
            onPointerDown={onPointer}
            onPointerMove={onPointer}
            onKeyDown={onChartKey}
            tabIndex={0}
            role="slider"
            aria-label="Timeline scrubber"
            aria-valuemin={timeline?.startMyr ?? 0}
            aria-valuemax={timeline?.endMyr ?? 0}
            aria-valuenow={scrub}
            aria-valuetext={`${scrub.toFixed(0)} Myr`}
          >
            {/* axis */}
            <line x1={x(0)} x2={x(maxT)} y1={axisY} y2={axisY} className="axis" />
            {ticks.map((t) => (
              <g key={t}>
                <line x1={x(t)} x2={x(t)} y1={axisY} y2={axisY + 4} className="axis" />
                <text x={x(t)} y={axisY + 14} className="tick-label" textAnchor="middle">
                  {t}
                </text>
              </g>
            ))}
            {timeline && <rect x={x(timeline.startMyr)} y={axisY - 2} width={Math.max(0, x(timeline.endMyr) - x(timeline.startMyr))} height={4} className="axis-filled" />}

            {/* finished-world pins for the active branch */}
            {branch?.worlds.map((w) => (
              <g
                key={w.worldId}
                className={`pin ${world?.id === w.worldId ? "active" : ""} ${w.pending ? "pending" : ""}`}
                transform={`translate(${x(w.timeMyr)},${axisY - 9})`}
                tabIndex={0}
                role="button"
                aria-label={`Open finished world at ${w.timeMyr} Myr`}
                onKeyDown={onActivate(() => void openFinished(w.worldId, branchId, w.timeMyr, w.pending))}
                onPointerDown={(e) => {
                  e.stopPropagation();
                  cancelScheduledFrame();
                  void openFinished(w.worldId, branchId, w.timeMyr, w.pending);
                }}
              >
                <title>
                  Finished world @ {w.timeMyr} Myr{w.pending ? " (saved; rebuilt when opened)" : ""}
                </title>
                <path d="M0,-6 L5,0 L0,6 L-5,0 Z" />
              </g>
            ))}

            {/* markers */}
            {timeline?.markers.map((m, i) => {
              const st = MARKER_STYLE[m.kind];
              return (
                <text
                  key={i}
                  x={x(m.timeMyr)}
                  y={markersY}
                  textAnchor="middle"
                  className="marker"
                  fill={st.color}
                  tabIndex={0}
                  role="button"
                  aria-label={`${st.name}: ${m.label} (${m.timeMyr} Myr)`}
                  onKeyDown={onActivate(() => {
                    scrubTo(m.timeMyr);
                    if (m.lat !== null && m.lon !== null) flyTo(m.lon, m.lat, 2);
                  })}
                  onPointerDown={(e) => {
                    e.stopPropagation();
                    scrubTo(m.timeMyr);
                    if (m.lat !== null && m.lon !== null) flyTo(m.lon, m.lat, 2);
                  }}
                >
                  <title>
                    {st.name}: {m.label} ({m.timeMyr} Myr)
                  </title>
                  {st.icon}
                </text>
              );
            })}

            {/* sparklines */}
            {METRICS.map((m, i) => {
              const top = sparkTop + i * ROW;
              const p = sparkPath(metrics, m.key, x, ROW);
              return (
                <g key={m.key} transform={`translate(0,${top})`}>
                  <line x1={x(0)} x2={x(maxT)} y1={ROW - 0.5} y2={ROW - 0.5} className="row-line" />
                  <path d={p.d} stroke={m.color} className="spark" />
                </g>
              );
            })}

            {/* branch graph */}
            {branches.map((b, i) => {
              const y = laneTop + i * LANE + LANE / 2;
              const pi = branches.findIndex((p) => p.id === b.parent);
              const py = pi >= 0 ? laneTop + pi * LANE + LANE / 2 : y;
              const active = b.id === branchId;
              return (
                <g
                  key={b.id}
                  className={`lane ${active ? "active" : ""}`}
                  onPointerDown={(e) => {
                    if (b.id !== branchId) {
                      e.stopPropagation();
                      switchBranch(b.id);
                    }
                  }}
                >
                  {pi >= 0 && <path d={`M${x(b.forkMyr)},${py} C${x(b.forkMyr) + 10},${py} ${x(b.forkMyr) - 2},${y} ${x(b.forkMyr) + 10},${y}`} className="lane-link" />}
                  <line x1={x(b.forkMyr) + (pi >= 0 ? 10 : 0)} x2={Math.max(x(b.endMyr), x(b.forkMyr) + 10)} y1={y} y2={y} className="lane-line" />
                  <circle cx={x(b.forkMyr)} cy={py} r={3} className="lane-dot" />
                  {b.worlds.map((w) => (
                    <path
                      key={w.worldId}
                      d={`M${x(w.timeMyr)},${y - 5} l4,5 l-4,5 l-4,-5 Z`}
                      className={`pin ${worldKind === "finished" && worldRef?.branchId === b.id && world?.id === w.worldId ? "active" : ""} ${w.pending ? "pending" : ""}`}
                      tabIndex={0}
                      role="button"
                      aria-label={`Open ${b.name} finished world at ${w.timeMyr} Myr`}
                      onKeyDown={onActivate(() => void openFinished(w.worldId, b.id, w.timeMyr, w.pending))}
                      onPointerDown={(e) => {
                        e.stopPropagation();
                        cancelScheduledFrame();
                        void openFinished(w.worldId, b.id, w.timeMyr, w.pending);
                      }}
                    >
                      <title>
                        {b.name}: finished world @ {w.timeMyr} Myr{w.pending ? " (saved; rebuilt when opened)" : ""}
                      </title>
                    </path>
                  ))}
                </g>
              );
            })}

            {/* scrubber */}
            {timeline && (
              <g className="scrubber" transform={`translate(${x(scrub)},0)`}>
                <line y1={axisY - 12} y2={svgH} />
                <path d={`M-5,${axisY - 14} L5,${axisY - 14} L0,${axisY - 6} Z`} />
              </g>
            )}
          </svg>
        </div>
      </div>
      {forkOpen && project && (
        <Suspense fallback={null}>
          <ForkDialog tMyr={scrub} onClose={closeFork} />
        </Suspense>
      )}
    </section>
  );
}
