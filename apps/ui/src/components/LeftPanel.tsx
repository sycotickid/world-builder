import { lazy, Suspense } from "react";
import { LayersPanel } from "../features/explore/LayersPanel";
import { InspectorPanel } from "../features/inspector/InspectorPanel";
import { SetupPanel } from "../features/setup/SetupPanel";
import { type TabId, useStore } from "../store";

// Less-used tabs load on first open (smaller entry chunk, faster first paint).
const LabelsPanel = lazy(() => import("../features/labels/LabelsPanel").then((m) => ({ default: m.LabelsPanel })));
const ExportPanel = lazy(() => import("../features/export/ExportPanel").then((m) => ({ default: m.ExportPanel })));
const LibraryPanel = lazy(() => import("../features/library/LibraryPanel").then((m) => ({ default: m.LibraryPanel })));

const TABS: [TabId, string][] = [
  ["setup", "Setup"],
  ["layers", "Layers"],
  ["inspector", "Inspector"],
  ["labels", "Labels"],
  ["export", "Export"],
  ["library", "Library"],
];

export function LeftPanel() {
  const tab = useStore((s) => s.tab);
  const setTab = useStore((s) => s.setTab);
  return (
    <aside className="left">
      <nav className="tabs" role="tablist">
        {TABS.map(([id, name]) => (
          <button key={id} id={`tab-${id}`} role="tab" aria-selected={tab === id} aria-controls="tab-body" className={tab === id ? "active" : ""} onClick={() => setTab(id)}>
            {name}
          </button>
        ))}
      </nav>
      <div className="tab-body" id="tab-body" role="tabpanel" aria-labelledby={`tab-${tab}`}>
        <Suspense fallback={<p className="hint pad">Loading…</p>}>
          {tab === "setup" && <SetupPanel />}
          {tab === "layers" && <LayersPanel />}
          {tab === "inspector" && <InspectorPanel />}
          {tab === "labels" && <LabelsPanel />}
          {tab === "export" && <ExportPanel />}
          {tab === "library" && <LibraryPanel />}
        </Suspense>
      </div>
    </aside>
  );
}
