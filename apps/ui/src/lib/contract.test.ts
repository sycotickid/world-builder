import { describe, expect, it, vi } from "vitest";
import { TestEngine } from "../test/fakeEngine";
import { shapeProblems, withContractChecks } from "./contract";

describe("engine contract checks", () => {
  it("reports missing and mistyped fields", () => {
    expect(shapeProblems({ id: "w", cells: "3" }, { id: "string", cells: "number", stages: "array" })).toEqual(["cells: expected number, got string", "stages: expected array, got undefined"]);
    expect(shapeProblems(null, { id: "string" })).toEqual(["expected an object, got null"]);
  });
  it("warns once per method and problem, and passes results through", async () => {
    const e = new TestEngine();
    e.worldSummary = async (id) => ({ id }) as never;
    const warn = vi.spyOn(console, "warn").mockImplementation(() => undefined);
    const checked = withContractChecks(e);
    expect(await checked.worldSummary("x")).toEqual({ id: "x" });
    await checked.worldSummary("y");
    expect(warn.mock.calls.length).toBe(6); // cells, radiusKm, oceanFraction, min/maxElevation, stages
    warn.mockRestore();
  });
});
