import maplibregl, { type Map as MlMap } from "maplibre-gl";
import { useEffect, useRef, useState } from "react";
import { useStore } from "../store";
import { GLYPHS_URL, type Fonts, probeFonts } from "./glyphs";
import { ChronicleSync } from "./chronicleSync";
import { setMapInstance } from "./instance";
import { attachInteractions } from "./interactions";
import { MAX_TILT } from "./flatCamera";
import { overlayLayers } from "./layerSpecs";
import { RegionSync } from "./regionSync";
import { ScaleBar } from "./scaleBar";
import { addLayerAt, ensureGeoJson, SLOT_LAYERS } from "./slots";
import { installEvenLineWidths } from "./stretch";
import { AnnotationSync, DetailSync, InspectSync, ProjectionSync, RasterSync, RiverDetailSync, SetupSync, SunSync, VectorSync, ViewSync } from "./sync";

const STYLE: maplibregl.StyleSpecification = {
  version: 8,
  projection: { type: "globe" },
  glyphs: GLYPHS_URL,
  sources: {},
  layers: [{ id: "space", type: "background", paint: { "background-color": "#05060a" } }, ...(SLOT_LAYERS as maplibregl.LayerSpecification[])],
  sky: { "atmosphere-blend": ["interpolate", ["linear"], ["zoom"], 0, 1, 5, 1, 7, 0] },
};

export function MapView() {
  const container = useRef<HTMLDivElement>(null);
  const [map, setMap] = useState<MlMap | null>(null);
  const [fonts, setFonts] = useState<Fonts | null>(null);
  const tool = useStore((s) => s.tool);
  const projection = useStore((s) => s.projection);

  useEffect(() => {
    if (!container.current) return;
    let disposed = false;
    let detach: (() => void) | null = null;
    const m = new maplibregl.Map({
      container: container.current,
      style: STYLE,
      center: [0, 20],
      zoom: 1.6,
      attributionControl: false,
      maxPitch: MAX_TILT,
    });
    installEvenLineWidths(m);
    m.addControl(new maplibregl.NavigationControl({ visualizePitch: true }), "top-right");
    m.addControl(new ScaleBar(() => useStore.getState().world?.radiusKm ?? 6371), "bottom-right");
    m.on("load", async () => {
      const f = await probeFonts();
      if (disposed) return;
      useStore.getState().setMap({ glyphsAvailable: f !== null });
      for (const id of ["ann", "draft", "setup", "inspect-pt", "terminator"]) ensureGeoJson(m, id);
      for (const { layer, slot, text } of overlayLayers(f)) if (!text || f) addLayerAt(m, layer, slot);
      detach = attachInteractions(m);
      setMapInstance(m);
      setFonts(f);
      setMap(m);
    });
    return () => {
      disposed = true;
      detach?.();
      setMapInstance(null);
      m.remove();
    };
  }, []);

  // Cursor and double-click zoom follow the active tool.
  useEffect(() => {
    if (!map) return;
    const placing = tool !== "inspect";
    map.getCanvas().style.cursor = placing ? "crosshair" : "";
    if (["line", "polygon", "measure-line", "measure-area"].includes(tool)) map.doubleClickZoom.disable();
    else map.doubleClickZoom.enable();
  }, [map, tool]);

  return (
    <div className={`map-area ${projection}`}>
      <div ref={container} className="map" />
      {map && (
        <>
          <ProjectionSync map={map} />
          <RasterSync map={map} />
          <DetailSync map={map} />
          <RegionSync map={map} />
          <VectorSync map={map} fonts={fonts} />
          <RiverDetailSync map={map} />
          <AnnotationSync map={map} />
          <SetupSync map={map} />
          <InspectSync map={map} />
          <SunSync map={map} />
          <ViewSync />
          <ChronicleSync map={map} fonts={fonts} />
        </>
      )}
    </div>
  );
}
