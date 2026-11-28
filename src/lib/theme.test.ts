import { describe, expect, it } from "vitest";
import { resolveTheme } from "./theme";

describe("resolveTheme", () => {
  it("resolves system to dark when the OS prefers dark", () => {
    expect(resolveTheme("system", true)).toBe("dark");
  });
  it("resolves system to light when the OS prefers light", () => {
    expect(resolveTheme("system", false)).toBe("light");
  });
  it("keeps an explicit light theme", () => {
    expect(resolveTheme("light", true)).toBe("light");
  });
  it("keeps an explicit dark theme", () => {
    expect(resolveTheme("dark", false)).toBe("dark");
  });
});
