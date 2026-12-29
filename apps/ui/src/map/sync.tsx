/**
 * Null-rendering components that keep MapLibre sources/layers in step with the store.
 * Sources are updated in place (`setData`, paint/layout properties) or double-buffered for tiled
 * sources (see ./buffered.ts); the map itself is never recreated.
 */
import type { TileGrid } from "@terraforge/engine-api";
import type { Map as MlMap } from "maplibre-gl";
import { useEffect, useRef } from "react";
import { engine } from "../engine";
import { annProps, applyOverrides } from "../lib/annotations";
import { errorText } from "../lib/errors";
import { densify, terminatorPolygon } from "../lib/geo";
import { layerDef, resolveLayer, VECTOR_DEFS, vectorKind } from "../lib/layers";
import { EMPTY_FC, fetchVectors } from "../lib/vectorCache";
import { useChronicle } from "../features/chronicle/state";
import { setRegions } from "../features/explore/regionDetail";
import { ELEVATION_LAYER } from "../features/export/kinds";
import { store, useStore } from "../store";
import type { VectorToggle } from "../store/types";
import { allLayers, isReplacing, swapSource } from "./buffered";
import { applyProjection } from "./flatCamera";
import type { Size } from "./flatMaps";
import { fromMap, gridBounds, tileGrid } from "./mapCoords";
import { PRESENT_LAYERS } from "./chronicleSync";
import type { Fonts } from "./glyphs";
import { COARSE_RIVER_LAYERS, DETAIL_RIVERS_MINZOOM, detailRiverLayer, vectorLayers } from "./layerSpecs";
import { setupFeatures } from "./setupFeatures";
import { addLayerAt, ensureGeoJson, setGeoJson, setVisible, type Slot } from "./slots";

interface Props {
  map: MlMap;
}

/** Tile URL; elevation-based layers carry the detail-erosion flag and version. */
function tileUrl(worldId: string, layer: string, grid: TileGrid, detailOn: boolean, version: number): string {
  return engine.tileUrl(worldId, layer, ELEVATION_LAYER.test(layer) ? { on: detailOn, version } : undefined, grid);
}

function rasterSwap(map: MlMap, key: "base" | "overlay", url: string | null, grid: TileGrid, slot: Slot, opacity: number): void {
  swapSource(map, key, url, {
    grid,
    source: (u) => ({ type: "raster", tiles: [u], tileSize: 256, maxzoom: 14, ...gridBounds(grid) }),
    layer: (source, id) => ({ id, type: "raster", source, paint: { "raster-fade-duration": 0, "raster-opacity": opacity } }),
    slot,
  });
}

function demSource(url: string, grid: TileGrid) {
  return { type: "raster-dem" as const, tiles: [url], tileSize: 256, encoding: "terrarium" as const, maxzoom: 12, ...gridBounds(grid) };
}

/** Applies hillshade paint/visibility from the store to every buffered hillshade layer. */
export function applyHillshadeStyle(map: MlMap): void {
  const s = store();
  for (const id of allLayers(map, "hillshade")) {
    map.setLayoutProperty(id, "visibility", s.hillshade ? "visible" : "none");
    map.setPaintProperty(id, "hillshade-exaggeration", s.hillshadeExaggeration);
    const sun = s.sunState;
    map.setPaintProperty(id, "hillshade-illumination-anchor", sun ? "map" : "viewport");
    map.setPaintProperty(id, "hillshade-illumination-direction", sun ? sun.azimuthDeg : 335);
    map.setPaintProperty(id, "hillshade-illumination-altitude", sun ? Math.max(1, Math.min(90, sun.elevationDeg)) : 45);
  }
}

export function RasterSync({ map }: Props) {
  const worldId = useStore((s) => s.world?.id ?? null);
  const base = useStore((s) => s.baseLayer);
  const month = useStore((s) => s.month);
  const stepM = useStore((s) => s.stepM);
  const baseOpacity = useStore((s) => s.baseOpacity);
  const overlay = useStore((s) => s.overlayLayer);
  const overlayOpacity = useStore((s) => s.overlayOpacity);
  const hillshade = useStore((s) => s.hillshade);
  const hsEx = useStore((s) => s.hillshadeExaggeration);
  const sun = useStore((s) => s.sunState);
  const terrain = useStore((s) => s.terrain3d);
  const terrainEx = useStore((s) => s.terrainExaggeration);
  const detailOn = useStore((s) => s.detailRelief);
  const detailVersion = useStore((s) => s.detailVersion);
  const grid = useStore((s) => tileGrid(s.projection));

  useEffect(() => {
    const url = worldId ? tileUrl(worldId, resolveLayer(base, month, stepM), grid, detailOn, detailVersion) : null;
    rasterSwap(map, "base", url, grid, "base", store().baseOpacity);
  }, [map, worldId, base, month, stepM, grid, detailOn, detailVersion]);

  useEffect(() => {
    for (const id of allLayers(map, "base")) map.setPaintProperty(id, "raster-opacity", baseOpacity);
  }, [map, baseOpacity]);

  useEffect(() => {
    const url = worldId && overlay ? tileUrl(worldId, resolveLayer(overlay, month, stepM), grid, detailOn, detailVersion) : null;
    rasterSwap(map, "overlay", url, grid, "overlay", store().overlayOpacity);
  }, [map, worldId, overlay, month, stepM, grid, detailOn, detailVersion]);

  useEffect(() => {
    for (const id of allLayers(map, "overlay")) map.setPaintProperty(id, "raster-opacity", overlayOpacity);
  }, [map, overlayOpacity]);

  // Hillshade from the bathymetric DEM.
  useEffect(() => {
    swapSource(map, "hillshade", worldId ? tileUrl(worldId, "dem-bathy", grid, detailOn, detailVersion) : null, {
      grid,
      source: (u) => demSource(u, grid),
      layer: (source, id) => ({
        id,
        type: "hillshade",
        source,
        paint: { "hillshade-shadow-color": "#1a1410", "hillshade-highlight-color": "#fffaf0" },
      }),
      slot: "hillshade",
    });
    applyHillshadeStyle(map);
  }, [map, worldId, grid, detailOn, detailVersion]);

  useEffect(() => applyHillshadeStyle(map), [map, hillshade, hsEx, sun]);

  // 3D terrain from the land-only DEM (a source in use by terrain cannot be removed, so detach first).
  const terrainSrc = useRef<{ id: string; url: string } | null>(null);
  useEffect(() => {
    const url = worldId && terrain ? tileUrl(worldId, "dem", grid, detailOn, detailVersion) : null;
    if (terrainSrc.current?.url !== url) {
      if (map.getTerrain()) map.setTerrain(null);
      if (terrainSrc.current && map.getSource(terrainSrc.current.id)) map.removeSource(terrainSrc.current.id);
      terrainSrc.current = null;
      if (url) {
        const id = `terrain-src-${Date.now().toString(36)}`;
        map.addSource(id, demSource(url, grid));
        terrainSrc.current = { id, url };
      }
    }
    if (terrainSrc.current) map.setTerrain({ source: terrainSrc.current.id, exaggeration: terrainEx });
  }, [map, worldId, terrain, terrainEx, grid, detailOn, detailVersion]);

  return null;
}
/** Vector errors already reported for the displayed world (cleared when the world changes). */
const warned = new Set<string>();
let warnedWorld: string | null = null;

/** Error toast once per world and message. */
function warnOnce(worldId: string, key: string, text: string): void {
  if (warnedWorld !== worldId) {
    warned.clear();
    warnedWorld = worldId;
  }
  if (warned.has(key)) return;
  warned.add(key);
  store().pushToast("error", text);
}

/** Engine helpers bound once (stable identities for effect deps). */
const vectorTileUrl = engine.vectorTileUrl?.bind(engine);
const detailStatus = engine.detailStatus?.bind(engine);
const detailClear = engine.detailClear?.bind(engine);
const noteInteraction = engine.noteInteraction?.bind(engine);

export function VectorSync({ map, fonts }: Props & { fonts: Fonts | null }) {
  const world = useStore((s) => s.world);
  const vectors = useStore((s) => s.vectors);
  const contourStep = useStore((s) => s.contourStep);
  const month = useStore((s) => s.month);
  const annotations = useStore((s) => s.annotations);
  const selectedLabel = useStore((s) => s.selectedLabel);
  const namesVersion = useChronicle((s) => s.namesVersion);
  const snapshotShown = useChronicle((s) => s.snapshotShown);
  const loaded = useRef<Partial<Record<VectorToggle, string>>>({});
  const rawLabels = useRef<GeoJSON.FeatureCollection>(EMPTY_FC);

  // Sources and layers once (hidden until toggled).
  useEffect(() => {
    for (const def of VECTOR_DEFS) {
      ensureGeoJson(map, `v-${def.id}`);
      for (const { layer, slot, text } of vectorLayers(def.id, fonts)) {
        if (text && !fonts) continue;
        addLayerAt(map, layer, slot);
        setVisible(map, layer.id, false);
      }
    }
  }, [map, fonts]);

  useEffect(() => {
    for (const def of VECTOR_DEFS) {
      const available = !!world && (def.stage === null || world.stages.includes(def.stage));
      const on = vectors[def.id] && available;
      // Under a chronicle era snapshot the present-day settlements, routes and migrations hide.
      for (const { layer } of vectorLayers(def.id, fonts)) setVisible(map, layer.id, on && !(snapshotShown && PRESENT_LAYERS.has(layer.id)));
      if (!on || !world) continue;
      const kind = vectorKind(def.id, { contourStep, month });
      const key = `${world.id}|${kind}|${namesVersion}`;
      if (loaded.current[def.id] === key) continue;
      loaded.current[def.id] = key;
      fetchVectors(world.id, kind).then(
        (fc) => {
          if (loaded.current[def.id] !== key) return;
          if (def.id === "labels") {
            rawLabels.current = fc;
            setGeoJson(map, "v-labels", applyOverrides(fc, store().annotations));
          } else setGeoJson(map, `v-${def.id}`, fc);
        },
        (e: unknown) => {
          if (loaded.current[def.id] !== key) return;
          loaded.current[def.id] = undefined;
          // Don't leave the previous world's lines on this world's terrain.
          if (def.id === "labels") rawLabels.current = EMPTY_FC;
          setGeoJson(map, `v-${def.id}`, EMPTY_FC);
          warnOnce(world.id, `${def.id}:${errorText(e)}`, `Vectors "${kind}": ${errorText(e)}`);
        },
      );
    }
  }, [map, fonts, world, vectors, contourStep, month, namesVersion, snapshotShown]);

  // Auto-label overrides follow the annotation collection.
  useEffect(() => {
    setGeoJson(map, "v-labels", applyOverrides(rawLabels.current, annotations));
  }, [map, annotations]);

  useEffect(() => {
    if (map.getLayer("v-labels-selected")) map.setFilter("v-labels-selected", ["==", ["get", "key"], selectedLabel ?? "__none__"]);
  }, [map, selectedLabel]);

  return null;
}

export function AnnotationSync({ map }: Props) {
  const annotations = useStore((s) => s.annotations);
  const selected = useStore((s) => s.selectedAnn);
  const tool = useStore((s) => s.tool);
  const draft = useStore((s) => s.draft);
  const measure = useStore((s) => s.measure);

  useEffect(() => {
    const features: GeoJSON.Feature[] = [];
    for (const f of annotations.features) {
      const p = annProps(f);
      if (p && f.geometry) features.push({ ...f, properties: { ...p, selected: p.id === selected } });
    }
    setGeoJson(map, "ann", { type: "FeatureCollection", features });
  }, [map, annotations, selected]);

  useEffect(() => {
    const pts = tool.startsWith("measure") ? measure : draft;
    const closed = tool === "polygon" || tool === "measure-area";
    const features: GeoJSON.Feature[] = pts.map((p) => ({ type: "Feature", properties: {}, geometry: { type: "Point", coordinates: p } }));
    if (pts.length >= 2) {
      const line = densify(pts, closed);
      features.push({
        type: "Feature",
        properties: {},
        geometry: closed && pts.length >= 3 ? { type: "Polygon", coordinates: [line] } : { type: "LineString", coordinates: line },
      });
    }
    setGeoJson(map, "draft", { type: "FeatureCollection", features });
  }, [map, tool, draft, measure]);

  return null;
}

export function SetupSync({ map }: Props) {
  const tab = useStore((s) => s.tab);
  const config = useStore((s) => s.config);
  const selected = useStore((s) => s.selectedSeed);

  useEffect(() => {
    const show = tab === "setup";
    for (const id of ["setup-seed", "setup-arrow", "setup-spawn"]) setVisible(map, id, show);
    if (show) setGeoJson(map, "setup", setupFeatures(config, selected));
  }, [map, tab, config, selected]);

  return null;
}

export function InspectSync({ map }: Props) {
  const cell = useStore((s) => s.cell);
  useEffect(() => {
    setGeoJson(
      map,
      "inspect-pt",
      cell ? { type: "Feature", properties: {}, geometry: { type: "Point", coordinates: [cell.lon, cell.lat] } } : EMPTY_FC,
    );
  }, [map, cell]);
  return null;
}

export function SunSync({ map }: Props) {
  const worldId = useStore((s) => s.world?.id ?? null);
  const enabled = useStore((s) => s.sunEnabled);
  const day = useStore((s) => s.dayOfYear);
  const hour = useStore((s) => s.hourUtc);
  const terminator = useStore((s) => s.terminator);
  const sun = useStore((s) => s.sunState);

  useEffect(() => {
    if (!enabled || !worldId) {
      store().setMap({ sunState: null });
      return;
    }
    let timer = 0;
    let token = 0;
    let failed = false;
    const query = () => {
      window.clearTimeout(timer);
      timer = window.setTimeout(() => {
        const my = ++token;
        const [lon, lat] = fromMap(map.getCenter());
        engine.sun(worldId, day, hour, lat, lon).then(
          (s) => {
            failed = false;
            if (my === token) store().setMap({ sunState: s });
          },
          (e: unknown) => {
            // One toast per failure streak, not one per pan.
            if (my !== token || failed) return;
            failed = true;
            store().pushToast("error", `Sun position: ${errorText(e)}`);
          },
        );
      }, 120);
    };
    query();
    map.on("moveend", query);
    return () => {
      window.clearTimeout(timer);
      // A reply still in flight belongs to the old world, day or hour.
      token++;
      map.off("moveend", query);
    };
  }, [map, worldId, enabled, day, hour]);

  useEffect(() => {
    const on = terminator && !!sun;
    setVisible(map, "terminator", on);
    if (on && sun) setGeoJson(map, "terminator", terminatorPolygon(sun.lat, sun.lon));
  }, [map, terminator, sun]);

  return null;
}

/** Mounted before the other syncs, so they see the new projection when it changes. */
export function ProjectionSync({ map }: Props) {
  const projection = useStore((s) => s.projection);
  const size = useRef<Size | null>(null);

  useEffect(() => {
    const stop = applyProjection(map, projection, size.current);
    const note = () => {
      const box = map.getContainer();
      size.current = { width: box.clientWidth, height: box.clientHeight };
    };
    note();
    map.on("resize", note);
    return () => {
      stop();
      map.off("resize", note);
    };
  }, [map, projection]);

  return null;
}

export function ViewSync() {
  const world = useStore((s) => s.world);
  const base = useStore((s) => s.baseLayer);

  // Keep the base layer valid for the world on display.
  useEffect(() => {
    const def = layerDef(base);
    if (world && def && def.stage && !world.stages.includes(def.stage)) store().setMap({ baseLayer: "elevation" });
  }, [world, base]);

  return null;
}

/**
 * Detail-erosion refresh: polls the engine's background solver and, when newly solved patches
 * are available, bumps the tile-URL version so deep-zoom tiles re-render (double-buffered, no
 * flash). While work is still pending, refreshes are spaced out so panning does not reload the
 * view every second; the last refresh happens as soon as the queue drains. A refresh waits for the
 * previous one to load: replacing it halfway would take the detail it already shows away again.
 *
 * Map gestures are reported to the engine so a patch solve (which blocks the web worker serving
 * tiles) never starts mid-gesture, and the queue is dropped when the displayed world changes so
 * patches of a world no longer shown do not delay the new world's tiles.
 */
export function DetailSync({ map }: Props) {
  const worldId = useStore((s) => s.world?.id ?? null);
  const on = useStore((s) => s.detailRelief);

  useEffect(() => {
    const status = detailStatus;
    if (!on || !worldId || !status) {
      store().setMap({ detailPending: 0 });
      return;
    }
    let stopped = false;
    let busy = false;
    let lastSwap = 0;
    let lastVersion = -1;
    let idleSince = performance.now();
    let timer = 0;
    // 1 s while patches are queued or just after a view change; backs off to 5 s when idle;
    // paused while the window is hidden or the view is too shallow for detail tiles.
    const schedule = () => {
      window.clearTimeout(timer);
      if (stopped || document.hidden) return;
      const idle = performance.now() - idleSince > 3000;
      timer = window.setTimeout(() => void poll(), idle ? 5000 : 1000);
    };
    const wake = () => {
      idleSince = performance.now();
      void poll();
    };
    const poll = async () => {
      if (busy || stopped) return;
      if (document.hidden) return;
      // Shallow views have no detail tiles; idle until the next zoom/move wakes us.
      if (map.getZoom() < 4 && store().detailPending === 0) return schedule();
      busy = true;
      try {
        const st = await status();
        if (st.pending > 0 || st.version !== lastVersion) idleSince = performance.now();
        lastVersion = st.version;
        if (stopped) return;
        const s = store();
        if (s.detailPending !== st.pending) s.setMap({ detailPending: st.pending });
        setRegions(st.regions ?? []);
        const now = performance.now();
        // Shallow views have no detail tiles: keep their URLs (and tile cache) stable.
        const deep = map.getZoom() >= 5;
        if (deep && st.version !== s.detailVersion && !isReplacing(map) && (st.pending === 0 || now - lastSwap > 4000)) {
          lastSwap = now;
          s.setMap({ detailVersion: st.version });
        }
      } catch {
        // engine busy or gone; try again next tick
      } finally {
        busy = false;
        schedule();
      }
    };
    const onVisible = () => !document.hidden && wake();
    const onGesture = () => noteInteraction?.();
    void poll();
    map.on("zoomend", wake);
    map.on("moveend", wake);
    map.on("move", onGesture);
    document.addEventListener("visibilitychange", onVisible);
    return () => {
      stopped = true;
      window.clearTimeout(timer);
      map.off("zoomend", wake);
      map.off("moveend", wake);
      map.off("move", onGesture);
      document.removeEventListener("visibilitychange", onVisible);
      void detailClear?.().catch(() => undefined);
    };
  }, [map, worldId, on]);

  return null;
}

/**
 * Detail rivers: with detail relief on, river lines from zoom 5 come from the engine's river
 * vector tiles, which follow the detail-eroded valleys where patches are solved (and fall back to
 * the coarse network elsewhere). The coarse GeoJSON layers stop at that zoom. The tile URL carries
 * the detail version (double-buffered like the rasters), so lines move into the valleys as soon as
 * the relief does.
 */
export function RiverDetailSync({ map }: Props) {
  const world = useStore((s) => s.world);
  const riversOn = useStore((s) => s.vectors.rivers);
  const detailOn = useStore((s) => s.detailRelief);
  const version = useStore((s) => s.detailVersion);
  const grid = useStore((s) => tileGrid(s.projection));
  const urlOf = vectorTileUrl;
  const active = !!world && !!urlOf && riversOn && detailOn && world.stages.includes("hydrology");

  useEffect(() => {
    const url = active && world && urlOf ? urlOf(world.id, "rivers", { on: true, version }, grid) : null;
    swapSource(map, "rivers-detail", url, {
      grid,
      source: (u) => ({ type: "vector", tiles: [u], minzoom: DETAIL_RIVERS_MINZOOM, maxzoom: 10, ...gridBounds(grid) }),
      layer: detailRiverLayer,
      slot: "line",
    });
    for (const id of COARSE_RIVER_LAYERS) {
      const layer = map.getLayer(id);
      if (layer) map.setLayerZoomRange(id, layer.minzoom ?? 0, active ? DETAIL_RIVERS_MINZOOM : 24);
    }
  }, [map, world, urlOf, active, version, grid]);

  return null;
}
