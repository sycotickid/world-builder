import { readFileSync } from "node:fs";
import { createRequire } from "node:module";
import { expect, it } from "vitest";
import { rowOfMapLat } from "./flatMaps";
import { evenLineWidths, FORWARD_MATRICES, installStretch, INVERSE_MATRICES, LINE_WIDENING, type TransformInternals } from "./stretch";

type Vec4 = [number, number, number, number];
const apply = (m: ArrayLike<number>, v: Vec4) => [0, 1, 2, 3].map((r) => m[r]! * v[0] + m[4 + r]! * v[1] + m[8 + r]! * v[2] + m[12 + r]! * v[3]) as Vec4;

/** An affine stand-in for MapLibre's transform: screen = world · 2 − offset, with its exact inverse. */
class FakeTransform {
  width = 800;
  height = 500;
  zoom = 1;
  worldSize = 1024;
  center = { lat: 40 };
  _calcMatrices(): void {
    const forward = () => [2, 0, 0, 0, 0, 2, 0, 0, 0, 0, 1, 0, -30, -50, 0, 1];
    const inverse = () => [0.5, 0, 0, 0, 0, 0.5, 0, 0, 0, 0, 1, 0, 15, 25, 0, 1];
    const all = this as unknown as Record<string, number[]>;
    for (const key of FORWARD_MATRICES) all[key] = forward();
    for (const key of INVERSE_MATRICES) all[key] = inverse();
    all["_mercatorMatrix"] = forward().map((v, i) => (i < 12 ? v * 1024 : v));
    all["_cameraPosition"] = [0, 25, 9];
  }
}

it("scales rows about the center in every matrix, inverses included, once per calculation", () => {
  const tr = new FakeTransform();
  let factor = 1.25;
  installStretch(tr, () => factor);
  installStretch(tr, () => factor);
  tr._calcMatrices();
  tr._calcMatrices();
  const t = tr as unknown as TransformInternals;
  const y0 = rowOfMapLat(40) * 1024;
  for (const key of FORWARD_MATRICES) {
    expect(apply(t[key] as number[], [7, y0, 0, 1])[1]).toBeCloseTo(2 * y0 - 50);
    expect(apply(t[key] as number[], [7, y0 + 10, 0, 1])).toEqual([-16, expect.closeTo(2 * y0 - 50 + 25), 0, 1]);
  }
  expect(apply(t._mercatorMatrix as number[], [0, (y0 + 10) / 1024, 0, 1])[1]).toBeCloseTo(2 * y0 - 25);
  for (const key of INVERSE_MATRICES) {
    const back = apply(t[key] as number[], apply(t._viewProjMatrix as number[], [7, 123, 4, 1]));
    back.forEach((v, i) => expect(v).toBeCloseTo([7, 123, 4, 1][i]!));
  }
  factor = 1;
  tr._calcMatrices();
  expect(t._viewProjMatrix[5]).toBe(2);
});

const dist = readFileSync(createRequire(import.meta.url).resolve("maplibre-gl").replace(/[^/\\]+$/, "maplibre-gl.js"), "utf8");

it("finds the MapLibre internals it relies on in the installed version", () => {
  const at = dist.indexOf("this._mercatorMatrix=");
  const transform = dist.slice(dist.lastIndexOf("class ", at), at + 4000);
  expect(transform.match(/_calcMatrices\(\)\{/g)).toHaveLength(1);
  // The shared helper calls the method anew for every camera change, so a wrapped one is used.
  expect(transform).toContain("calcMatrices:()=>this._calcMatrices()");
  for (const setter of ["zoom", "center", "pitch", "bearing"]) {
    const name = setter[0]!.toUpperCase() + setter.slice(1);
    expect(transform).toContain(`set${name}(`);
    expect(transform).toContain(`this._helper.set${name}(`);
  }
  for (const key of ["_mercatorMatrix", "_cameraPosition", ...FORWARD_MATRICES, ...INVERSE_MATRICES]) expect(transform).toContain(`this.${key}=`);
  // Five line shaders: plain, dashed, patterned, gradient, dashed gradient.
  const shaders = dist.split(/["'`]/).filter((text) => text.search(LINE_WIDENING) >= 0);
  expect(shaders).toHaveLength(5);
  for (const shader of shaders) {
    const main = shader.indexOf("void main(");
    expect(shader.indexOf("uniform vec2 u_units_to_pixels;")).toBeGreaterThanOrEqual(0);
    expect(shader.indexOf("uniform vec2 u_units_to_pixels;")).toBeLessThan(main);
    expect(evenLineWidths(shader)).toContain("dist * vec2(1.0, rowUnstretch()) / u_ratio");
  }
  expect(dist).toContain("u_units_to_pixels:[1/");
  expect(dist).toMatch(/uniform mat4 u_projection_matrix;/);
  expect(dist).toContain("#define PROJECTION_MERCATOR");
  expect(dist).toContain("#define TERRAIN3D");
  expect(dist).toContain("setTransformConstrain(");
  // A new limit is applied at once (flatCamera.ts relies on it after turns).
  expect(dist).toMatch(/setConstrainOverride\(\w\)\{[^}]*this\.constrainInternal\(\)/);
});

it("evens out line widths in line shaders only", () => {
  const line = "uniform float u_ratio;\nvoid main() {gl_Position=projectTile(pos+dist/u_ratio*adjustedThickness);}";
  const out = evenLineWidths(line);
  expect(out).toContain("dist * vec2(1.0, rowUnstretch()) / u_ratio*adjustedThickness");
  expect(out.indexOf("float rowUnstretch()")).toBeLessThan(out.indexOf("void main("));
  const fill = "void main() {gl_Position=projectTile(a_pos);}";
  expect(evenLineWidths(fill)).toBe(fill);
});
