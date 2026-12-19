import type { ProjectInfo, WorldSummary } from "@terraforge/engine-api";
import { defaultConfig } from "@terraforge/engine-api";
import { MockEngine } from "@terraforge/engine-api/mock";

/** Promise with external resolve/reject (to order async engine replies in race tests). */
export function deferred<T>() {
  let resolve!: (v: T) => void;
  let reject!: (e: unknown) => void;
  const promise = new Promise<T>((res, rej) => {
    resolve = res;
    reject = rej;
  });
  return { promise, resolve, reject };
}

/** Lets pending promise callbacks run. */
export async function flush(times = 5): Promise<void> {
  for (let i = 0; i < times; i++) await Promise.resolve();
  await new Promise((r) => setTimeout(r, 0));
}

export function summary(id: string, stages: WorldSummary["stages"] = ["terrain"]): WorldSummary {
  return { id, cells: 1, radiusKm: 6371, oceanFraction: 0.7, minElevation: -1, maxElevation: 1, millis: 0, timeMyr: 0, stages };
}

export function project(id = "p1"): ProjectInfo {
  return {
    id,
    name: "Test",
    config: defaultConfig(),
    branches: [{ id: 0, name: "main", parent: null, forkMyr: 0, endMyr: 100, worlds: [] }],
  } as unknown as ProjectInfo;
}

/** The mock engine, with methods tests override per case. */
export class TestEngine extends MockEngine {}
