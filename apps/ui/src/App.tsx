import type { EngineInfo } from "@terraforge/engine-api";
import { useEffect, useState } from "react";
import { engine } from "./engine";
import { Globe } from "./Globe";

export function App() {
  const [info, setInfo] = useState<EngineInfo | null>(null);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    engine.info().then(setInfo, (e: unknown) => setError(String(e)));
  }, []);

  return (
    <div className="app">
      <Globe tileUrl={engine.tileUrl("test")} />
      <header className="hud">
        <strong>Terraforge</strong>
        {info && (
          <span>
            engine {info.engineVersion} · {info.host} · {info.threads} threads
          </span>
        )}
        {error && <span className="hud-error">engine unavailable: {error}</span>}
      </header>
    </div>
  );
}
