import type { EngineInfo } from "@terraforge/engine-api";
import { useEffect, useState } from "react";
import { engine } from "./engine";
import { MapView } from "./MapView";
import { Sidebar } from "./Sidebar";
import { useStore } from "./store";

export function App() {
  const [info, setInfo] = useState<EngineInfo | null>(null);
  const error = useStore((s) => s.error);
  const busy = useStore((s) => s.busy);

  useEffect(() => {
    engine.info().then(setInfo, (e: unknown) => useStore.getState().setError(`engine unavailable: ${String(e)}`));
  }, []);

  return (
    <div className="app">
      <Sidebar />
      <main className="stage">
        <MapView />
        <div className="hud">
          <strong>Terraforge</strong>
          {info && (
            <span className="muted">
              engine {info.engineVersion} · {info.host} · {info.threads} threads
            </span>
          )}
          {busy && <span className="busy">{busy}</span>}
          {error && <span className="hud-error">{error}</span>}
        </div>
      </main>
    </div>
  );
}
