import { useCallback, useEffect, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { api } from "../lib/ipc";
import type { SettingsView } from "../lib/types";

export function useSettings() {
  const [settings, setSettings] = useState<SettingsView | null>(null);
  const [error, setError] = useState<string | null>(null);

  const reload = useCallback(async () => {
    try {
      setSettings(await api.getSettings());
      setError(null);
    } catch (reason) {
      setError(String(reason));
    }
  }, []);

  useEffect(() => {
    void reload();
    const unSettings = listen<SettingsView>("settings://changed", (event) => {
      setSettings(event.payload);
      setError(null);
    }).catch(() => null);
    const unPaused = listen<{ paused: boolean }>("recording://paused", (event) =>
      setSettings((current) =>
        current ? { ...current, paused: event.payload.paused } : current,
      ),
    ).catch(() => null);
    return () => {
      void unSettings.then((off) => off?.());
      void unPaused.then((off) => off?.());
    };
  }, [reload]);

  return { settings, error, reload };
}
