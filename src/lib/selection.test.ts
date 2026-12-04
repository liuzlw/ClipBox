import { describe, expect, it } from "vitest";
import { toggleOrdered } from "./selection";

describe("toggleOrdered", () => {
  it("appends newly checked ids in check order", () => {
    expect(toggleOrdered([], 3, true)).toEqual([3]);
    expect(toggleOrdered([3], 1, true)).toEqual([3, 1]);
  });
  it("removes unchecked ids and keeps the rest in order", () => {
    expect(toggleOrdered([3, 1, 2], 1, false)).toEqual([3, 2]);
  });
  it("does not duplicate an already checked id", () => {
    expect(toggleOrdered([3, 1], 1, true)).toEqual([3, 1]);
  });
  it("moves an unchecked then re-checked id to the end", () => {
    const once = toggleOrdered([3, 1], 1, false);
    expect(toggleOrdered(once, 1, true)).toEqual([3, 1]);
  });
  it("unchecking an id that is not checked leaves order unchanged", () => {
    expect(toggleOrdered([3, 2], 9, false)).toEqual([3, 2]);
  });
});
