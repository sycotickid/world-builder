import { lazy, Suspense, useEffect } from "react";
import { PhaseFProgress } from "./features/timeline/PhaseFProgress";
import { TimelinePanel } from "./features/timeline/TimelinePanel";
import { LeftPanel } from "./components/LeftPanel";
import { Toasts } from "./components/Toasts";
import { TopBar } from "./components/TopBar";
import { engine } from "./engine";
import { errorText } from "./lib/errors";
import { MapView } from "./map/MapView";
import { useStore } from "./store";
import { installWorldSubscriptions } from "./workspace";

const ChroniclePanel = lazy(() => import("./features/chronicle/ChroniclePanel").then((m) => ({ default: m.ChroniclePanel })));

export function App() {
  const chronicleOpen = useStore((s) => s.chronicleOpen);

  useEffect(() => {
    engine.info().then(
      (i) => useStore.getState().setEngineInfo(i),
      (e: unknown) => useStore.getState().pushToast("error", `Engine unavailable: ${errorText(e)}`),
    );

    // Annotations and the inspector follow the displayed world.
    return installWorldSubscriptions();
  }, []);

  return (
    <div className="app">
      <TopBar />
      <div className="workspace">
        <LeftPanel />
        <main className="stage">
          <div className="stage-row">
            <div className="map-wrap">
              <MapView />
              <PhaseFProgress />
            </div>
            {chronicleOpen && (
              <Suspense fallback={null}>
                <ChroniclePanel />
              </Suspense>
            )}
          </div>
          <TimelinePanel />
        </main>
      </div>
      <Toasts />
    </div>
  );
}
