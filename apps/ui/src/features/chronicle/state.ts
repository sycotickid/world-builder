import type { ChronicleDoc, ChronicleEdits } from "@terraforge/engine-api";
import { create } from "zustand";

/** Chronicle panel state (kept apart from the main store: only the panel and its map sync use it). */
export interface ChronicleState {
  worldId: string | null;
  /** Where the finished world lives (to come back after a jump to the plate timeline). */
  home: { branchId: number; timeMyr: number } | null;
  doc: ChronicleDoc | null;
  edits: ChronicleEdits;
  error: string | null;
  /** Selected era (null = the present day). */
  era: number | null;
  /** Scrubbed time inside the era (kyr BP); null = the era's snapshot (its end). */
  at: number | null;
  /** Show the era snapshot on the map (coastline, ice, settlements, ruins, routes). */
  snapshot: boolean;
  /** Past population density as a heat map. */
  heat: boolean;
  playing: boolean;
  speed: number;
  /** Scroll the text to the era being played / selected. */
  follow: boolean;
  /** Migration animation time (kyr BP) within the played era, null when not animating. */
  animKyr: number | null;
  /** Entry being edited / highlighted. */
  selected: string | null;
  highlight: { lat: number; lon: number } | null;
  width: number;
  collapsed: boolean;
  /** Bumped when renames change: map vectors re-fetch. */
  namesVersion: number;
  /** An era snapshot is on the map (present-day settlements, routes and migrations hide). */
  snapshotShown: boolean;
  set: (p: Partial<ChronicleState>) => void;
}

export const useChronicle = create<ChronicleState>((set) => ({
  worldId: null,
  home: null,
  doc: null,
  edits: { renames: {}, notes: {} },
  error: null,
  era: null,
  at: null,
  snapshot: true,
  heat: true,
  playing: false,
  speed: 1,
  follow: true,
  animKyr: null,
  selected: null,
  highlight: null,
  width: 440,
  collapsed: false,
  namesVersion: 0,
  snapshotShown: false,
  set: (p) => set(p),
}));

export const chron = () => useChronicle.getState();

// ---- names and tokens ------------------------------------------------------------------------

const TOKEN = /\[\[([^\]@]+)(?:@(\d+))?\]\]/g;

export function nameOf(doc: ChronicleDoc, edits: ChronicleEdits, key: string): string {
  return edits.renames[key] ?? edits.derived?.[key] ?? doc.names[key] ?? key;
}

export function nameInEra(doc: ChronicleDoc, edits: ChronicleEdits, key: string, era: number): string {
  if (edits.renames[key] ?? edits.derived?.[key]) return nameOf(doc, edits, key);
  const f = doc.forms[key]?.[era];
  return f && f.length > 0 ? f : nameOf(doc, edits, key);
}

/** Generated people names → current names (whole words), longest first. */
export function substitutions(doc: ChronicleDoc, edits: ChronicleEdits): [string, string][] {
  const out: [string, string][] = [];
  for (const [k, v] of Object.entries(doc.names)) {
    if (!k.startsWith("c:")) continue;
    const n = nameOf(doc, edits, k);
    if (n !== v && v.length > 0) out.push([v, n]);
  }
  return out.sort((a, b) => b[0].length - a[0].length);
}

/** Compiled whole-word patterns of a substitution list (built once per list). */
const compiled = new WeakMap<[string, string][], [RegExp, string][]>();

function substitute(text: string, subs: [string, string][]): string {
  if (subs.length === 0) return text;
  let rx = compiled.get(subs);
  if (!rx) {
    rx = subs.map(([a, b]) => [new RegExp(`(?<![\\p{L}\\p{N}])${a.replace(/[.*+?^${}()|[\]\\]/g, "\\$&")}(?![\\p{L}\\p{N}])`, "gu"), b]);
    compiled.set(subs, rx);
  }
  let t = text;
  for (const [r, b] of rx) t = t.replace(r, b);
  return t;
}

export type Span = { text: string } | { key: string; era: number | null; text: string };

export function spans(doc: ChronicleDoc, edits: ChronicleEdits, text: string, subs = substitutions(doc, edits)): Span[] {
  const out: Span[] = [];
  let last = 0;
  for (const m of text.matchAll(TOKEN)) {
    if (m.index > last) out.push({ text: substitute(text.slice(last, m.index), subs) });
    const key = m[1]!;
    const era = m[2] !== undefined ? Number(m[2]) : null;
    out.push({ key, era, text: era !== null ? nameInEra(doc, edits, key, era) : nameOf(doc, edits, key) });
    last = m.index + m[0].length;
  }
  if (last < text.length) out.push({ text: substitute(text.slice(last), subs) });
  // "the Age of the X" inside a sentence (as the engine's plain text does).
  let before = "";
  for (const sp of out) {
    sp.text = lowerInnerThe(before, sp.text);
    before += sp.text;
  }
  return out;
}

/** Lowercases a "The " that follows a lowercase word, a comma, a semicolon, a colon or "(". */
export function lowerInnerThe(before: string, text: string): string {
  let out = "";
  let rest = text;
  for (;;) {
    const i = rest.indexOf("The ");
    if (i < 0) break;
    out += rest.slice(0, i);
    const ctx = before + out;
    const prev = ctx.slice(-1);
    const lead = ctx.trimEnd().slice(-1);
    const lower = prev !== "" && (/\s/.test(prev) || prev === "(") && lead !== "" && (/\p{Ll}/u.test(lead) || ",;:(".includes(lead));
    out += lower ? "the " : "The ";
    rest = rest.slice(i + 4);
  }
  return out + rest;
}

export function plain(doc: ChronicleDoc, edits: ChronicleEdits, text: string): string {
  return spans(doc, edits, text)
    .map((s) => s.text)
    .join("");
}

/** "12,400 years ago" style dates. */
export function kyrText(kyr: number): string {
  if (kyr <= 0.0005) return "today";
  const y = kyr * 1000;
  const r = y >= 10000 ? Math.round(y / 100) * 100 : y >= 1000 ? Math.round(y / 10) * 10 : Math.round(y);
  return `${r.toLocaleString("en-US")} years ago`;
}

/** Position of an entry for fly-to, if it has one. */
export function locate(doc: ChronicleDoc, key: string): { lat: number; lon: number } | { bbox: [number, number, number, number] } | null {
  if (key.startsWith("s:")) {
    const p = doc.places.find((x) => x.key === key);
    return p ? { lat: p.lat, lon: p.lon } : null;
  }
  if (key.startsWith("ev:")) {
    const e = doc.events.find((x) => x.key === key);
    return e && e.lat !== null && e.lon !== null ? { lat: e.lat, lon: e.lon } : null;
  }
  if (key.startsWith("bd:")) {
    const e = doc.backdrop.events.find((x) => x.key === key);
    return e && e.lat !== null && e.lon !== null ? { lat: e.lat, lon: e.lon } : null;
  }
  if (key.startsWith("m:")) {
    const m = doc.migrations.find((x) => x.key === key);
    if (!m || m.path.length === 0) return null;
    let [a, b, c, d] = [90, 540, -90, -540];
    const lon0 = m.path[0]![1];
    for (const [lat, lon] of m.path) {
      let l = lon;
      while (l - lon0 > 180) l -= 360;
      while (lon0 - l > 180) l += 360;
      a = Math.min(a, lat);
      c = Math.max(c, lat);
      b = Math.min(b, l);
      d = Math.max(d, l);
    }
    return { bbox: [a, b, c, d] };
  }
  for (const part of doc.parts) {
    if (part.key === key && part.chapters.length > 0) {
      const bs = part.chapters.map((c) => c.bbox);
      return { bbox: [Math.min(...bs.map((b) => b[0])), Math.min(...bs.map((b) => b[1])), Math.max(...bs.map((b) => b[2])), Math.max(...bs.map((b) => b[3]))] };
    }
    for (const ch of part.chapters) if (ch.key === key) return { bbox: ch.bbox };
  }
  return null;
}
