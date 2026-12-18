import { type EngineAPI, MockEngine, NativeEngine } from "@terraforge/engine-api";
import maplibregl from "maplibre-gl";

/** True inside the Tauri webview; otherwise the browser dev build runs against the mock. */
export const isNative = typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;

if (!isNative) MockEngine.registerProtocol(maplibregl.addProtocol);

/** The active simulation host. WasmEngine is selected here in M11. */
export const engine: EngineAPI = isNative ? new NativeEngine() : new MockEngine();
