/**
 * EngineAPI: the single boundary between the UI and a simulation host (SPEC §9).
 *
 * `NativeEngine` talks to the Tauri desktop backend. A `WasmEngine` implementing the same
 * interface arrives with the web build (M11). The interface grows milestone by milestone.
 */

import type { WorldConfig } from "./config";

export * from "./config";

export interface EngineInfo {
  engineVersion: string;
  appVersion: string;
  host: "native" | "wasm";
  threads: number;
}

export interface WorldSummary {
  id: string;
  cells: number;
  radiusKm: number;
  oceanFraction: number;
  minElevation: number;
  maxElevation: number;
  millis: number;
}

/**
 * Raster layer ids understood by the tile renderer, e.g. `elevation`, `steps:500`,
 * `temperature:annual`, `precipitation:6`, `dem`, `dem-bathy`, `plates`, `biome`.
 */
export type LayerId = string;

export interface EngineAPI {
  info(): Promise<EngineInfo>;
  /** M1: noise-only preview planet. */
  createNoiseWorld(config: WorldConfig): Promise<WorldSummary>;
  /** XYZ tile URL template (`{z}/{x}/{y}`) for a MapLibre source. `worldId = "none"` = test pattern. */
  tileUrl(worldId: string, layer: LayerId): string;
}

export { NativeEngine } from "./native";
