import { type EngineAPI, NativeEngine } from "@terraforge/engine-api";

/** The active simulation host. Desktop only for now; WasmEngine is selected here in M11. */
export const engine: EngineAPI = new NativeEngine();
