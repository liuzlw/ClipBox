import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { Search, Star, Trash2 } from "lucide-react";
import { api } from "../../lib/ipc";
import { clampIndex, moveIndex } from "../../lib/nav";
import { friendlySource, relativeTime } from "../../lib/format";
import type { ItemPreview } from "../../lib/types";
import { useItems } from "../../hooks/useItems";
import { useSettings } from "../../hooks/useSettings";
import { useTheme } from "../../hooks/useTheme";
import { Thumb } from "../../components/Thumb";
import { Toast } from "../../components/Toast";

export function PanelWindow() {
  const { settings, error: settingsError } = useSettings();
  useTheme(settings?.theme ?? "system");

  const [query, setQuery] = useState("");
  const [selected, setSelected] = useState(0);
  const [toast, setToast] = useState<string | null>(null);
  const inputRef = useRef<HTMLInputElement>(null);
  const listRef = useRef<HTMLDivElement>(null);

  const favorites = useItems({ pinnedOnly: true, pageSize: 10 });
  const recent = useItems({ query, pageSize: 100 });

  const recentWithoutFavorites = useMemo(() => {
    const favoriteIds = new Set(favorites.items.map((item) => item.id));
    return recent.items.filter((item) => !favoriteIds.has(item.id));
  }, [favorites.items, recent.items]);

  const visible = useMemo(
    () => [...favorites.items, ...recentWithoutFavorites],
    [favorites.items, recentWithoutFavorites],
  );
  const selectedItem: ItemPreview | undefined = visible[selected];

  const showToast = useCallback((message: string) => {
    setToast(message);
    window.setTimeout(() => setToast(null), 2000);
  }, []);

  useEffect(() => {
    inputRef.current?.focus();
  }, []);

  useEffect(() => {
    const message = settingsError ?? favorites.error ?? recent.error;
    if (message) showToast(message);
  }, [settingsError, favorites.error, recent.error, showToast]);

  useEffect(() => {
    setSelected((current) => clampIndex(current, visible.length));
  }, [visible.length]);

  useEffect(() => {
    const unlisten = listen("panel://shown", () => {
      setQuery("");
      setSelected(0);
      window.setTimeout(() => inputRef.current?.focus(), 0);
    });
    return () => {
      void unlisten.then((off) => off());
    };
  }, []);

  useEffect(() => {
    const node = listRef.current?.querySelector<HTMLElement>(
      `[data-index="${selected}"]`,
    );
    node?.scrollIntoView({ block: "nearest" });
  }, [selected]);

  const useItem = useCallback(
    async (item: ItemPreview | undefined) => {
      if (!item) return;
      try {
        const result = await api.pasteItem(item.id, settings?.autoPaste ?? true);
        if (!result.pasted && result.reason) showToast(result.reason);
      } catch (error) {
        showToast(String(error));
      }
    },
    [settings?.autoPaste, showToast],
  );

  const copyItem = useCallback(
    async (item: ItemPreview | undefined) => {
      if (!item) return;
      try {
        await api.copyItem(item.id);
        await api.hidePanel();
      } catch (error) {
        showToast(String(error));
      }
    },
    [showToast],
  );

  const togglePin = useCallback(
    async (item: ItemPreview | undefined) => {
      if (!item) return;
      try {
        await api.togglePin(item.id);
        await Promise.all([favorites.reload(), recent.reload()]);
      } catch (error) {
        showToast(String(error));
      }
    },
    [favorites.reload, recent.reload, showToast],
  );

  const remove = useCallback(
    async (item: ItemPreview | undefined) => {
      if (!item) return;
      try {
        await api.deleteItem(item.id);
        await Promise.all([favorites.reload(), recent.reload()]);
      } catch (error) {
        showToast(String(error));
      }
    },
    [favorites.reload, recent.reload, showToast],
  );

  useEffect(() => {
    const onKey = (event: KeyboardEvent) => {
      const target = event.target as HTMLElement;
      const typing =
        target instanceof HTMLInputElement || target instanceof HTMLTextAreaElement;
      if (typing && (event.key === "Delete" || event.key === "Backspace")) {
        return;
      }

      if (event.key === "ArrowDown") {
        event.preventDefault();
        setSelected((current) => moveIndex(current, visible.length, 1));
      } else if (event.key === "ArrowUp") {
        event.preventDefault();
        setSelected((current) => moveIndex(current, visible.length, -1));
      } else if (event.key === "Enter") {
        event.preventDefault();
        if (event.ctrlKey || event.metaKey) {
          void copyItem(selectedItem);
        } else {
          void useItem(selectedItem);
        }
      } else if (event.key === "Escape") {
        event.preventDefault();
        void api.hidePanel();
      } else if (event.key === "Delete") {
        event.preventDefault();
        void remove(selectedItem);
      } else if ((event.ctrlKey || event.metaKey) && event.key.toLowerCase() === "d") {
        event.preventDefault();
        void togglePin(selectedItem);
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [visible.length, selectedItem, useItem, copyItem, togglePin, remove]);

  return (
    <div className="relative flex h-full flex-col overflow-hidden bg-[var(--panel)] text-[var(--text)]">
      <div className="flex items-center gap-2 border-b border-[var(--border)] px-4 py-3">
        <Search size={16} className="shrink-0 text-[var(--muted)]" />
        <input
          ref={inputRef}
          value={query}
          onChange={(event) => setQuery(event.target.value)}
          placeholder="搜索剪贴板历史…"
          className="w-full bg-transparent text-sm outline-none placeholder:text-[var(--muted)]"
        />
        <span className="shrink-0 rounded border border-[var(--border)] px-1.5 py-0.5 text-[10px] text-[var(--muted)]">
          Ctrl+Shift+V
        </span>
      </div>

      <div className="min-h-0 flex-1 overflow-y-auto">
        {favorites.items.length > 0 && (
          <div className="px-4 pt-3">
            <div className="mb-2 text-[11px] font-medium text-[var(--muted)]">收藏</div>
            <div className="flex gap-2 overflow-x-auto pb-1">
              {favorites.items.map((item, index) => (
                <button
                  key={item.id}
                  data-index={index}
                  onClick={() => setSelected(index)}
                  onDoubleClick={() => void useItem(item)}
                  className={`flex w-44 shrink-0 flex-col gap-1 rounded-lg border p-2 text-left ${
                    selected === index
                      ? "border-[var(--accent)] bg-[var(--accent-soft)]"
                      : "border-[var(--border)] hover:bg-[var(--hover)]"
                  }`}
                >
                  <Thumb item={item} className="h-16 w-full" />
                  <span className="truncate text-xs">{item.preview}</span>
                  <span className="truncate text-[10px] text-[var(--muted)]">
                    {friendlySource(item.sourceApp)} · {relativeTime(item.updatedAt)}
                  </span>
                </button>
              ))}
            </div>
          </div>
        )}

        <div className="px-4 pt-3 pb-1 text-[11px] font-medium text-[var(--muted)]">最近</div>

        {visible.length === 0 ? (
          <div className="flex h-52 flex-col items-center justify-center gap-2 text-[var(--muted)]">
            <Search size={28} />
            <p className="text-sm">没有找到内容</p>
            <p className="text-xs">复制任意文字或图片后，会出现在这里</p>
          </div>
        ) : (
          <div ref={listRef} className="px-2 pb-2">
            {recentWithoutFavorites.map((item, index) => {
              const itemIndex = favorites.items.length + index;
              return (
                <button
                  key={item.id}
                  data-index={itemIndex}
                  onClick={() => setSelected(itemIndex)}
                  onDoubleClick={() => void useItem(item)}
                  className={`flex w-full items-center gap-3 rounded-lg px-2 py-2 text-left ${
                    selected === itemIndex
                      ? "bg-[var(--accent-soft)]"
                      : "hover:bg-[var(--hover)]"
                  }`}
                >
                  <Thumb item={item} className="h-10 w-12 shrink-0" />
                  <span className="min-w-0 flex-1">
                    <span className="block truncate text-sm">{item.preview}</span>
                    <span className="block truncate text-[11px] text-[var(--muted)]">
                      {friendlySource(item.sourceApp)} · {relativeTime(item.updatedAt)}
                    </span>
                  </span>
                  {item.pinned && (
                    <Star size={12} className="shrink-0 fill-amber-400 text-amber-500" />
                  )}
                </button>
              );
            })}
          </div>
        )}
      </div>

      <div className="flex items-center justify-between border-t border-[var(--border)] px-4 py-2 text-[11px] text-[var(--muted)]">
        <span>↑↓ 选择 · Enter 粘贴 · Ctrl+Enter 复制</span>
        <span className="flex items-center gap-3">
          <button
            onClick={() => void togglePin(selectedItem)}
            title="收藏"
            className="hover:text-[var(--text)]"
          >
            <Star size={13} />
          </button>
          <button
            onClick={() => void remove(selectedItem)}
            title="删除"
            className="hover:text-[var(--text)]"
          >
            <Trash2 size={13} />
          </button>
          <span>Esc 关闭</span>
        </span>
      </div>

      <Toast message={toast} />
    </div>
  );
}
