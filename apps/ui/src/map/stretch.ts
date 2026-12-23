/**
 * Lets MapLibre draw map rows taller or shorter than columns are wide, which it has no setting for.
 *
 * MapLibre derives everything it draws, picks and loads from the matrices of its camera transform.
 * Scaling the map's rows about the center in all of them stretches the map consistently, without new
 * tiles. Labels are laid out on the screen and keep their shape; lines are widened in map space, so
 * their shader is told to take the stretch out again. Both use MapLibre internals, which
 * stretch.test.ts checks against the installed version.
 */
import type { Map as MlMap } from "maplibre-gl";
import { rowOfMapLat, type Size } from "./flatMaps";

type Matrix = { [index: number]: number };

/** Members of MapLibre's `MercatorTransform` used here. */
export interface TransformInternals extends Size {
  zoom: number;
  worldSize: number;
  center: { lat: number };
  _calcMatrices(): void;
  _mercatorMatrix: Matrix;
  _viewProjMatrix: Matrix;
  _alignedProjMatrix: Matrix;
  _fogMatrix: Matrix;
  _pixelMatrix: Matrix;
  _pixelMatrix3D: Matrix;
  _invViewProjMatrix: Matrix;
  _pixelMatrixInverse: Matrix;
  _cameraPosition: Matrix;
}

export const FORWARD_MATRICES = ["_viewProjMatrix", "_alignedProjMatrix", "_fogMatrix", "_pixelMatrix", "_pixelMatrix3D"] as const;
export const INVERSE_MATRICES = ["_invViewProjMatrix", "_pixelMatrixInverse"] as const;

/** `m` · (rows scaled by `s` about `y0`), column-major. */
function stretchInput(m: Matrix, s: number, y0: number): void {
  for (let i = 0; i < 4; i++) {
    m[12 + i]! += y0 * (1 - s) * m[4 + i]!;
    m[4 + i]! *= s;
  }
}

/** (rows scaled by `s` about `y0`)⁻¹ · `m`, column-major. */
function unstretchOutput(m: Matrix, s: number, y0: number): void {
  for (let c = 0; c < 16; c += 4) m[c + 1] = (m[c + 1]! - y0 * (1 - s) * m[c + 3]!) / s;
}

export function stretchTransform(tr: TransformInternals, s: number): void {
  const row = rowOfMapLat(tr.center.lat);
  const y0 = row * tr.worldSize;
  stretchInput(tr._mercatorMatrix, s, row);
  for (const key of FORWARD_MATRICES) stretchInput(tr[key], s, y0);
  for (const key of INVERSE_MATRICES) unstretchOutput(tr[key], s, y0);
  tr._cameraPosition[1] = (tr._cameraPosition[1]! - y0 * (1 - s)) / s;
}

const patched = new WeakSet<object>();

/**
 * Makes every transform of the same class as `transform` (MapLibre clones them freely) apply
 * `stretch(size, zoom)`, where 1 leaves it alone. Safe to call again.
 */
export function installStretch(transform: object, stretch: (size: Size, zoom: number) => number): void {
  const proto = Object.getPrototypeOf(transform) as TransformInternals;
  if (patched.has(proto)) return;
  patched.add(proto);
  const calculate = proto._calcMatrices;
  proto._calcMatrices = function (this: TransformInternals) {
    calculate.call(this);
    if (!this.width || !this.height) return;
    const s = stretch(this, this.zoom);
    if (s !== 1) stretchTransform(this, s);
  };
}

/**
 * How much narrower a pixel along the map's columns is than one along its rows, read off the
 * matrix (the camera sits 1.5 window heights, or 3 · u_units_to_pixels.y, from the map).
 */
const ROW_UNSTRETCH = `
float rowUnstretch() {
#if defined(PROJECTION_MERCATOR) && !defined(TERRAIN3D)
    float camera = 3.0 * abs(u_units_to_pixels.y);
    vec3 column = vec3(u_projection_matrix[0].xy * u_units_to_pixels, u_projection_matrix[0].w * camera);
    vec3 row = vec3(u_projection_matrix[1].xy * u_units_to_pixels, u_projection_matrix[1].w * camera);
    return length(column) / length(row);
#else
    return 1.0;
#endif
}
`;

/** The line widening in MapLibre's line vertex shaders. */
export const LINE_WIDENING = /\bdist\s*\/\s*u_ratio\b/g;

export function evenLineWidths(source: string): string {
  const body = source.lastIndexOf("void main(");
  if (body < 0 || source.search(LINE_WIDENING) < body) return source;
  return source.slice(0, body) + ROW_UNSTRETCH + source.slice(body).replace(LINE_WIDENING, "dist * vec2(1.0, rowUnstretch()) / u_ratio");
}

/** Keeps line widths even under a stretch. Call before the map compiles its shaders. */
export function installEvenLineWidths(map: MlMap): void {
  const { gl } = map.painter.context;
  const compile = gl.shaderSource.bind(gl);
  gl.shaderSource = (shader, source) => compile(shader, evenLineWidths(source));
}
