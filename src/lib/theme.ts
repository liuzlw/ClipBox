import type { Theme } from "./types";

export function resolveTheme(theme: Theme, prefersDark: boolean): "light" | "dark" {
  return theme === "system" ? (prefersDark ? "dark" : "light") : theme;
}

export function applyTheme(theme: Theme) {
  document.documentElement.dataset.theme =
    resolveTheme(theme, window.matchMedia("(prefers-color-scheme: dark)").matches);
}
