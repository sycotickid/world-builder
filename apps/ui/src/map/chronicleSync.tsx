/**
 * Chronicle ↔ map: era snapshot (paleo-coastline + ice raster, settlements / ruins / routes of
 * that era), past population as a heat map, the highlighted entry and era-by-era migration
 * animation.
 */
import type { TileGrid } from "@terraforge/engine-api";
import type { Map as MlMap } from "maplibre-gl";
import { useEffect, useRef } from "react";
import { engine } from "../engine";
import { useChronicle } from "../features/chronicle/state";
import { EMPTY_FC, fetchVectors } from "../lib/vectorCache";
import { useStore } from "../store";
import { swapSource } from "./buffered";
import type { Fonts } from "./glyphs";
import { gridBounds, tileGrid } from "./mapCoords";
import { addLayerAt, ensureGeoJson, setGeoJson, setVisible } from "./slots";

/** Present-day vector layers hidden under an era snapshot (VectorSync owns their visibility). */
export const PRESENT_LAYERS = new Set(["v-settlements", "v-settlements-label", "v-routes", "v-migrations"]);

/** Double-buffered raster: a new time keeps the old tiles up until the new ones have loaded,
 * so scrubbing never flashes the overlay empty or shows late tiles of an old time. */
function setRaster(map: MlMap, id: string, url: string | null, grid: TileGrid, opacity: number): void {
  swapSource(map, id, url, {
    grid,
    source: (u) => ({ type: "raster", tiles: [u], tileSize: 256, maxzoom: 10, ...gridBounds(grid) }),
    layer: (source, layerId) => ({ id: layerId, type: "raster", source, paint: { "raster-opacity": opacity, "raster-fade-duration": 0 } }),
    slot: "overlay",
  });
}

/** Migration path up to `kyr` (paths are [lat, lon, kyrBp], oldest first). */
function pathUntil(path: [number, number, number][], kyr: number | null): [number, number][] {
  const out: [number, number][] = [];
  for (let i = 0; i < path.length; i++) {
    const [lat, lon, t] = path[i]!;
    if (kyr !== null && t < kyr) {
      const prev = path[i - 1];
      if (prev && prev[2] > t) {
        const f = (prev[2] - kyr) / (prev[2] - t);
        out.push([prev[1] + (lon - prev[1]) * f, prev[0] + (lat - prev[0]) * f]);
      }
      break;
    }
    out.push([lon, lat]);
  }
  // Unwrap longitudes so lines don't cross the whole map.
  for (let i = 1; i < out.length; i++) {
    while (out[i]![0] - out[i - 1]![0] > 180) out[i]![0] -= 360;
    while (out[i - 1]![0] - out[i]![0] > 180) out[i]![0] += 360;
  }
  return out;
}

export function ChronicleSync({ map, fonts }: { map: MlMap; fonts: Fonts | null }) {
  const open = useStore((s) => s.chronicleOpen);
  const worldKind = useStore((s) => s.worldKind);
  const worldId = useChronicle((s) => s.worldId);
  const doc = useChronicle((s) => s.doc);
  const edits = useChronicle((s) => s.edits);
  const era = useChronicle((s) => s.era);
  const at = useChronicle((s) => s.at);
  const snapshot = useChronicle((s) => s.snapshot);
  const heat = useChronicle((s) => s.heat);
  const highlight = useChronicle((s) => s.highlight);
  const animKyr = useChronicle((s) => s.animKyr);
  const namesVersion = useChronicle((s) => s.namesVersion);
  const current = useStore((s) => s.world?.id ?? null);
  const active = open && worldKind === "finished" && !!doc && current === worldId;
  const kyr = active && era !== null ? (at ?? doc?.eras[era]?.snapshotKyrBp ?? null) : null;
  const grid = useStore((s) => tileGrid(s.projection));
  const token = useRef(0);

  // Layers once.
  useEffect(() => {
    for (const id of ["chron-routes", "chron-settlements", "chron-mig", "chron-mig-head", "chron-hl"]) ensureGeoJson(map, id);
    addLayerAt(map, { id: "chron-routes", type: "line", source: "chron-routes", paint: { "line-color": ["match", ["get", "kind"], "sea", "#7fb8ff", "#e0a96d"], "line-width": ["match", ["get", "kind"], "trade", 1.8, 1.1], "line-dasharray": [2, 1.2] } }, "line");
    addLayerAt(map, { id: "chron-mig", type: "line", source: "chron-mig", paint: { "line-color": "#ff4d5e", "line-width": 2.6, "line-opacity": 0.9 }, layout: { "line-cap": "round" } }, "line");
    addLayerAt(map, { id: "chron-mig-head", type: "circle", source: "chron-mig-head", paint: { "circle-radius": 5, "circle-color": "#ff4d5e", "circle-stroke-color": "#fff", "circle-stroke-width": 1.5 } }, "symbol");
    addLayerAt(
      map,
      {
        id: "chron-settlements",
        type: "circle",
        source: "chron-settlements",
        paint: {
          "circle-radius": ["match", ["get", "class"], "city", 6, "town", 4.2, "ruin", 3.4, 2.4],
          "circle-color": ["match", ["get", "class"], "ruin", "rgba(0,0,0,0)", "city", "#ffffff", "town", "#ffe8b0", "#ffd27a"],
          "circle-stroke-color": ["match", ["get", "class"], "ruin", "#c9b8a0", "#1b1b1b"],
          "circle-stroke-width": ["match", ["get", "class"], "ruin", 1.6, 1],
        },
      },
      "symbol",
    );
    if (fonts)
      addLayerAt(
        map,
        {
          id: "chron-settlements-label",
          type: "symbol",
          source: "chron-settlements",
          filter: ["any", ["==", ["get", "class"], "city"], ["all", ["==", ["get", "class"], "town"], [">=", ["zoom"], 3]], ["all", ["==", ["get", "class"], "ruin"], [">=", ["zoom"], 4]]],
          layout: { "text-field": ["get", "name"], "text-font": [fonts.regular], "text-size": ["match", ["get", "class"], "city", 13, 11], "text-offset": [0, 0.9], "text-anchor": "top", "text-optional": true },
          paint: { "text-color": ["match", ["get", "class"], "ruin", "#d8c8b0", "#fff6e0"], "text-halo-color": "rgba(0,0,0,0.8)", "text-halo-width": 1.2 },
        },
        "symbol",
      );
    addLayerAt(map, { id: "chron-hl", type: "circle", source: "chron-hl", paint: { "circle-radius": 14, "circle-color": "rgba(255,210,90,0.18)", "circle-stroke-color": "#ffd25a", "circle-stroke-width": 2.5 } }, "symbol");
  }, [map, fonts]);

  // Era snapshot rasters + vectors.
  useEffect(() => {
    const show = active && snapshot && kyr !== null;
    const w = worldId ?? "";
    setRaster(map, "chron-paleo", show ? engine.tileUrl(w, `paleo:${kyr!.toFixed(3)}`, undefined, grid) : null, grid, 0.95);
    for (const id of ["chron-routes", "chron-settlements", "chron-settlements-label"]) setVisible(map, id, show);
    // VectorSync hides the present-day layers while this is set (one owner of their visibility).
    if (useChronicle.getState().snapshotShown !== show) useChronicle.getState().set({ snapshotShown: show });
    if (!show) {
      setGeoJson(map, "chron-routes", EMPTY_FC);
      setGeoJson(map, "chron-settlements", EMPTY_FC);
      return;
    }
    const my = ++token.current;
    const t = kyr!.toFixed(3);
    void Promise.all([fetchVectors(w, `era-settlements:${t}`), fetchVectors(w, `era-routes:${t}`)]).then(
      ([s, r]) => {
        if (my !== token.current) return;
        setGeoJson(map, "chron-settlements", s);
        setGeoJson(map, "chron-routes", r);
      },
      () => undefined,
    );
  }, [map, active, snapshot, kyr, worldId, namesVersion, grid]);

  // Population heat map (the era's, or today's).
  useEffect(() => {
    const show = active && heat;
    setRaster(map, "chron-heat", show ? engine.tileUrl(worldId ?? "", `population-at:${(kyr ?? 0).toFixed(3)}`, undefined, grid) : null, grid, 0.85);
  }, [map, active, heat, kyr, worldId, grid]);

  // Highlight.
  useEffect(() => {
    setGeoJson(map, "chron-hl", active && highlight ? { type: "Feature", properties: {}, geometry: { type: "Point", coordinates: [highlight.lon, highlight.lat] } } : EMPTY_FC);
  }, [map, active, highlight]);

  // Migrations: those of the selected era (animated while playing), all when at the present.
  useEffect(() => {
    if (!active || !doc) {
      setGeoJson(map, "chron-mig", EMPTY_FC);
      setGeoJson(map, "chron-mig-head", EMPTY_FC);
      return;
    }
    const e = era !== null ? doc.eras[era] : null;
    const list = doc.migrations.filter((m) => (e ? m.startKyrBp >= e.endKyrBp && m.endKyrBp <= e.startKyrBp : false));
    const lines: GeoJSON.Feature[] = [];
    const heads: GeoJSON.Feature[] = [];
    for (const m of list) {
      const until = animKyr ?? (e ? Math.max(e.endKyrBp, m.endKyrBp) : null);
      const coords = pathUntil(m.path, until);
      if (coords.length >= 2) lines.push({ type: "Feature", properties: { key: m.key, name: edits.renames[m.key] ?? doc.names[m.key] ?? "" }, geometry: { type: "LineString", coordinates: coords } });
      if (animKyr !== null && coords.length > 0 && animKyr > m.endKyrBp) heads.push({ type: "Feature", properties: {}, geometry: { type: "Point", coordinates: coords[coords.length - 1]! } });
    }
    setGeoJson(map, "chron-mig", { type: "FeatureCollection", features: lines });
    setGeoJson(map, "chron-mig-head", { type: "FeatureCollection", features: heads });
  }, [map, active, doc, edits, era, animKyr]);

  // Clean up when the panel closes.
  useEffect(() => {
    if (active) return;
    setRaster(map, "chron-paleo", null, grid, 0);
    setRaster(map, "chron-heat", null, grid, 0);
  }, [map, active, grid]);

  return null;
}
