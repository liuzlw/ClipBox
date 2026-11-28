import { useEffect } from "react";
import type { Theme } from "../lib/types";
import { resolveTheme } from "../lib/theme";

export function useTheme(theme: Theme = "system") {
  useEffect(() => {
    const media = window.matchMedia("(prefers-color-scheme: dark)");
    const apply = () => {
      document.documentElement.dataset.theme = resolveTheme(theme, media.matches);
    };
    apply();
    media.addEventListener("change", apply);
    return () => media.removeEventListener("change", apply);
  }, [theme]);
}
