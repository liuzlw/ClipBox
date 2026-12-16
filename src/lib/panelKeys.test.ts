import { describe, expect, it } from "vitest";
import { isPanelDeleteKey } from "./panelKeys";

describe("isPanelDeleteKey", () => {
  it("ignores keys other than Delete and Backspace", () => {
    expect(isPanelDeleteKey("Enter", false, false)).toBe(false);
    expect(isPanelDeleteKey("d", false, true)).toBe(false);
  });

  it("deletes with Delete or Backspace when not typing", () => {
    expect(isPanelDeleteKey("Delete", false, false)).toBe(true);
    expect(isPanelDeleteKey("Backspace", false, false)).toBe(true);
    expect(isPanelDeleteKey("Backspace", false, true)).toBe(true);
  });

  it("lets Delete and Backspace edit a non-empty query", () => {
    expect(isPanelDeleteKey("Delete", true, true)).toBe(false);
    expect(isPanelDeleteKey("Backspace", true, true)).toBe(false);
  });

  it("keeps the Delete shortcut when the search box is empty", () => {
    expect(isPanelDeleteKey("Delete", true, false)).toBe(true);
    expect(isPanelDeleteKey("Backspace", true, false)).toBe(false);
  });
});
