import { describe, expect, it } from "vitest";
import { useStore } from "../store";
import { parsePrefs, pickPrefs } from "./prefs";

describe("prefs", () => {
  const defaults = useStore.getState();
  it("round-trips the persisted fields", () => {
    const p = pickPrefs({ ...defaults, timelineHeight: 300, projection: "mercator" }, 500);
    expect(parsePrefs(JSON.stringify(p), defaults)).toMatchObject({ timelineHeight: 300, projection: "mercator", chronicleWidth: 500 });
  });
  it("drops garbage, wrong types and unknown vector toggles", () => {
    expect(parsePrefs("{not json", defaults)).toEqual({});
    const p = parsePrefs(JSON.stringify({ timelineHeight: "tall", projection: "cube", vectors: { rivers: false, bogus: true }, hillshade: false }), defaults);
    expect(p.timelineHeight).toBeUndefined();
    expect(p.projection).toBeUndefined();
    expect(p.hillshade).toBe(false);
    expect(p.vectors?.rivers).toBe(false);
    expect(p.vectors?.coastline).toBe(defaults.vectors.coastline);
    expect(p.vectors && "bogus" in p.vectors).toBe(false);
  });
});
