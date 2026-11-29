import { describe, expect, it } from "vitest";
import { formatBytes, friendlySource, kindLabel, relativeTime } from "./format";

describe("relativeTime", () => {
  const now = 1_800_000_000_000;
  it("shows 刚刚 within one minute", () => {
    expect(relativeTime(now - 30_000, now)).toBe("刚刚");
  });
  it("shows minutes and hours", () => {
    expect(relativeTime(now - 5 * 60_000, now)).toBe("5 分钟前");
    expect(relativeTime(now - 3 * 3_600_000, now)).toBe("3 小时前");
  });
  it("shows days and date", () => {
    expect(relativeTime(now - 2 * 86_400_000, now)).toBe("2 天前");
    expect(relativeTime(now - 30 * 86_400_000, now)).toMatch(/月/);
  });
});

describe("formatBytes", () => {
  it("formats sizes", () => {
    expect(formatBytes(0)).toBe("0 B");
    expect(formatBytes(1024)).toBe("1.0 KB");
    expect(formatBytes(10 * 1024 * 1024)).toBe("10.0 MB");
  });
});

describe("labels", () => {
  it("maps source names", () => {
    expect(friendlySource("chrome.exe")).toBe("Chrome");
    expect(friendlySource(null)).toBe("未知来源");
    expect(kindLabel("text")).toBe("文本");
    expect(kindLabel("image")).toBe("图片");
  });
});
