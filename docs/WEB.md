# Terracana World Builder web build (M11)

The browser build runs the same Rust engine as the desktop app, compiled to WebAssembly.
The React UI is shared; only the `EngineAPI` implementation changes.

## Architecture

```
apps/ui (React)  ──EngineAPI──►  WasmEngine (packages/engine-api/src/wasm.ts, main thread)
                                   │  postMessage RPC, progress events, SharedArrayBuffer cancel flag
                                   ▼
                                 wasm-worker.ts (dedicated Web Worker)
                                   │  wasm-bindgen glue, loaded at runtime from {base}wasm/
                                   ▼
                                 crates/worldwasm (cdylib)  →  crates/worldhost  →  worldcore / worldexport
```

- **`crates/worldhost`**: host glue shared with the desktop shell: the project and world
  registry (`AppState`), the `EngineAPI` DTOs and operations (`api.rs`), GeoJSON overlays,
  export translation, the export runner (disk or in-memory output), and tile routing and PNG
  encoding. `apps/desktop/src-tauri` is now a thin Tauri wrapper around it.
- **`crates/worldwasm`**: the wasm-bindgen surface. It mirrors the Tauri commands, sending JSON
  strings for DTOs and `Uint8Array` for tiles and exports.
- **`WasmEngine`**:
  - **Tiles**: `world://{worldId}/{layer}/{z}/{x}/{y}.png` via `maplibregl.addProtocol`. Tiles
    render in the worker, newest first, with at most 2 in flight. Aborted requests that have
    not started are dropped.
  - **Exports**: downloaded by the browser. When an export produces several files (heightmap
    plus its JSON sidecar, cube faces, tile pyramids, animation frames), the engine zips them
    into one download.
  - **Library**: stored in IndexedDB (`terraforge` database, `projects` store). Each entry holds
    the `ProjectFile` JSON, the same format as desktop `.terraforge` files. Uploaded
    `.terraforge`/`.json` files can be opened with *Open…*.
- **Engine selection** (`apps/ui/src/engine.ts`):
  - Inside Tauri, the app uses `NativeEngine`.
  - With `?mock` or `VITE_ENGINE=mock`, it uses `MockEngine`.
  - Otherwise it uses `WasmEngine` if `{base}wasm/worldwasm_bg.wasm` is served, and falls
    back to `MockEngine` if not.
  - Engines are separate entry points (`@terraforge/engine-api/native`, `/wasm`, `/mock`) loaded
    with dynamic `import()`, gated by the build mode: the desktop production build bundles only
    `NativeEngine`; the web build bundles `WasmEngine` and a lazily fetched `MockEngine` chunk;
    the dev server has all three. A loading shell paints before the engine is chosen.
  - Source maps are not emitted in production builds; set `SOURCEMAP=1` to get them.
  - `?debug` installs the `window.__terraforge` automation handle in production builds.

## Threads

The web build is **single-threaded on stable Rust**.

`rayon` detects that `wasm32-unknown-unknown` cannot spawn threads and runs every parallel
iterator on the calling thread. worldcore and worldexport only use order-preserving parallel
`map`/`collect`, and reductions use fixed chunking, so the output is bit-identical to the
multi-threaded native build. The parity check below verifies this.

A threaded build would need `wasm-bindgen-rayon`, nightly Rust with
`-C target-feature=+atomics,+bulk-memory` and `-Z build-std=panic_abort,std`, and
cross-origin isolation. It is not implemented yet. The COOP/COEP headers are already in place
because cancellation needs `SharedArrayBuffer`.

## Cancellation

A job occupies the worker until it finishes, so the worker cannot receive a cancel message.
Instead, the page shares an `Int32Array` over a `SharedArrayBuffer` with the worker. The
engine polls slot 0 in its progress callbacks and between history chunks.

This requires **cross-origin isolation**. Without it, jobs still run but cannot be cancelled.

## Build

One-time setup:

```sh
rustup target add wasm32-unknown-unknown
# Use the wasm-bindgen version pinned in Cargo.lock:
cargo install wasm-bindgen-cli --version 0.2.130 --locked
```

| Command | What it does |
|---|---|
| `pnpm web:wasm` | Builds the release wasm and writes the `--target web` glue to `apps/ui/.wasm-pkg/`. |
| `pnpm web:build` | Runs `web:wasm`, then `vite build --mode web`. Writes the static site to `apps/ui/dist-web/` (relative base, with `wasm/` and `_headers`). |
| `pnpm web:dev` | Runs `web:wasm`, then the Vite dev server. The dev server serves `/wasm/*` from `.wasm-pkg` and sends COOP/COEP headers. |
| `pnpm web:preview` | Serves `dist-web` on port 4173 with COOP/COEP headers. |
| `pnpm test:wasm-parity` | Builds the wasm with `--target nodejs` into `target/wasm-node/`, then runs `scripts/wasm-parity.mjs`. |

`scripts/wasm-parity.mjs` computes every golden stage fingerprint in wasm and compares it
with `crates/worldcore/tests/golden/hashes.txt`. Pass `--cheap` to check only the mesh and
noise stages.

The desktop build (`pnpm --filter @terraforge/ui build` → `dist/`) does not include the WASM
bundle.

## Deploying (static hosting)

Serve `apps/ui/dist-web/` as static files with these headers on every response:

```
Cross-Origin-Opener-Policy: same-origin
Cross-Origin-Embedder-Policy: require-corp
```

The `.wasm` files must be served as `Content-Type: application/wasm`.

- **Netlify / Cloudflare Pages**: `dist-web/_headers` already sets the headers (copied from
  `apps/ui/public-web/_headers`).
- **Vercel**: add a `headers` entry for `/(.*)` to `vercel.json`.
- **nginx**: `add_header Cross-Origin-Opener-Policy same-origin always;` and
  `add_header Cross-Origin-Embedder-Policy require-corp always;`, plus
  `types { application/wasm wasm; }`.
- **GitHub Pages**: custom headers are not supported, so the page is not cross-origin
  isolated. Everything works except cancelling a running job. A service-worker shim such as
  `coi-serviceworker` can add the headers.

All assets, including glyphs, are same-origin, so `require-corp` does not block anything.
If you add third-party resources, they need CORP/CORS headers, or switch COEP to
`credentialless` (Chromium and Firefox only).

## Known gaps

- Single-threaded. A Draft Phase F world takes about 8.2 s in headless Edge, compared with
  4.4 s for the native bench on a 24-thread machine. 100 Myr of Draft history takes about
  1.2 s. Higher quality levels scale accordingly.
- All state lives in one worker, so tiles queue behind long jobs. While history runs, the map
  refreshes only between jobs.
- wasm32 memory is limited to 4 GB, so Ultra quality is unlikely to fit.
- No OPFS frame cache. Reopening a project replays its history, as on desktop.
