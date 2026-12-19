import type { ChronicleChapter, ChronicleDoc, ChronicleEdits, ChronicleEvent, ChroniclePart, CivilizationEdit } from "@terraforge/engine-api";
import { memo, type PointerEvent as RPointerEvent, type ReactNode, useEffect, useMemo, useRef, useState } from "react";
import { useStore } from "../../store";
import { backToWorld, exportChronicle, flyToKey, jumpToPlateTime, loadChronicle, saveEdits } from "./actions";
import { chron, kyrText, nameOf, plain, spans, substitutions, useChronicle } from "./state";

const EVENT_COLORS: Record<string, string> = {
  climate: "#7fc8ff",
  geology: "#c79bff",
  founding: "#ffe08a",
  abandonment: "#c9b8a0",
  route: "#e0a96d",
  landfall: "#6fe0b0",
  expansion: "#9be07a",
  decline: "#ff9f6b",
  collapse: "#ff5d5d",
  migration: "#ff4d5e",
  culture: "#f3c969",
};

/** Docked right-hand chronicle: era ribbon, the written history, editing and exports. */
export function ChroniclePanel() {
  const open = useStore((s) => s.chronicleOpen);
  const setOpen = useStore((s) => s.setChronicleOpen);
  const world = useStore((s) => s.world);
  const worldKind = useStore((s) => s.worldKind);
  // Narrow selectors: the migration animation time (`animKyr`, set every frame while playing)
  // is read only by the map sync, so the panel does not re-render 60 times a second.
  const doc = useChronicle((s) => s.doc);
  const edits = useChronicle((s) => s.edits);
  const error = useChronicle((s) => s.error);
  const worldId = useChronicle((s) => s.worldId);
  const playing = useChronicle((s) => s.playing);
  const era = useChronicle((s) => s.era);
  const follow = useChronicle((s) => s.follow);
  const selected = useChronicle((s) => s.selected);
  const width = useChronicle((s) => s.width);
  const collapsed = useChronicle((s) => s.collapsed);
  const body = useRef<HTMLDivElement>(null);

  // Load for the finished world on show.
  useEffect(() => {
    if (open && worldKind === "finished" && world) void loadChronicle(world.id);
  }, [open, worldKind, world]);

  // Era-by-era playback: animate each era's migrations, then move on.
  useEffect(() => {
    if (!playing || !doc) return;
    let raf = 0;
    let era = chron().era ?? 0;
    let t0 = performance.now();
    const step = (now: number) => {
      const e = doc.eras[era];
      if (!e) {
        chron().set({ playing: false, animKyr: null });
        return;
      }
      const dur = 3200 / chron().speed;
      const f = Math.min(1, (now - t0) / dur);
      if (chron().era !== era) chron().set({ era, at: null });
      chron().set({ animKyr: e.startKyrBp + (e.endKyrBp - e.startKyrBp) * f });
      if (f >= 1) {
        era += 1;
        t0 = now;
        if (era >= doc.eras.length) {
          chron().set({ playing: false, animKyr: null, era: doc.eras.length - 1 });
          return;
        }
      }
      raf = requestAnimationFrame(step);
    };
    raf = requestAnimationFrame(step);
    return () => cancelAnimationFrame(raf);
  }, [playing, doc]);

  // Follow text: keep the selected era in view.
  useEffect(() => {
    if (!follow || era === null) return;
    body.current?.querySelector(`[data-era="${era}"]`)?.scrollIntoView({ behavior: "smooth", block: "start" });
  }, [era, follow]);

  if (!open) return null;
  if (collapsed)
    return (
      <aside className="chron-strip" onClick={() => chron().set({ collapsed: false })} title="Show the chronicle">
        <span>Chronicle</span>
      </aside>
    );

  const away = worldKind !== "finished" || world?.id !== worldId;
  return (
    <aside className="chron" style={{ width }}>
      <Resizer />
      <header className="chron-head">
        <h3 title={doc?.title}>{doc ? doc.title : "Chronicle"}</h3>
        <button className="icon" title="Collapse to a strip" onClick={() => chron().set({ collapsed: true })}>
          ›
        </button>
        <button className="icon" onClick={() => setOpen(false)} aria-label="Close">
          ×
        </button>
      </header>
      {error && (
        <p className="hint warn pad">
          {error}{" "}
          {world && worldKind === "finished" && (
            <button className="small" onClick={() => void loadChronicle(world.id)}>
              Retry
            </button>
          )}
        </p>
      )}
      {!doc && !error && <p className="hint pad">{worldKind === "finished" ? "Writing the history…" : "Finish a world with people and eras to read its chronicle."}</p>}
      {doc && (
        <>
          {away && (
            <div className="chron-away">
              Showing the plate history.{" "}
              <button className="small" onClick={() => void backToWorld()}>
                Back to the world
              </button>
            </div>
          )}
          <Ribbon doc={doc} />
          <Controls doc={doc} />
          {selected && <Editor doc={doc} edits={edits} k={selected} />}
          <div className="chron-body" ref={body}>
            <History doc={doc} edits={edits} />
          </div>
          <footer className="chron-foot">
            <span className="muted small">Export</span>
            <button className="small" onClick={() => void exportChronicle("chronicle")}>
              Markdown
            </button>
            <button className="small" onClick={() => void exportChronicle("chronicleJson")}>
              JSON
            </button>
            <button className="small primary" onClick={() => void exportChronicle("chronicleBook")}>
              History book (PDF)
            </button>
          </footer>
        </>
      )}
    </aside>
  );
}

function Resizer() {
  const onDown = (e: RPointerEvent) => {
    const x0 = e.clientX;
    const w0 = chron().width;
    const move = (ev: PointerEvent) => chron().set({ width: Math.max(300, Math.min(900, w0 + (x0 - ev.clientX))) });
    const up = () => {
      window.removeEventListener("pointermove", move);
      window.removeEventListener("pointerup", up);
    };
    window.addEventListener("pointermove", move);
    window.addEventListener("pointerup", up);
  };
  return <div className="chron-resize" onPointerDown={onDown} title="Drag to resize" />;
}

/** Era ribbon with event ticks; click or drag to scrub the era snapshot. */
function Ribbon({ doc }: { doc: ChronicleDoc }) {
  const era = useChronicle((s) => s.era);
  const at = useChronicle((s) => s.at);
  const edits = useChronicle((s) => s.edits);
  const svg = useRef<SVGSVGElement>(null);
  const W = 1000;
  const t0 = doc.startKyrBp || Math.max(...doc.eras.map((e) => e.startKyrBp), 1);
  // Square-root time axis: recent ages (more events) get more room.
  const x = (kyr: number) => W * (1 - Math.sqrt(Math.max(0, kyr) / t0));
  const pick = (clientX: number) => {
    const r = svg.current?.getBoundingClientRect();
    if (!r) return;
    const f = (clientX - r.left) / r.width;
    if (f > 0.985) {
      chron().set({ era: null, at: null, animKyr: null, playing: false });
      return;
    }
    // Snapshot at the scrubbed time, snapped to 1/40 of the era (at least 0.1 kyr) so a drag
    // asks for a few dozen snapshots, not hundreds, and tiles / vectors are reused.
    const raw = Math.max(0.1, t0 * (1 - f) ** 2);
    const i = doc.eras.findIndex((e) => raw <= e.startKyrBp + 1e-6 && raw >= e.endKyrBp - 1e-6);
    if (i < 0) return;
    const e = doc.eras[i]!;
    const step = Math.max(0.1, Math.round(((e.startKyrBp - e.endKyrBp) / 40) * 10) / 10);
    const kyr = Math.max(0.1, Math.min(e.startKyrBp, Math.round((e.endKyrBp + Math.round((raw - e.endKyrBp) / step) * step) * 10) / 10));
    if (i !== chron().era || kyr !== chron().at) chron().set({ era: i, at: kyr, animKyr: null, playing: false });
  };
  return (
    <div className="chron-ribbon">
      <svg
        ref={svg}
        viewBox={`0 0 ${W} 46`}
        preserveAspectRatio="none"
        onPointerDown={(e) => {
          (e.target as Element).setPointerCapture?.(e.pointerId);
          pick(e.clientX);
        }}
        onPointerMove={(e) => e.buttons & 1 && pick(e.clientX)}
      >
        {doc.eras.map((e, i) => (
          <g key={e.key}>
            <rect x={x(e.startKyrBp)} y={4} width={Math.max(1, x(e.endKyrBp) - x(e.startKyrBp))} height={26} className={`era-band ${e.kind} ${era === i ? "sel" : ""}`}>
              <title>{`${nameOf(doc, edits, e.key)} — ${kyrText(e.startKyrBp)} to ${kyrText(e.endKyrBp)}`}</title>
            </rect>
          </g>
        ))}
        {doc.events.map((ev) => (
          <line key={ev.key} x1={x(ev.kyrBp)} x2={x(ev.kyrBp)} y1={32} y2={44} stroke={EVENT_COLORS[ev.kind] ?? "#aaa"} strokeWidth={2}>
            <title>{plain(doc, edits, ev.text)}</title>
          </line>
        ))}
        <rect x={W - 12} y={4} width={12} height={26} className={`era-band present ${era === null ? "sel" : ""}`}>
          <title>Today</title>
        </rect>
        {era !== null && <line x1={x(at ?? doc.eras[era]!.snapshotKyrBp)} x2={x(at ?? doc.eras[era]!.snapshotKyrBp)} y1={0} y2={34} className="chron-cursor" />}
      </svg>
      <div className="chron-ribbon-label">
        {era === null ? (
          <strong>Today</strong>
        ) : (
          <>
            <strong>{nameOf(doc, edits, doc.eras[era]!.key)}</strong>{" "}
            <span className="muted">
              {kyrText(doc.eras[era]!.startKyrBp)} – {kyrText(doc.eras[era]!.endKyrBp)} · map shows {kyrText(at ?? doc.eras[era]!.snapshotKyrBp)}
            </span>
          </>
        )}
      </div>
    </div>
  );
}

function Controls({ doc }: { doc: ChronicleDoc }) {
  const era = useChronicle((s) => s.era);
  const playing = useChronicle((s) => s.playing);
  const speed = useChronicle((s) => s.speed);
  const snapshot = useChronicle((s) => s.snapshot);
  const heat = useChronicle((s) => s.heat);
  const follow = useChronicle((s) => s.follow);
  const st = { era, playing, speed, snapshot, heat, follow, set: chron().set };
  return (
    <div className="chron-controls">
      <button className="small" title="Previous era" onClick={() => st.set({ era: Math.max(0, (st.era ?? doc.eras.length) - 1), at: null, animKyr: null, playing: false })}>
        ◀
      </button>
      <button className="small" title={st.playing ? "Pause" : "Play era by era (migrations animate)"} onClick={() => st.set({ playing: !st.playing, era: st.playing ? st.era : (st.era ?? 0) })}>
        {st.playing ? "❚❚" : "▶"}
      </button>
      <button
        className="small"
        title="Next era"
        onClick={() => {
          const n = st.era === null ? null : st.era + 1 >= doc.eras.length ? null : st.era + 1;
          st.set({ era: n, at: null, animKyr: null, playing: false });
        }}
      >
        ▶|
      </button>
      <select value={st.speed} onChange={(e) => st.set({ speed: Number(e.target.value) })} title="Playback speed">
        {[0.5, 1, 2, 4].map((s) => (
          <option key={s} value={s}>
            {s}×
          </option>
        ))}
      </select>
      <label title="Era snapshot on the map: coastline at that sea level, ice, settlements, ruins and routes">
        <input type="checkbox" checked={st.snapshot} onChange={(e) => st.set({ snapshot: e.target.checked })} /> Snapshot
      </label>
      <label title="Population density of the era as a heat map">
        <input type="checkbox" checked={st.heat} onChange={(e) => st.set({ heat: e.target.checked })} /> Heat map
      </label>
      <label title="Scroll the text to the era being shown">
        <input type="checkbox" checked={st.follow} onChange={(e) => st.set({ follow: e.target.checked })} /> Follow text
      </label>
    </div>
  );
}

/** Rename / annotate the selected entry; civilizations also take a name list, style and merge. */
function Editor({ doc, edits, k }: { doc: ChronicleDoc; edits: ChronicleEdits; k: string }) {
  const generated = doc.names[k] ?? "";
  const isCiv = k.startsWith("c:") && doc.parts.some((p) => p.key === k);
  const civ = edits.civilizations?.[k] ?? {};
  const [name, setName] = useState(edits.renames[k] ?? "");
  const [note, setNote] = useState(edits.notes[k] ?? "");
  const [list, setList] = useState((civ.names ?? []).join("\n"));
  const [style, setStyle] = useState<number | null>(civ.style ?? null);
  const [merge, setMerge] = useState<number | null>(civ.mergeInto ?? null);
  useEffect(() => {
    const c = edits.civilizations?.[k] ?? {};
    setName(edits.renames[k] ?? "");
    setNote(edits.notes[k] ?? "");
    setList((c.names ?? []).join("\n"));
    setStyle(c.style ?? null);
    setMerge(c.mergeInto ?? null);
  }, [k, edits]);
  const civs = doc.parts.filter((p) => p.key.startsWith("c:") && p.key !== k);
  const apply = () => {
    const renames = { ...edits.renames };
    const notes = { ...edits.notes };
    if (name.trim() && name.trim() !== generated) renames[k] = name.trim();
    else delete renames[k];
    if (note.trim()) notes[k] = note.trim();
    else delete notes[k];
    const civilizations = { ...(edits.civilizations ?? {}) };
    if (isCiv) {
      const e: CivilizationEdit = {
        names: list
          .split(/\r?\n|,/)
          .map((s) => s.trim())
          .filter(Boolean),
        style,
        mergeInto: merge,
      };
      if ((e.names?.length ?? 0) === 0 && e.style === null && e.mergeInto === null) delete civilizations[k];
      else civilizations[k] = e;
    }
    void saveEdits({ ...edits, renames, notes, civilizations });
  };
  const kind = k.split(":")[0];
  const label = { s: "Place", r: "Region", c: "Civilization", m: "Migration", era: "Era", ev: "Event", l: "Land", bd: "Backdrop" }[kind ?? ""] ?? "Entry";
  return (
    <div className="chron-editor">
      <div className="row">
        <strong>{label}</strong>
        <span className="muted small">{k}</span>
        <button className="icon" onClick={() => chron().set({ selected: null, highlight: null })} aria-label="Close editor">
          ×
        </button>
      </div>
      {kind !== "ev" && kind !== "bd" && (
        <label>
          Name
          <input value={name} placeholder={edits.derived?.[k] ?? generated} onChange={(e) => setName(e.target.value)} />
        </label>
      )}
      <label>
        {isCiv ? "Description (quoted by the historian)" : "Note"}
        <textarea rows={isCiv ? 3 : 2} value={note} onChange={(e) => setNote(e.target.value)} />
      </label>
      {isCiv && (
        <>
          <label title="One per line, largest settlements first. More names are generated in the same style.">
            Own place names
            <textarea rows={3} value={list} placeholder="Ashford&#10;Brindlemere&#10;…" onChange={(e) => setList(e.target.value)} />
          </label>
          <div className="row">
            <label>
              Naming style
              <select value={style ?? ""} onChange={(e) => setStyle(e.target.value === "" ? null : Number(e.target.value))}>
                <option value="">{list.trim() ? "From my names" : "Generated"}</option>
                {Array.from({ length: 12 }, (_, i) => (
                  <option key={i} value={i}>
                    Style {i + 1}
                  </option>
                ))}
              </select>
            </label>
            <label>
              Merge into
              <select value={merge ?? ""} onChange={(e) => setMerge(e.target.value === "" ? null : Number(e.target.value.slice(2)))}>
                <option value="">—</option>
                {civs.map((p) => (
                  <option key={p.key} value={p.key}>
                    {plain(doc, edits, p.title)}
                  </option>
                ))}
              </select>
            </label>
          </div>
        </>
      )}
      <div className="row">
        <button className="small primary" onClick={apply}>
          Save
        </button>
        <button className="small" onClick={() => flyToKey(k)}>
          Show on map
        </button>
      </div>
    </div>
  );
}

function Tokens({ doc, edits, text, subs }: { doc: ChronicleDoc; edits: ChronicleEdits; text: string; subs: [string, string][] }) {
  const out: ReactNode[] = spans(doc, edits, text, subs).map((s, i) =>
    "key" in s ? (
      <button
        key={i}
        className="chron-ref"
        onClick={() => {
          chron().set({ selected: s.key });
          if (s.key.startsWith("era:")) chron().set({ era: Number(s.key.slice(4)), at: null, animKyr: null });
          else flyToKey(s.key);
        }}
        title={edits.notes[s.key] ?? s.key}
      >
        {s.text}
      </button>
    ) : (
      <span key={i}>{s.text}</span>
    ),
  );
  return <>{out}</>;
}

function Note({ edits, k }: { edits: ChronicleEdits; k: string }) {
  const n = edits.notes[k];
  return n ? <blockquote className="chron-note">{n}</blockquote> : null;
}

function Heading({ doc, edits, k, children, level = 4 }: { doc: ChronicleDoc; edits: ChronicleEdits; k: string; children?: ReactNode; level?: 3 | 4 | 5 }) {
  const H = `h${level}` as "h3";
  return (
    <H className="chron-h">
      <button className="chron-ref" onClick={() => chron().set({ selected: k })} title="Rename or annotate">
        {children ?? nameOf(doc, edits, k)}
      </button>
    </H>
  );
}

/** One event of a list (module level, so list items are not remounted on every render). */
function EventItem({ k, e, doc, edits, subs }: { k: string; e: ChronicleEvent | undefined; doc: ChronicleDoc; edits: ChronicleEdits; subs: [string, string][] }) {
  if (!e) return null;
  return (
    <li>
      <button className="chron-date" onClick={() => (chron().set({ selected: k, era: e.era, at: Math.max(0.1, Math.round(e.kyrBp * 10) / 10), animKyr: null }), flyToKey(k))} title="Show on the map">
        <i style={{ background: EVENT_COLORS[e.kind] ?? "#aaa" }} />
        {kyrText(e.kyrBp)}
      </button>{" "}
      {edits.renames[k] ? <strong>{edits.renames[k]}: </strong> : null}
      <Tokens doc={doc} edits={edits} text={e.text} subs={subs} />
      {e.after ? (
        <>
          , <Tokens doc={doc} edits={edits} text={e.after} subs={subs} />
        </>
      ) : null}
      <Note edits={edits} k={k} />
    </li>
  );
}

const History = memo(function History({ doc, edits }: { doc: ChronicleDoc; edits: ChronicleEdits }) {
  const era = useChronicle((s) => s.era);
  const subs = useMemo(() => substitutions(doc, edits), [doc, edits]);
  const T = (t: string) => <Tokens doc={doc} edits={edits} text={t} subs={subs} />;
  const parts = useMemo(() => mergedParts(doc, edits), [doc, edits]);
  const events = useMemo(() => new Map(doc.events.map((e) => [e.key, e])), [doc]);
  const index = useMemo(() => [...doc.places].map((p) => [nameOf(doc, edits, p.key), p] as const).sort((a, b) => a[0].localeCompare(b[0])), [doc, edits]);
  return (
    <div className="chron-doc">
      <p className="muted">as set down by {T(doc.historian)}</p>
      {doc.preface.map((p, i) => (
        <p key={i}>{T(p)}</p>
      ))}
      <Note edits={edits} k="preface" />
      <h3>The Making of the World</h3>
      {doc.backdrop.paragraphs.slice(0, 1).map((p, i) => (
        <p key={i}>{p}</p>
      ))}
      {doc.backdrop.groups.map((g) => (
        <div key={g.title}>
          <h5>{g.title}</h5>
          <p>{g.text}</p>
        </div>
      ))}
      {doc.backdrop.paragraphs.slice(1).map((p, i) => (
        <p key={i}>{p}</p>
      ))}
      {doc.backdrop.events.length > 0 && (
        <details>
          <summary>Timeline: {doc.backdrop.events.length} events (open the plate history)</summary>
          <ul className="chron-events">
            {doc.backdrop.events.map((e) => (
              <li key={e.key}>
                <button className="chron-date" onClick={() => void jumpToPlateTime(e.timeMyr)} title="Open the plate history at this frame">
                  <i style={{ background: EVENT_COLORS.geology }} />
                  {e.agoMyr < 1 ? "recent past" : `${Math.round(e.agoMyr)} Myr ago`}
                </button>{" "}
                {edits.renames[e.key] ?? e.text}
                <Note edits={edits} k={e.key} />
              </li>
            ))}
          </ul>
        </details>
      )}
      <h3>The Ages of the World</h3>
      {doc.eras.map((e, i) => (
        <section key={e.key} data-era={i} className={`chron-era ${era === i ? "sel" : ""}`}>
          <Heading doc={doc} edits={edits} k={e.key} />
          <p className="muted small">
            <button className="chron-date" onClick={() => chron().set({ era: i, at: null, animKyr: null })}>
              {kyrText(e.startKyrBp)} – {kyrText(e.endKyrBp)}
            </button>{" "}
            · sea level {e.seaLevelM >= 0 ? "+" : ""}
            {Math.round(e.seaLevelM)} m{e.iceKm2 > 1e5 ? ` · ice ${(e.iceKm2 / 1e6).toFixed(1)} M km²` : ""} · {Math.round(e.populationEnd).toLocaleString("en-US")} people
          </p>
          {e.paragraphs.map((p, j) => (
            <p key={j}>{T(p)}</p>
          ))}
          <Note edits={edits} k={e.key} />
          {e.summary.map((p, j) => (
            <p key={j}>{T(p)}</p>
          ))}
          {e.notable.length > 0 && (
            <ul className="chron-events">
              {e.notable.map((k) => (
                <EventItem key={k} k={k} e={events.get(k)} doc={doc} edits={edits} subs={subs} />
              ))}
            </ul>
          )}
          {e.events.length > e.notable.length && (
            <details>
              <summary>Annals: all {e.events.length} events</summary>
              <ul className="chron-events">
                {e.events.map((k) => (
                  <EventItem key={k} k={k} e={events.get(k)} doc={doc} edits={edits} subs={subs} />
                ))}
              </ul>
            </details>
          )}
        </section>
      ))}
      {parts.map(([part, chapters]) => (
        <section key={part.key}>
          <Heading doc={doc} edits={edits} k={part.key} level={3}>
            {plain(doc, edits, part.title)}
          </Heading>
          {part.key.startsWith("c:") && edits.notes[part.key] && <blockquote className="chron-note">Of them it is written: “{edits.notes[part.key]}”</blockquote>}
          {part.intro.map((p, i) => (
            <p key={i}>{T(p)}</p>
          ))}
          {chapters.map((ch) => (
            <details key={ch.key} className="chron-chapter">
              <summary>
                <button className="chron-ref" onClick={() => (chron().set({ selected: ch.key }), flyToKey(ch.key))}>
                  {plain(doc, edits, ch.title)}
                </button>
              </summary>
              {ch.intro.map((p, i) => (
                <p key={i}>{T(p)}</p>
              ))}
              <Note edits={edits} k={ch.key} />
              {ch.sections.map((s) => (
                <div key={s.era} className={era === s.era ? "sel" : ""}>
                  <h5>
                    <button className="chron-ref" onClick={() => chron().set({ era: s.era, at: null, animKyr: null })}>
                      {nameOf(doc, edits, `era:${s.era}`)}
                    </button>
                  </h5>
                  {[...s.paragraphs, ...s.summary].map((p, i) => (
                    <p key={i}>{T(p)}</p>
                  ))}
                  {s.notable.length > 0 && (
                    <ul className="chron-events">
                      {s.notable.map((k) => (
                        <EventItem key={k} k={k} e={events.get(k)} doc={doc} edits={edits} subs={subs} />
                      ))}
                    </ul>
                  )}
                </div>
              ))}
            </details>
          ))}
        </section>
      ))}
      {doc.migrations.length > 0 && (
        <section>
          <h3>The Great Migrations</h3>
          <ul className="chron-events">
            {doc.migrations.map((m) => (
              <li key={m.key}>
                <button className="chron-ref" onClick={() => (chron().set({ selected: m.key, era: m.eras[0], at: null, animKyr: null }), flyToKey(m.key))}>
                  {nameOf(doc, edits, m.key)}
                </button>{" "}
                <span className="muted">
                  {Math.round(m.distanceKm).toLocaleString("en-US")} km, {kyrText(m.startKyrBp)} – {kyrText(m.endKyrBp)}
                  {m.seaCrossing ? ", across the sea" : ""}
                </span>
                <Note edits={edits} k={m.key} />
              </li>
            ))}
          </ul>
        </section>
      )}
      {doc.places.length > 0 && (
        <details>
          <summary>
            <strong>Index of places</strong> ({doc.places.length})
          </summary>
          <ul className="chron-index">
            {index.map(([n, p]) => (
                <li key={p.key}>
                  <button className="chron-ref" onClick={() => (chron().set({ selected: p.key }), flyToKey(p.key))}>
                    {n}
                  </button>{" "}
                  <span className="muted small">
                    {p.kind}, founded {kyrText(p.foundedKyrBp)}
                    {p.abandonedKyrBp !== null ? `, abandoned ${kyrText(p.abandonedKyrBp)}` : ""}
                  </span>
                </li>
              ))}
          </ul>
        </details>
      )}
    </div>
  );
});

/** Parts after civilization merges (merged civilizations' chapters join their new part). */
function mergedParts(doc: ChronicleDoc, edits: ChronicleEdits) {
  const target = (key: string) => {
    let k = key;
    for (let i = 0; i < 8; i++) {
      const t = edits.civilizations?.[k]?.mergeInto;
      if (t === null || t === undefined || `c:${t}` === k || !doc.parts.some((p) => p.key === `c:${t}`)) break;
      k = `c:${t}`;
    }
    return k;
  };
  const out = doc.parts.filter((p) => target(p.key) === p.key).map((p): [ChroniclePart, ChronicleChapter[]] => [p, [...p.chapters]]);
  for (const p of doc.parts) {
    const t = target(p.key);
    if (t !== p.key) out.find((o) => o[0].key === t)?.[1].push(...p.chapters);
  }
  return out;
}
