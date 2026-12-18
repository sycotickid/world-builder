import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import "maplibre-gl/dist/maplibre-gl.css";
import "./styles.css";
import { App } from "./App";

if (import.meta.env.DEV || new URLSearchParams(location.search).has("debug")) {
  // Console/automation handle (dev builds, or `?debug`): `__terraforge.store.getState()`, actions, …
  void import("./dev").then((m) => m.installDevHandle());
}

createRoot(document.getElementById("root")!).render(
  <StrictMode>
    <App />
  </StrictMode>,
);
