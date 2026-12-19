import { describe, expect, it } from "vitest";
import { summary } from "../test/fakeEngine";
import { layerAvailable, resolveLayer } from "./layers";

describe("layers", () => {
  it("resolves monthly, stepped and plain families", () => {
    expect(resolveLayer("temperature", 0, 500)).toBe("temperature:annual");
    expect(resolveLayer("temperature", 3, 500)).toBe("temperature:2");
    expect(resolveLayer("steps", 0, 250)).toBe("steps:250");
    expect(resolveLayer("elevation", 5, 250)).toBe("elevation");
  });
  it("checks the stage and population tier", () => {
    const w = { ...summary("w", ["terrain", "population"]), populationDetail: "low" as const };
    expect(layerAvailable({ stage: null }, w)).toBe(true);
    expect(layerAvailable({ stage: "biomes" }, w)).toBe(false);
    expect(layerAvailable({ stage: "population", minDetail: "low" }, w)).toBe(true);
    expect(layerAvailable({ stage: "population", minDetail: "high" }, w)).toBe(false);
    // Hosts that omit the tier: assume available.
    expect(layerAvailable({ stage: "population", minDetail: "high" }, summary("w", ["population"]))).toBe(true);
    expect(layerAvailable({ stage: "biomes" }, null)).toBe(true);
  });
});
