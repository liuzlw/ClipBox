import { afterEach, describe, expect, it, vi } from "vitest";
import { createElement } from "react";
import { renderToStaticMarkup } from "react-dom/server";
import type { UseItemsParams } from "./useItems";
import { usePanelItems } from "./usePanelItems";

const responses = vi.hoisted(() => ({ staleFavorites: false }));
afterEach(() => { responses.staleFavorites = false; });

vi.mock("./useItems", () => ({
  useItems: ({ query = "", pinnedOnly, excludePinned, pageSize }: UseItemsParams) => {
    const items = [
      ...Array.from({ length: 100 }, (_, id) => ({ id, pinned: true, preview: "收藏" })),
      { id: 100, pinned: false, preview: "报告" },
    ].filter((i) => (!pinnedOnly || i.pinned) && (!excludePinned || !i.pinned)
      && i.preview.includes(query)).slice(0, pageSize);
    const appliedQuery = pinnedOnly && responses.staleFavorites ? "" : query;
    return { items, appliedQuery, loading: false, error: null };
  },
}));

function visibleIds(query: string) {
  function Probe() {
    return usePanelItems(query).visible.map((item) => item.id).join(",");
  }
  return renderToStaticMarkup(createElement(Probe));
}

describe("panel selection candidates", () => {
  it("keeps unrelated favorites out of search results", () => {
    expect(visibleIds("报告")).toBe("100");
    expect(visibleIds("无匹配")).toBe("");
  });
  it("blocks selection until the favorites response matches the input", () => {
    responses.staleFavorites = true;
    expect(visibleIds("报告")).toBe("");
  });
  it("keeps the latest record navigable with 100 favorites", () => {
    expect(visibleIds("").split(",")).toContain("100");
  });
});
