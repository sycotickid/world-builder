import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import "maplibre-gl/dist/maplibre-gl.css";
import "./styles.css";
import { initEngine } from "./engine";
import { errorText } from "./lib/errors";

async function boot(): Promise<void> {
  const root = createRoot(document.getElementById("root")!);
  // Shell first: the engine choice (WASM probe, dynamic imports) and the app chunk load behind it.
  root.render(
    <div className="boot" role="status">
      <strong>Terracana</strong> <span className="muted">World Builder — loading…</span>
    </div>,
  );
  try {
    await initEngine();
  } catch (e) {
    root.render(
      <div className="boot" role="alert">
        <strong>Terracana</strong> <span className="muted">{errorText(e)}</span>
      </div>,
    );
    return;
  }
  const [{ App }, { installPrefsPersistence }] = await Promise.all([import("./App"), import("./lib/prefs")]);
  installPrefsPersistence();
  root.render(
    <StrictMode>
      <App />
    </StrictMode>,
  );
  if (import.meta.env.DEV || new URLSearchParams(location.search).has("debug")) {
    // Console/automation handle (dev builds, or `?debug`): `__terraforge.store.getState()`, actions, …
    void import("./dev").then((m) => m.installDevHandle());
  }
}

void boot();
