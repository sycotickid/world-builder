import { ExportPanel } from "../features/export/ExportPanel";
import { LayersPanel } from "../features/explore/LayersPanel";
import { InspectorPanel } from "../features/inspector/InspectorPanel";
import { LabelsPanel } from "../features/labels/LabelsPanel";
import { LibraryPanel } from "../features/library/LibraryPanel";
import { SetupPanel } from "../features/setup/SetupPanel";
import { type TabId, useStore } from "../store";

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
          <button key={id} role="tab" aria-selected={tab === id} className={tab === id ? "active" : ""} onClick={() => setTab(id)}>
            {name}
          </button>
        ))}
      </nav>
      <div className="tab-body">
        {tab === "setup" && <SetupPanel />}
        {tab === "layers" && <LayersPanel />}
        {tab === "inspector" && <InspectorPanel />}
        {tab === "labels" && <LabelsPanel />}
        {tab === "export" && <ExportPanel />}
        {tab === "library" && <LibraryPanel />}
      </div>
    </aside>
  );
}
