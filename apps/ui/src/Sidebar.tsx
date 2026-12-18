import type { Quality } from "@terraforge/engine-api";
import { engine } from "./engine";
import { useStore } from "./store";

const LAYERS: [string, string][] = [
  ["elevation", "Elevation"],
  ["steps:500", "Elevation steps (500 m)"],
  ["test", "Test pattern"],
];

export function Sidebar() {
  const { config, setConfig, summary, layer, setLayer, overlays, setOverlays, busy } = useStore();

  async function generate() {
    const st = useStore.getState();
    st.setBusy("Generating…");
    st.setError(null);
    try {
      st.setWorld(await engine.createNoiseWorld(st.config));
    } catch (e) {
      st.setError(String(e));
    } finally {
      st.setBusy(null);
    }
  }

  return (
    <aside className="sidebar">
      <section>
        <h2>World</h2>
        <label>
          Seed
          <input value={config.seed} onChange={(e) => setConfig((c) => void (c.seed = e.target.value))} />
        </label>
        <label>
          Quality
          <select value={config.quality} onChange={(e) => setConfig((c) => void (c.quality = e.target.value as Quality))}>
            <option value="draft">Draft (41k cells)</option>
            <option value="standard">Standard (164k)</option>
            <option value="high">High (655k)</option>
            <option value="ultra">Ultra (2.6M)</option>
          </select>
        </label>
        <label>
          Ocean fraction: {Math.round(config.planet.oceanFraction * 100)}%
          <input
            type="range"
            min={0.1}
            max={0.95}
            step={0.01}
            value={config.planet.oceanFraction}
            onChange={(e) => setConfig((c) => void (c.planet.oceanFraction = Number(e.target.value)))}
          />
        </label>
        <button className="primary" disabled={!!busy} onClick={generate}>
          Generate preview
        </button>
        {summary && (
          <p className="muted small">
            {summary.cells.toLocaleString()} cells · {summary.millis} ms · ocean {(summary.oceanFraction * 100).toFixed(1)}% ·{" "}
            {Math.round(summary.minElevation)} to {Math.round(summary.maxElevation)} m
          </p>
        )}
      </section>

      <section>
        <h2>Layers</h2>
        {LAYERS.map(([id, name]) => (
          <label key={id} className="row">
            <input type="radio" name="layer" checked={layer === id} onChange={() => setLayer(id)} />
            {name}
          </label>
        ))}
        <label className="row">
          <input type="checkbox" checked={overlays.hillshade} onChange={(e) => setOverlays({ hillshade: e.target.checked })} />
          Hillshade
        </label>
        <label className="row">
          <input type="checkbox" checked={overlays.terrain3d} onChange={(e) => setOverlays({ terrain3d: e.target.checked })} />
          3D terrain
        </label>
      </section>
    </aside>
  );
}
