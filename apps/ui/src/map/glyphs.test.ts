import { describe, expect, it } from "vitest";
import { glyphsBase } from "./glyphs";

describe("glyph URLs", () => {
  it("desktop: root base", () => {
    expect(glyphsBase("/", "http://tauri.localhost/index.html")).toBe("http://tauri.localhost/glyphs/");
  });
  it("web: relative base works from a sub-path", () => {
    expect(glyphsBase("./", "https://host.example/terracana/index.html")).toBe("https://host.example/terracana/glyphs/");
    expect(glyphsBase("./", "https://host.example/terracana/")).toBe("https://host.example/terracana/glyphs/");
  });
});
