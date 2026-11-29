import { describe, expect, it } from "vitest";
import { clampMenuPosition } from "./menu";

describe("clampMenuPosition", () => {
  it("keeps a menu that already fits inside the viewport", () => {
    expect(clampMenuPosition(10, 10, 100, 50, 800, 600)).toEqual({
      left: 10,
      top: 10,
    });
  });

  it("clamps against the right edge", () => {
    expect(clampMenuPosition(760, 10, 100, 50, 800, 600)).toEqual({
      left: 696,
      top: 10,
    });
  });

  it("clamps a negative x to the padding", () => {
    expect(clampMenuPosition(-20, 10, 100, 50, 800, 600)).toEqual({
      left: 4,
      top: 10,
    });
  });

  it("flips above when the menu would overflow the bottom", () => {
    expect(clampMenuPosition(10, 580, 100, 50, 800, 600)).toEqual({
      left: 10,
      top: 526,
    });
  });

  it("keeps the padding inside a tiny viewport", () => {
    expect(clampMenuPosition(10, 10, 100, 50, 20, 20)).toEqual({
      left: 4,
      top: 4,
    });
  });
});
