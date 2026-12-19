import { afterEach, describe, expect, it } from "vitest";
import { mapShortcutTarget } from "./interactions";

describe("map keyboard shortcuts (Delete/Backspace/Escape)", () => {
  const container = document.createElement("div");
  const canvas = document.createElement("canvas");
  container.appendChild(canvas);
  document.body.appendChild(container);
  const map = { getContainer: () => container };
  afterEach(() => document.querySelectorAll(".modal-backdrop, select, button, input").forEach((n) => n.remove()));

  it("act on the body and the map canvas", () => {
    expect(mapShortcutTarget(document.body, map)).toBe(true);
    expect(mapShortcutTarget(canvas, map)).toBe(true);
  });
  it("ignore form controls and buttons", () => {
    for (const tag of ["select", "button", "input"]) {
      const el = document.createElement(tag);
      document.body.appendChild(el);
      expect(mapShortcutTarget(el, map)).toBe(false);
    }
  });
  it("ignore everything while a modal is open", () => {
    const m = document.createElement("div");
    m.className = "modal-backdrop";
    document.body.appendChild(m);
    expect(mapShortcutTarget(document.body, map)).toBe(false);
  });
});
