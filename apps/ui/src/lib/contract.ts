/**
 * Dev-only runtime shape checks for engine payloads (UI-13). The Rust↔TS API types are maintained by
 * hand; this catches drift (renamed/missing serde fields) as console warnings in dev builds instead of
 * silent `undefined`s. Not a schema: required keys and primitive types of the core payloads only.
 */
import type { EngineAPI } from "@terraforge/engine-api";

type Kind = "string" | "number" | "boolean" | "object" | "array";
type Shape = Record<string, Kind>;

const WORLD: Shape = { id: "string", cells: "number", radiusKm: "number", oceanFraction: "number", minElevation: "number", maxElevation: "number", stages: "array" };
const PROJECT: Shape = { id: "string", name: "string", config: "object", branches: "array" };
const TIMELINE: Shape = { startMyr: "number", endMyr: "number", metrics: "array", markers: "array" };
const CELL: Shape = { lat: "number", lon: "number" };
const FC: Shape = { type: "string", features: "array" };

const SHAPES: Partial<Record<keyof EngineAPI, Shape>> = {
  previewPlates: WORLD,
  frameWorld: WORLD,
  finishWorld: WORLD,
  rerunFrom: WORLD,
  worldSummary: WORLD,
  createProject: PROJECT,
  getProject: PROJECT,
  forkBranch: PROJECT,
  openProject: PROJECT,
  projectFromRecipe: PROJECT,
  getTimeline: TIMELINE,
  inspect: CELL,
  vectors: FC,
  getAnnotations: FC,
};

function kindOf(v: unknown): Kind | "null" | "undefined" | "other" {
  if (v === null) return "null";
  if (Array.isArray(v)) return "array";
  const t = typeof v;
  return t === "string" || t === "number" || t === "boolean" || t === "object" || t === "undefined" ? t : "other";
}

/** Problems with `value` against `shape` (empty when it matches). */
export function shapeProblems(value: unknown, shape: Shape): string[] {
  if (kindOf(value) !== "object") return [`expected an object, got ${kindOf(value)}`];
  const o = value as Record<string, unknown>;
  return Object.entries(shape)
    .filter(([k, want]) => kindOf(o[k]) !== want)
    .map(([k, want]) => `${k}: expected ${want}, got ${kindOf(o[k])}`);
}

/** Wraps an engine so checked methods warn (once per method and problem) on payload drift. */
export function withContractChecks(engine: EngineAPI): EngineAPI {
  const warned = new Set<string>();
  return new Proxy(engine, {
    get(target, prop, receiver) {
      const v = Reflect.get(target, prop, receiver) as unknown;
      const shape = SHAPES[prop as keyof EngineAPI];
      if (!shape || typeof v !== "function") return typeof v === "function" ? (v as (...a: unknown[]) => unknown).bind(target) : v;
      return async (...args: unknown[]) => {
        const res = await (v as (...a: unknown[]) => Promise<unknown>).apply(target, args);
        for (const p of shapeProblems(res, shape)) {
          const key = `${String(prop)}:${p}`;
          if (warned.has(key)) continue;
          warned.add(key);
          console.warn(`[engine contract] ${String(prop)}() → ${p}`, res);
        }
        return res;
      };
    },
  });
}
