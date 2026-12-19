/// <reference types="vitest/config" />
import { cpSync, existsSync, readFileSync } from "node:fs";
import type { IncomingMessage, ServerResponse } from "node:http";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import react from "@vitejs/plugin-react";
import { type Plugin, defineConfig } from "vite";

const here = dirname(fileURLToPath(import.meta.url));

/** WASM engine bundle (`wasm-bindgen --target web` output, see scripts/build-wasm.mjs). */
const wasmDir = resolve(here, ".wasm-pkg");

/**
 * Cross-origin isolation (SharedArrayBuffer for job cancellation, and threads later).
 * Static hosts need the same headers: see docs/WEB.md and public-web/_headers.
 */
const isolation = {
  "Cross-Origin-Opener-Policy": "same-origin",
  "Cross-Origin-Embedder-Policy": "require-corp",
};

/** Serves `/wasm/*` from `.wasm-pkg` in dev/preview and copies it into web builds. */
function wasmEngine(copy: boolean): Plugin {
  let outDir = "dist";
  const serve = (req: IncomingMessage, res: ServerResponse, next: () => void) => {
    const m = /\/wasm\/([\w.-]+)$/.exec((req.url ?? "").split("?")[0] ?? "");
    const file = m?.[1] ? join(wasmDir, m[1]) : "";
    if (!file || !existsSync(file)) return next();
    res.setHeader("Content-Type", file.endsWith(".wasm") ? "application/wasm" : "text/javascript");
    res.setHeader("Cache-Control", "no-cache");
    res.end(readFileSync(file));
  };
  return {
    name: "terraforge-wasm-engine",
    configResolved(c) {
      outDir = c.build.outDir;
    },
    configureServer(server) {
      server.middlewares.use(serve);
    },
    configurePreviewServer(server) {
      server.middlewares.use(serve);
    },
    closeBundle() {
      if (!copy) return;
      if (!existsSync(join(wasmDir, "worldwasm_bg.wasm"))) throw new Error("WASM bundle missing: run `pnpm web:wasm` first");
      cpSync(wasmDir, resolve(outDir, "wasm"), { recursive: true, filter: (f: string) => !f.endsWith(".d.ts") && !f.endsWith("package.json") });
      cpSync(resolve(here, "public-web"), outDir, { recursive: true });
    },
  };
}

// `vite build --mode web` produces the static web site in dist-web (pnpm web:build).
export default defineConfig(({ mode }) => {
  const web = mode === "web";
  return {
    plugins: [react(), wasmEngine(web)],
    // Tauri expects a fixed dev port and handles its own console output.
    clearScreen: false,
    // Relative base so the static site works from any sub-path.
    base: web ? "./" : "/",
    server: { port: 5173, strictPort: true, headers: isolation },
    preview: { headers: isolation },
    worker: { format: "es" },
    // Desktop app loads from disk; MapLibre alone is ~1 MB, so the web-oriented 500 kB warning is noise.
    // Source maps are not shipped (the Tauri bundle and the public site); `SOURCEMAP=1` emits them for debugging.
    build: { target: "chrome120", sourcemap: process.env["SOURCEMAP"] === "1", chunkSizeWarningLimit: 2000, outDir: web ? "dist-web" : "dist" },
    test: { environment: "jsdom", include: ["src/**/*.test.{ts,tsx}"], setupFiles: ["src/test/setup.ts"] },
  };
});
