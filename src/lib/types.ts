export type ItemKind = "text" | "image";
export type Category = "all" | "text" | "image" | "pinned";
export type Theme = "system" | "light" | "dark";

export interface ItemPreview {
  id: number;
  kind: ItemKind;
  preview: string;
  thumbPath: string | null;
  sourceApp: string | null;
  sourceTitle: string | null;
  width: number | null;
  height: number | null;
  sizeBytes: number | null;
  pinned: boolean;
  topped: boolean;
  createdAt: number;
  updatedAt: number;
}

export interface ItemDetail extends ItemPreview {
  content: string | null;
  imagePath: string | null;
}

export interface ItemPage {
  items: ItemPreview[];
  total: number;
}

export interface Settings {
  hotkey: string;
  panelPosition: "smart" | "mouse" | "center";
  autoPaste: boolean;
  maxItems: number;
  maxDays: number;
  maxImageMb: number;
  autostart: boolean;
  theme: Theme;
  blacklist: string[];
}

export interface SettingsView extends Settings {
  paused: boolean;
  hotkeyConflict: string | null;
}

export interface SourceCount {
  source: string;
  count: number;
}

export interface Stats {
  total: number;
  textCount: number;
  imageCount: number;
  pinnedCount: number;
  diskBytes: number;
}

export interface PasteResult {
  pasted: boolean;
  reason: string | null;
}
