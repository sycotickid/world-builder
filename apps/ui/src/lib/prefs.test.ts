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
  it("keeps Mercator for settings saved when it was the only 2D map, and returns to it from the globe", () => {
    expect(parsePrefs(JSON.stringify({ projection: "mercator" }), defaults)).toMatchObject({ projection: "mercator", flatProjection: "mercator" });
    expect(parsePrefs(JSON.stringify({ projection: "globe" }), defaults).flatProjection).toBeUndefined();
    expect(parsePrefs(JSON.stringify({ projection: "globe", flatProjection: "mercator" }), defaults)).toMatchObject({ projection: "globe", flatProjection: "mercator" });
    expect(parsePrefs(JSON.stringify({ projection: "equirectangular", flatProjection: "cube" }), defaults)).toMatchObject({ projection: "equirectangular", flatProjection: "equirectangular" });
    expect(defaults.flatProjection).toBe("equirectangular");
  });
});
