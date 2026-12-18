import { type EngineAPI, MockEngine, NativeEngine, WasmEngine } from "@terraforge/engine-api";
import maplibregl from "maplibre-gl";

/** True inside the Tauri webview. */
export const isNative = typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;

/**
 * Mock is forced with `?mock` or `VITE_ENGINE=mock`; otherwise the browser uses the WASM engine
 * when its bundle is deployed (`pnpm web:build` / `pnpm web:dev`), falling back to the mock.
 */
const forceMock = typeof location !== "undefined" && (new URLSearchParams(location.search).has("mock") || import.meta.env.VITE_ENGINE === "mock");

export type EngineKind = "native" | "wasm" | "mock";

export const engineKind: EngineKind = isNative ? "native" : !forceMock && (await WasmEngine.available()) ? "wasm" : "mock";

function create(): EngineAPI {
  switch (engineKind) {
    case "native":
      return new NativeEngine();
    case "wasm": {
      const e = new WasmEngine();
      WasmEngine.registerProtocol(maplibregl.addProtocol, e);
      return e;
    }
    case "mock":
      MockEngine.registerProtocol(maplibregl.addProtocol);
      return new MockEngine();
  }
}

/** The active simulation host. */
export const engine: EngineAPI = create();
