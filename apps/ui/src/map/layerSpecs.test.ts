import { expect, it } from "vitest";
import { overlayLayers } from "./layerSpecs";

it("draws the night side without an outline, which would show as a line along 180°", () => {
  const night = overlayLayers(null).find(({ layer }) => layer.id === "terminator")!;
  expect(night.layer).toMatchObject({ type: "fill", paint: { "fill-antialias": false } });
});
