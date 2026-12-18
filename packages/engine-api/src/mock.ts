import type { EngineAPI } from "./index";

/**
 * Browser-only stand-in for UI development without the Tauri host (`pnpm ui:dev`).
 * To be fleshed out by the UI work; every method rejects until implemented.
 */
export class MockEngine implements Partial<EngineAPI> {}
