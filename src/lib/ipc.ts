import { invoke } from "@tauri-apps/api/core";
import type {
  ItemDetail,
  ItemPage,
  PasteResult,
  Settings,
  SettingsView,
  SourceCount,
  Stats,
} from "./types";

export interface ListParams {
  query?: string;
  kind?: "text" | "image";
  source?: string;
  pinnedOnly?: boolean;
  excludePinned?: boolean;
  offset: number;
  limit: number;
}

function call<T>(command: string, args?: Record<string, unknown>): Promise<T> {
  return invoke<T>(command, args);
}

export const api = {
  listItems: (params: ListParams) => call<ItemPage>("list_items", { params }),
  getItem: (id: number) => call<ItemDetail | null>("get_item", { id }),
  togglePin: (id: number) => call<boolean>("toggle_pin", { id }),
  toggleTop: (id: number) => call<boolean>("toggle_top", { id }),
  deleteItem: (id: number) => call<void>("delete_item", { id }),
  clearAll: () => call<void>("clear_all"),
  copyItem: (id: number) => call<void>("copy_item", { id }),
  copyItems: (ids: number[]) => call<number>("copy_items", { ids }),
  pasteItem: (id: number, autoPaste: boolean) =>
    call<PasteResult>("paste_item", { params: { id, autoPaste } }),
  getSettings: () => call<SettingsView>("get_settings"),
  updateSettings: (patch: Partial<Settings>) =>
    call<SettingsView>("update_settings", { patch }),
  getSources: () => call<SourceCount[]>("get_sources"),
  getStats: () => call<Stats>("get_stats"),
  setPaused: (paused: boolean) => call<boolean>("set_paused", { paused }),
  showMainWindow: () => call<void>("show_main_window"),
  hidePanel: () => call<void>("hide_panel"),
  clearAllData: () => call<void>("clear_all_data"),
  openLogsDir: () => call<void>("open_logs_dir"),
};
