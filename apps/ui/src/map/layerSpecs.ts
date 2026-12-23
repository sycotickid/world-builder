import type { AddLayerObject, ExpressionSpecification } from "maplibre-gl";
import type { VectorToggle } from "../store/types";
import type { Fonts } from "./glyphs";
import type { Slot } from "./slots";

export interface SlottedLayer {
  layer: AddLayerObject;
  slot: Slot;
  /** Needs glyphs; skipped when fonts are missing. */
  text?: boolean;
}


/** Map zoom from which river lines come from the detail river tiles (detail relief on): 512-px
 * vector tiles of zoom 5 match the 256-px z6 rasters, the first with detail relief. */
export const DETAIL_RIVERS_MINZOOM = 5;
/** Coarse river GeoJSON layers (hidden from `DETAIL_RIVERS_MINZOOM` when detail rivers draw). */
export const COARSE_RIVER_LAYERS = ["v-rivers", "v-rivers-3", "v-rivers-2", "v-rivers-1"] as const;

/**
 * Line layer for the detail river vector tiles (`EngineAPI.vectorTileUrl(.., "rivers")`): same
 * colour and order-graded width as the coarse network so the zoom hand-over is seamless.
 */
export function detailRiverLayer(source: string, id: string): AddLayerObject {
  const order: ExpressionSpecification = ["to-number", ["get", "order"], 1];
  return {
    id,
    type: "line",
    source,
    "source-layer": "rivers",
    minzoom: DETAIL_RIVERS_MINZOOM,
    layout: { "line-cap": "round", "line-join": "round" },
    paint: {
      "line-color": "#4aa3ff",
      "line-width": [
        "interpolate",
        ["linear"],
        ["zoom"],
        5,
        ["interpolate", ["linear"], order, 1, 0.5, 3, 1.4, 6, 3.4],
        11,
        ["interpolate", ["linear"], order, 1, 1.2, 3, 2.4, 6, 5],
      ] as ExpressionSpecification,
      "line-opacity": 0.9,
    },
  };
}

/** Layers per vector toggle. Source id is `v-<toggle>`. */
export function vectorLayers(id: VectorToggle, fonts: Fonts | null): SlottedLayer[] {
  const source = `v-${id}`;
  const f = fonts ?? { regular: "", bold: "", italic: "" };
  switch (id) {
    case "coastline":
      return [{ slot: "line", layer: { id: "v-coastline", type: "line", source, paint: { "line-color": "#e8f1ff", "line-width": 1, "line-opacity": 0.85 } } }];
    case "contours":
      return [
        {
          slot: "line",
          layer: {
            id: "v-contours",
            type: "line",
            source,
            paint: {
              "line-color": ["case", ["<", ["to-number", ["get", "elevation"], 0], 0], "#7fb2e0", "#3b2f22"],
              "line-width": ["case", ["to-boolean", ["get", "index"]], 1.1, 0.5],
              "line-opacity": 0.65,
            },
          },
        },
      ];
    case "rivers": {
      // Zoom-graded network: trunk rivers always, tributaries only as you zoom in.
      const order: ExpressionSpecification = ["to-number", ["get", "order"], 1];
      const bands: [string, number, ExpressionSpecification][] = [
        ["v-rivers", 0, [">=", order, 4]],
        ["v-rivers-3", 2.4, ["==", order, 3]],
        ["v-rivers-2", 3.8, ["==", order, 2]],
        ["v-rivers-1", 5.2, ["<=", order, 1]],
      ];
      return bands.map(([id, minzoom, filter]) => ({
        slot: "line" as const,
        layer: {
          id,
          type: "line" as const,
          source,
          minzoom,
          filter,
          layout: { "line-cap": "round" as const, "line-join": "round" as const },
          paint: {
            "line-color": "#4aa3ff",
            "line-width": ["interpolate", ["linear"], order, 1, 0.5, 3, 1.4, 6, 3.4] as ExpressionSpecification,
            "line-opacity": 0.9,
          },
        },
      }));
    }
    case "lakes":
      return [
        {
          slot: "fill",
          layer: {
            id: "v-lakes",
            type: "fill",
            source,
            paint: { "fill-color": ["case", ["to-boolean", ["get", "salt"]], "#8fc6c9", "#3d8fd6"], "fill-outline-color": "#cde6ff", "fill-opacity": 0.85 },
          },
        },
      ];
    case "plates":
      return [
        {
          slot: "line",
          layer: {
            id: "v-plates",
            type: "line",
            source,
            paint: {
              "line-color": ["match", ["coalesce", ["get", "type"], ["get", "kind"], ""], "convergent", "#ff5d5d", "divergent", "#46d7ff", "transform", "#ffd24a", "#ff9f43"],
              "line-width": 1.6,
            },
          },
        },
      ];
    case "jets":
      return [
        {
          slot: "line",
          layer: { id: "v-jets", type: "line", source, paint: { "line-color": "#d79bff", "line-width": 2.2, "line-dasharray": [3, 2], "line-opacity": 0.85 } },
        },
      ];
    case "routes":
      return [
        {
          slot: "line",
          layer: { id: "v-routes", type: "line", source, paint: { "line-color": "#d9a066", "line-width": 1.2, "line-dasharray": [2, 1.5] } },
        },
      ];
    case "migrations":
      return [
        {
          slot: "line",
          layer: { id: "v-migrations", type: "line", source, paint: { "line-color": "#ff7b54", "line-width": 1.8, "line-dasharray": [1, 1.5], "line-opacity": 0.9 } },
        },
      ];
    case "regions":
      return [
        { slot: "fill", layer: { id: "v-regions-fill", type: "fill", source, paint: { "fill-color": "#f3c969", "fill-opacity": 0.12 } } },
        { slot: "line", layer: { id: "v-regions-line", type: "line", source, paint: { "line-color": "#f3c969", "line-width": 1.2, "line-opacity": 0.8 } } },
        {
          slot: "symbol",
          text: true,
          layer: {
            id: "v-regions-label",
            type: "symbol",
            source,
            layout: { "text-field": ["get", "name"], "text-font": [f.italic], "text-size": 12, "text-transform": "uppercase", "text-letter-spacing": 0.15 },
            paint: { "text-color": "#f3c969", "text-halo-color": "rgba(0,0,0,0.7)", "text-halo-width": 1.2 },
          },
        },
      ];
    case "graticule":
      return [
        {
          slot: "line",
          layer: {
            id: "v-graticule",
            type: "line",
            source,
            paint: {
              "line-color": "#ffffff",
              "line-opacity": ["case", ["==", ["get", "kind"], "equator"], 0.45, 0.18],
              "line-width": ["case", ["==", ["get", "kind"], "equator"], 1, 0.6],
            },
          },
        },
      ];
    case "settlements":
      return [
        {
          slot: "symbol",
          layer: {
            id: "v-settlements",
            type: "circle",
            source,
            // Cities at any zoom, towns from z3, villages and ruins from z4.5.
            filter: [
              "any",
              ["<=", ["to-number", ["get", "tier"], 4], 1],
              ["all", ["<=", ["to-number", ["get", "tier"], 4], 2], [">=", ["zoom"], 3]],
              [">=", ["zoom"], 4.5],
            ],
            paint: {
              // A zoom expression must be the top-level interpolate/step of a paint
              // property (MapLibre rejects ["*", …, ["interpolate", …, ["zoom"], …]]).
              "circle-radius": [
                "interpolate",
                ["linear"],
                ["zoom"],
                1,
                ["*", 0.6, ["match", ["to-number", ["get", "tier"], 4], 1, 6, 2, 4.5, 3, 3.2, 2.2]],
                4,
                ["match", ["to-number", ["get", "tier"], 4], 1, 6, 2, 4.5, 3, 3.2, 2.2],
              ],
              "circle-color": ["match", ["to-number", ["get", "tier"], 4], 1, "#ffffff", 2, "#ffe8b0", "#ffd27a"],
              "circle-stroke-color": "#1b1b1b",
              "circle-stroke-width": 1,
            },
          },
        },
        {
          slot: "symbol",
          text: true,
          layer: {
            id: "v-settlements-label",
            type: "symbol",
            source,
            minzoom: 1.5,
            filter: [
              "any",
              ["<=", ["to-number", ["get", "tier"], 4], 1],
              ["all", ["<=", ["to-number", ["get", "tier"], 4], 2], [">=", ["zoom"], 3.5]],
              ["all", ["<=", ["to-number", ["get", "tier"], 4], 3], [">=", ["zoom"], 5]],
            ],
            layout: {
              "text-field": ["get", "name"],
              "text-font": [f.regular],
              "text-size": ["match", ["to-number", ["get", "tier"], 4], 1, 13, 2, 11.5, 10],
              "text-offset": [0, 0.9],
              "text-anchor": "top",
              "text-optional": true,
            },
            paint: { "text-color": "#fff6e0", "text-halo-color": "rgba(0,0,0,0.75)", "text-halo-width": 1.2 },
          },
        },
      ];
    case "labels":
      return [
        {
          slot: "symbol",
          text: true,
          layer: {
            id: "v-labels",
            type: "symbol",
            source,
            // Landform labels by notability tier (1 = most notable): a world can name up
            // to 150, so the smaller ones appear only as the map zooms in.
            filter: [
              "any",
              ["!=", ["get", "kind"], "landform"],
              ["<=", ["to-number", ["get", "tier"], 1], 1],
              ["all", ["<=", ["to-number", ["get", "tier"], 1], 2], [">=", ["zoom"], 2.5]],
              ["all", ["<=", ["to-number", ["get", "tier"], 1], 3], [">=", ["zoom"], 3.5]],
              [">=", ["zoom"], 4.5],
            ],
            layout: {
              "text-field": ["get", "text"],
              "text-font": [
                "match",
                ["get", "kind"],
                "continent",
                ["literal", [f.bold]],
                ["ocean", "sea", "river", "lake", "bay", "strait", "landform"],
                ["literal", [f.italic]],
                ["literal", [f.regular]],
              ],
              // continent > ocean > range > river > city
              "text-size": ["match", ["get", "kind"], "continent", 20, "ocean", 16, "sea", 14, "range", 13, "desert", 12, "island", 12, "region", 12, "river", 11, "lake", 11, "city", 11, "landform", 10, 11],
              "text-transform": ["match", ["get", "kind"], ["continent", "ocean", "range"], "uppercase", "none"],
              "text-letter-spacing": ["match", ["get", "kind"], "continent", 0.3, "ocean", 0.25, "range", 0.2, 0.02],
              "text-max-width": 9,
              "symbol-sort-key": [
                "match",
                ["get", "kind"],
                "continent", 0, "ocean", 1, "sea", 2, "range", 3, "river", 4, "city", 5,
                "landform", ["+", 6, ["*", 0.1, ["to-number", ["get", "tier"], 1]]],
                6,
              ],
              "text-optional": true,
            },
            paint: {
              "text-color": [
                "match",
                ["get", "kind"],
                ["ocean", "sea", "bay", "strait"],
                "#bfe0ff",
                ["river", "lake"],
                "#9fd0ff",
                "range",
                "#f0d9b5",
                "landform",
                "#ffe3a3",
                "#ffffff",
              ],
              "text-halo-color": "rgba(0,0,0,0.7)",
              "text-halo-width": 1.3,
            },
          },
        },
        {
          slot: "symbol",
          layer: {
            id: "v-labels-selected",
            type: "circle",
            source,
            filter: ["==", ["get", "key"], "__none__"],
            paint: { "circle-radius": 9, "circle-color": "rgba(0,0,0,0)", "circle-stroke-color": "#ffd166", "circle-stroke-width": 2 },
          },
        },
      ];
  }
}

/** Annotation + draft + setup + inspector layers (sources: ann, draft, setup, inspect-pt, terminator). */
export function overlayLayers(fonts: Fonts | null): SlottedLayer[] {
  const regular = fonts?.regular ?? "";
  const color: ExpressionSpecification = ["coalesce", ["get", "color"], "#ffd166"];
  const lineDash: ExpressionSpecification = ["match", ["get", "style"], "dashed", ["literal", [3, 2]], "dotted", ["literal", [0.6, 1.6]], ["literal", [1, 0]]];
  return [
    // Without antialiasing, whose outline would also draw the polygon's sides as a line along 180°.
    { slot: "fill", layer: { id: "terminator", type: "fill", source: "terminator", paint: { "fill-antialias": false, "fill-color": "#000010", "fill-opacity": 0.38 } } },
    {
      slot: "fill",
      layer: { id: "ann-fill", type: "fill", source: "ann", filter: ["==", ["geometry-type"], "Polygon"], paint: { "fill-color": color, "fill-opacity": 0.18 } },
    },
    {
      slot: "line",
      layer: {
        id: "ann-line",
        type: "line",
        source: "ann",
        filter: ["in", ["geometry-type"], ["literal", ["LineString", "Polygon"]]],
        layout: { "line-join": "round", "line-cap": "round" },
        paint: {
          "line-color": color,
          "line-width": ["case", ["to-boolean", ["get", "selected"]], 3.5, ["coalesce", ["get", "size"], 2]],
          "line-dasharray": lineDash,
        },
      },
    },
    {
      slot: "line",
      layer: {
        id: "draft-line",
        type: "line",
        source: "draft",
        filter: ["in", ["geometry-type"], ["literal", ["LineString", "Polygon"]]],
        paint: { "line-color": "#ffffff", "line-width": 2, "line-dasharray": [2, 1.5] },
      },
    },
    { slot: "fill", layer: { id: "draft-fill", type: "fill", source: "draft", filter: ["==", ["geometry-type"], "Polygon"], paint: { "fill-color": "#ffffff", "fill-opacity": 0.1 } } },
    {
      slot: "symbol",
      layer: {
        id: "draft-pts",
        type: "circle",
        source: "draft",
        filter: ["==", ["geometry-type"], "Point"],
        paint: { "circle-radius": 4, "circle-color": "#ffffff", "circle-stroke-color": "#000", "circle-stroke-width": 1 },
      },
    },
    {
      slot: "line",
      layer: {
        id: "setup-arrow",
        type: "line",
        source: "setup",
        filter: ["==", ["get", "kind"], "arrow"],
        layout: { "line-cap": "round", "line-join": "round" },
        paint: { "line-color": ["case", ["to-boolean", ["get", "selected"]], "#ffd166", "#ffffff"], "line-width": 2.4 },
      },
    },
    {
      slot: "symbol",
      layer: {
        id: "setup-seed",
        type: "circle",
        source: "setup",
        filter: ["==", ["get", "kind"], "seed"],
        paint: {
          "circle-radius": ["+", 6, ["*", 6, ["to-number", ["get", "size"], 1]]],
          "circle-color": "rgba(226,85,63,0.35)",
          "circle-stroke-color": ["case", ["to-boolean", ["get", "selected"]], "#ffd166", "#e2553f"],
          "circle-stroke-width": ["case", ["to-boolean", ["get", "selected"]], 3, 2],
        },
      },
    },
    {
      slot: "symbol",
      layer: {
        id: "setup-spawn",
        type: "circle",
        source: "setup",
        filter: ["==", ["get", "kind"], "spawn"],
        paint: { "circle-radius": 6, "circle-color": "#06d6a0", "circle-stroke-color": "#003d2e", "circle-stroke-width": 2 },
      },
    },
    {
      slot: "symbol",
      layer: {
        id: "ann-pin",
        type: "circle",
        source: "ann",
        filter: ["==", ["get", "annType"], "pin"],
        paint: {
          "circle-radius": ["+", 2, ["coalesce", ["get", "size"], 4]],
          "circle-color": color,
          "circle-stroke-color": ["case", ["to-boolean", ["get", "selected"]], "#ffffff", "#111111"],
          "circle-stroke-width": ["case", ["to-boolean", ["get", "selected"]], 3, 1.5],
        },
      },
    },
    {
      slot: "symbol",
      text: true,
      layer: {
        id: "ann-text",
        type: "symbol",
        source: "ann",
        filter: ["in", ["get", "annType"], ["literal", ["pin", "text", "polygon"]]],
        layout: {
          "text-field": ["get", "name"],
          "text-font": [regular],
          "text-size": ["case", ["==", ["get", "annType"], "text"], ["*", 3, ["coalesce", ["get", "size"], 4]], 12],
          "text-offset": ["case", ["==", ["get", "annType"], "pin"], ["literal", [0, 1.1]], ["literal", [0, 0]]],
          "text-anchor": ["case", ["==", ["get", "annType"], "pin"], "top", "center"],
          "text-allow-overlap": true,
        },
        paint: { "text-color": color, "text-halo-color": "rgba(0,0,0,0.8)", "text-halo-width": 1.4 },
      },
    },
    {
      // Without glyphs, text annotations still show up as small squares.
      slot: "symbol",
      layer: {
        id: "ann-text-fallback",
        type: "circle",
        source: "ann",
        filter: ["==", ["get", "annType"], "text"],
        paint: { "circle-radius": 3, "circle-color": color },
      },
    },
    {
      slot: "symbol",
      layer: {
        id: "inspect-pt",
        type: "circle",
        source: "inspect-pt",
        paint: { "circle-radius": 6, "circle-color": "rgba(0,0,0,0)", "circle-stroke-color": "#ffffff", "circle-stroke-width": 2.5 },
      },
    },
  ];
}
