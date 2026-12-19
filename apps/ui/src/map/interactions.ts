import type { MapLayerMouseEvent, MapMouseEvent, Map as MlMap, PointLike } from "maplibre-gl";
import { inspectAt } from "../features/inspector/actions";
import { addPoint, finishDraft, moveSelectedTo } from "../features/labels/actions";
import { store } from "../store";

type Pos = [number, number];

function hit(map: MlMap, e: MapMouseEvent, layers: string[]): GeoJSON.Feature | null {
  const present = layers.filter((l) => map.getLayer(l) && map.getLayoutProperty(l, "visibility") !== "none");
  if (!present.length) return null;
  const box: [PointLike, PointLike] = [
    [e.point.x - 5, e.point.y - 5],
    [e.point.x + 5, e.point.y + 5],
  ];
  return map.queryRenderedFeatures(box, { layers: present })[0] ?? null;
}

function onClick(map: MlMap, e: MapMouseEvent): void {
  const s = store();
  const pos: Pos = [e.lngLat.lng, e.lngLat.lat];
  switch (s.tool) {
    case "seed": {
      const f = hit(map, e, ["setup-seed"]);
      if (f) return s.selectSeed(Number(f.properties?.["idx"]));
      s.setConfig((c) => void c.tectonics.continentalSeeds.push({ lat: pos[1], lon: pos[0], size: 1, cratonAgeMyr: 2500, drift: null }));
      return s.selectSeed(store().config.tectonics.continentalSeeds.length - 1);
    }
    case "spawn":
      // Start inside the simulated period (the engine clamps later starts and warns).
      return s.setConfig(
        (c) =>
          void c.population.spawns.push({
            lat: pos[1],
            lon: pos[0],
            startKyrBp: Math.max(1, Math.min(60, Math.floor(c.population.simYears / 1000))),
            initialSize: 150,
          }),
      );
    case "pin":
    case "text":
      return addPoint(s.tool, pos);
    case "line":
    case "polygon":
      return s.setDraft([...s.draft, pos]);
    case "measure-line":
    case "measure-area":
      return s.setMeasure([...s.measure, pos]);
    case "move":
      return moveSelectedTo(pos);
    case "inspect": {
      if (s.tab === "labels") {
        const ann = hit(map, e, ["ann-pin", "ann-text", "ann-text-fallback", "ann-line", "ann-fill"]);
        if (ann) return s.selectAnn(String(ann.properties?.["id"]));
        const lbl = hit(map, e, ["v-labels"]);
        if (lbl) return s.selectLabel(String(lbl.properties?.["key"]));
      }
      if (s.tab === "setup") {
        const f = hit(map, e, ["setup-seed"]);
        if (f) return s.selectSeed(Number(f.properties?.["idx"]));
        return;
      }
      void inspectAt(pos[0], pos[1]);
    }
  }
}

/** Registers all map mouse/keyboard handlers. Returns a disposer. */
export function attachInteractions(map: MlMap): () => void {
  let dragging: number | null = null;
  let frame = 0;

  const click = (e: MapMouseEvent) => onClick(map, e);

  const dblclick = (e: MapMouseEvent) => {
    const s = store();
    if (s.tool === "line" || s.tool === "polygon") {
      e.preventDefault();
      // The two clicks of the double-click each added a vertex; drop the duplicate.
      s.setDraft(s.draft.slice(0, -1));
      finishDraft();
    } else if (s.tool.startsWith("measure")) {
      e.preventDefault();
      s.setMeasure(s.measure.slice(0, -1));
    }
  };

  const seedDown = (e: MapLayerMouseEvent) => {
    const s = store();
    if (s.tab !== "setup" || (s.tool !== "seed" && s.tool !== "inspect")) return;
    const idx = Number(e.features?.[0]?.properties?.["idx"]);
    if (!Number.isFinite(idx)) return;
    e.preventDefault();
    dragging = idx;
    s.selectSeed(idx);
    map.getCanvas().style.cursor = "grabbing";
  };

  const move = (e: MapMouseEvent) => {
    if (dragging === null) return;
    const idx = dragging;
    const { lng, lat } = e.lngLat;
    cancelAnimationFrame(frame);
    frame = requestAnimationFrame(() =>
      store().setConfig((c) => {
        const seed = c.tectonics.continentalSeeds[idx];
        if (seed) {
          seed.lat = Math.round(Math.max(-89, Math.min(89, lat)) * 100) / 100;
          seed.lon = Math.round((((((lng + 180) % 360) + 360) % 360) - 180) * 100) / 100;
        }
      }),
    );
  };

  const up = () => {
    if (dragging === null) return;
    dragging = null;
    map.getCanvas().style.cursor = store().tool === "inspect" ? "" : "crosshair";
  };

  const seedEnter = () => {
    if (store().tab === "setup") map.getCanvas().style.cursor = "grab";
  };
  const seedLeave = () => {
    if (dragging === null) map.getCanvas().style.cursor = store().tool === "inspect" ? "" : "crosshair";
  };

  const key = (e: KeyboardEvent) => {
    if (e.target instanceof HTMLInputElement || e.target instanceof HTMLTextAreaElement) return;
    const s = store();
    if (e.key === "Escape") {
      if (s.draft.length || s.measure.length) {
        s.setDraft([]);
        s.setMeasure([]);
      } else if (s.tool !== "inspect") s.setTool("inspect");
    } else if (e.key === "Enter" && (s.tool === "line" || s.tool === "polygon")) finishDraft();
    else if ((e.key === "Delete" || e.key === "Backspace") && s.tab === "setup" && s.selectedSeed !== null) {
      const i = s.selectedSeed;
      s.setConfig((c) => void c.tectonics.continentalSeeds.splice(i, 1));
      s.selectSeed(null);
    }
  };

  map.on("click", click);
  map.on("dblclick", dblclick);
  map.on("mousedown", "setup-seed", seedDown);
  map.on("mouseenter", "setup-seed", seedEnter);
  map.on("mouseleave", "setup-seed", seedLeave);
  map.on("mousemove", move);
  map.on("mouseup", up);
  window.addEventListener("keydown", key);
  return () => {
    map.off("click", click);
    map.off("dblclick", dblclick);
    map.off("mousedown", "setup-seed", seedDown);
    map.off("mouseenter", "setup-seed", seedEnter);
    map.off("mouseleave", "setup-seed", seedLeave);
    map.off("mousemove", move);
    map.off("mouseup", up);
    window.removeEventListener("keydown", key);
  };
}
