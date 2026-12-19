import { useEffect } from "react";
import { ChroniclePanel } from "./features/chronicle/ChroniclePanel";
import { loadAnnotations, scheduleSave } from "./features/labels/actions";
import { PhaseFProgress } from "./features/timeline/PhaseFProgress";
import { TimelinePanel } from "./features/timeline/TimelinePanel";
import { LeftPanel } from "./components/LeftPanel";
import { Toasts } from "./components/Toasts";
import { TopBar } from "./components/TopBar";
import { engine } from "./engine";
import { errorText } from "./lib/errors";
import { MapView } from "./map/MapView";
import { useStore } from "./store";

export function App() {
  useEffect(() => {
    engine.info().then(
      (i) => useStore.getState().setEngineInfo(i),
      (e: unknown) => useStore.getState().pushToast("error", `Engine unavailable: ${errorText(e)}`),
    );

    // Annotations follow finished worlds and persist (debounced) on edit.
    const unsub = useStore.subscribe((s, prev) => {
      if (s.world?.id !== prev.world?.id || s.worldKind !== prev.worldKind) {
        void loadAnnotations(s.worldKind === "finished" ? (s.world?.id ?? null) : null);
      } else if (s.annotations !== prev.annotations && s.annotationsWorld && s.annotationsWorld === prev.annotationsWorld) {
        scheduleSave();
      }
    });
    return unsub;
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
            <ChroniclePanel />
          </div>
          <TimelinePanel />
        </main>
      </div>
      <Toasts />
    </div>
  );
}
