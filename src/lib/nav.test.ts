import { describe, expect, it } from "vitest";
import { clampIndex, moveIndex } from "./nav";

describe("moveIndex", () => {
  it("wraps around both ends", () => {
    expect(moveIndex(0, 3, -1)).toBe(2);
    expect(moveIndex(2, 3, 1)).toBe(0);
    expect(moveIndex(1, 3, 1)).toBe(2);
  });
  it("handles deltas beyond one wrap", () => {
    expect(moveIndex(0, 3, -4)).toBe(2);
  });
  it("handles empty lists", () => {
    expect(moveIndex(5, 0, 1)).toBe(0);
  });
});

describe("clampIndex", () => {
  it("keeps index inside bounds", () => {
    expect(clampIndex(9, 3)).toBe(2);
    expect(clampIndex(-2, 3)).toBe(0);
    expect(clampIndex(1, 0)).toBe(0);
  });
});
