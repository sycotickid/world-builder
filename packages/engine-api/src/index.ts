/**
 * EngineAPI: the single boundary between the UI and a simulation host (SPEC §9).
 *
 * `NativeEngine` talks to the Tauri desktop backend. A `WasmEngine` implementing the same
 * interface arrives with the web build (M11). The interface grows milestone by milestone.
 */

export interface EngineInfo {
  engineVersion: string;
  appVersion: string;
  host: "native" | "wasm";
  threads: number;
}

/** Raster layers served by the tile protocol. */
export type LayerId = "test";

export interface EngineAPI {
  info(): Promise<EngineInfo>;
  /** XYZ tile URL template (`{z}/{x}/{y}`) suitable for a MapLibre raster source. */
  tileUrl(layer: LayerId): string;
}

export { NativeEngine } from "./native";
