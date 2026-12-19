import { describe, expect, it } from "vitest";
import { errorText, isCancelled } from "./errors";

describe("errors", () => {
  it("classifies only the engine's cancel error as a cancel", () => {
    expect(isCancelled("cancelled")).toBe(true);
    expect(isCancelled(new Error("cancelled"))).toBe(true);
    expect(isCancelled("Error: cancelled")).toBe(true);
    expect(isCancelled("cannot cancel job 3")).toBe(false);
    expect(isCancelled("cancellation flag unavailable")).toBe(false);
  });
  it("formats unknown errors", () => {
    expect(errorText({ a: 1 })).toBe('{"a":1}');
    expect(errorText("x")).toBe("x");
  });
});
