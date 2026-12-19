import type { EngineAPI } from "@terraforge/engine-api";

/** True inside the Tauri webview. */
export const isNative = typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;

export type EngineKind = "native" | "wasm" | "mock";

/**
 * Build target, fixed at build time so each bundle carries only its engines:
 * desktop production → native only; web build → WASM (+ mock behind `?mock` / as fallback, lazily);
 * dev server → all three.
 */
const WEB_BUILD = import.meta.env.MODE === "web";
const DEV = import.meta.env.DEV;

/** Mock is forced with `?mock` or `VITE_ENGINE=mock`. */
const forceMock = typeof location !== "undefined" && (new URLSearchParams(location.search).has("mock") || import.meta.env.VITE_ENGINE === "mock");

/** Which engine is active (valid after `initEngine`). */
export let engineKind: EngineKind = "mock";

/**
 * The active simulation host. Assigned once by `initEngine` before the app is imported (see main.tsx);
 * ES live binding, so modules reading `engine` at call time always see the current one.
 */
export let engine: EngineAPI = new Proxy({} as EngineAPI, {
  get(_t, prop) {
    throw new Error(`engine.${String(prop)} used before initEngine()`);
  },
});

/** Test seam / init: replaces the active engine. */
export function setEngine(e: EngineAPI, kind: EngineKind = "mock"): void {
  engine = e;
  engineKind = kind;
}

/** Installs the chosen engine; dev builds check payload shapes against the TS types. */
async function install(e: EngineAPI, kind: EngineKind): Promise<void> {
  if (DEV) {
    const { withContractChecks } = await import("./lib/contract");
    e = withContractChecks(e);
  }
  setEngine(e, kind);
}

/**
 * Chooses and loads the engine: native inside Tauri; otherwise the WASM engine when its bundle is
 * deployed (`pnpm web:build` / `pnpm web:dev`), else the mock.
 */
export async function initEngine(): Promise<void> {
  if (!WEB_BUILD && isNative) {
    const { NativeEngine } = await import("@terraforge/engine-api/native");
    await install(new NativeEngine(), "native");
    return;
  }
  if (WEB_BUILD || DEV) {
    const { addProtocol } = await import("maplibre-gl");
    if (!forceMock) {
      const { WasmEngine } = await import("@terraforge/engine-api/wasm");
      if (await WasmEngine.available()) {
        const e = new WasmEngine();
        e.onRestart = (message) => void import("./features/timeline/actions").then((m) => m.handleEngineRestart(message));
        WasmEngine.registerProtocol(addProtocol, e);
        await install(e, "wasm");
        return;
      }
    }
    const { MockEngine } = await import("@terraforge/engine-api/mock");
    MockEngine.registerProtocol(addProtocol);
    await install(new MockEngine(), "mock");
    return;
  }
  throw new Error("This build runs inside the Terracana desktop app. For a browser, use `pnpm ui:dev` or the web build (`pnpm web:build`).");
}
