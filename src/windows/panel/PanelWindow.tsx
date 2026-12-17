import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { Pin, Search, Star, Trash2 } from "lucide-react";
import { api } from "../../lib/ipc";
import { moveIndex } from "../../lib/nav";
import { isPanelDeleteKey } from "../../lib/panelKeys";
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
  const [selectedId, setSelectedId] = useState<number | null>(null);
  const [toast, setToast] = useState<string | null>(null);
  const inputRef = useRef<HTMLInputElement>(null);
  const scrollRef = useRef<HTMLDivElement>(null);
  const actingRef = useRef(false);
  const toastTimer = useRef<number | null>(null);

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

  const selectedIndex = visible.findIndex((item) => item.id === selectedId);
  const selectedItem: ItemPreview | undefined =
    selectedIndex >= 0 ? visible[selectedIndex] : undefined;

  const normalizedQuery = query.trim();
  const queryPending = normalizedQuery !== recent.appliedQuery.trim();
  const listBusy = queryPending || recent.loading;

  const showToast = useCallback((message: string) => {
    if (toastTimer.current !== null) window.clearTimeout(toastTimer.current);
    setToast(message);
    toastTimer.current = window.setTimeout(() => {
      setToast(null);
      toastTimer.current = null;
    }, 2000);
  }, []);

  useEffect(() => {
    inputRef.current?.focus();
  }, []);

  useEffect(() => {
    return () => {
      if (toastTimer.current !== null) window.clearTimeout(toastTimer.current);
    };
  }, []);

  useEffect(() => {
    const message = settingsError ?? favorites.error ?? recent.error;
    if (message) showToast(message);
  }, [settingsError, favorites.error, recent.error, showToast]);

  useEffect(() => {
    const unlisten = listen<{ message: string }>("storage://error", (event) =>
      showToast(event.payload.message),
    ).catch(() => null);
    return () => {
      void unlisten.then((off) => off?.());
    };
  }, [showToast]);

  useEffect(() => {
    if (visible.length === 0) {
      setSelectedId(null);
      return;
    }
    setSelectedId((current) =>
      current !== null && visible.some((item) => item.id === current)
        ? current
        : visible[0].id,
    );
  }, [visible, selectedId]);

  useEffect(() => {
    const unlisten = listen("panel://shown", () => {
      setQuery("");
      setSelectedId(null);
      window.setTimeout(() => inputRef.current?.focus(), 0);
    });
    return () => {
      void unlisten.then((off) => off());
    };
  }, []);

  useEffect(() => {
    // In focus-preserving mode (VS Code and similar editors) the window stays
    // inactive, so keys arrive as Tauri events. Re-dispatch them as DOM
    // keyboard events so the existing key handling stays the single source of
    // truth for navigation and actions.
    const unlisten = listen<{
      key: string;
      ctrlKey?: boolean;
      metaKey?: boolean;
      repeat?: boolean;
    }>("panel://key", (event) => {
      const { key, ctrlKey, metaKey, repeat } = event.payload;
      window.dispatchEvent(
        new KeyboardEvent("keydown", {
          key,
          ctrlKey: ctrlKey ?? false,
          metaKey: metaKey ?? false,
          repeat: repeat ?? false,
          bubbles: true,
          cancelable: true,
        }),
      );
    }).catch(() => null);
    return () => {
      void unlisten.then((off) => off?.());
    };
  }, []);

  useEffect(() => {
    if (selectedId === null) return;
    const node = scrollRef.current?.querySelector<HTMLElement>(
      `[data-id="${selectedId}"]`,
    );
    node?.scrollIntoView({ block: "nearest", inline: "nearest" });
  }, [selectedId]);

  const useItem = useCallback(
    async (item: ItemPreview | undefined) => {
      if (!item || actingRef.current) return;
      actingRef.current = true;
      try {
        await api.pasteItem(item.id, settings?.autoPaste ?? false);
      } catch (error) {
        // The backend hides the panel before reporting `pasted: false`, so a
        // frontend toast would be invisible; it notifies the OS instead.
        showToast(String(error));
      } finally {
        actingRef.current = false;
      }
    },
    [settings?.autoPaste, showToast],
  );

  const copyItem = useCallback(
    async (item: ItemPreview | undefined) => {
      if (!item || actingRef.current) return;
      actingRef.current = true;
      try {
        await api.copyItem(item.id);
        await api.hidePanel();
      } catch (error) {
        showToast(String(error));
      } finally {
        actingRef.current = false;
      }
    },
    [showToast],
  );

  const togglePin = useCallback(
    async (item: ItemPreview | undefined) => {
      if (!item || actingRef.current) return;
      actingRef.current = true;
      try {
        await api.togglePin(item.id);
        await Promise.all([favorites.reload(), recent.reload()]);
      } catch (error) {
        showToast(String(error));
      } finally {
        actingRef.current = false;
      }
    },
    [favorites.reload, recent.reload, showToast],
  );

  const toggleTop = useCallback(
    async (item: ItemPreview | undefined) => {
      if (!item || actingRef.current) return;
      actingRef.current = true;
      try {
        await api.toggleTop(item.id);
        await Promise.all([favorites.reload(), recent.reload()]);
      } catch (error) {
        showToast(String(error));
      } finally {
        actingRef.current = false;
      }
    },
    [favorites.reload, recent.reload, showToast],
  );

  const remove = useCallback(
    async (item: ItemPreview | undefined) => {
      if (!item || actingRef.current) return;
      actingRef.current = true;
      try {
        await api.deleteItem(item.id);
        await Promise.all([favorites.reload(), recent.reload()]);
      } catch (error) {
        showToast(String(error));
      } finally {
        actingRef.current = false;
      }
    },
    [favorites.reload, recent.reload, showToast],
  );

  useEffect(() => {
    const onKey = (event: KeyboardEvent) => {
      // Never intercept keys while an IME (e.g. Chinese input) is composing,
      // otherwise Enter to confirm a candidate would paste and close the panel.
      if (event.isComposing || event.keyCode === 229) return;

      const target = event.target as HTMLElement;
      const typing =
        target instanceof HTMLInputElement || target instanceof HTMLTextAreaElement;
      const deleteIntent = isPanelDeleteKey(event.key, typing, query.length > 0);
      // Backspace/Delete inside a non-empty search box must stay a text edit.
      if ((event.key === "Delete" || event.key === "Backspace") && !deleteIntent) {
        return;
      }
      const favoriteShortcut =
        (event.ctrlKey || event.metaKey) && event.key.toLowerCase() === "d";
      const topShortcut =
        (event.ctrlKey || event.metaKey) && event.key.toLowerCase() === "p";

      const actionable =
        event.key === "Enter" || deleteIntent || favoriteShortcut || topShortcut;
      if (actionable && listBusy) {
        event.preventDefault();
        return;
      }
      if (event.repeat && actionable) {
        event.preventDefault();
        return;
      }

      if (event.key === "ArrowDown") {
        event.preventDefault();
        if (visible.length === 0) return;
        if (selectedIndex < 0) {
          setSelectedId(visible[0].id);
        } else {
          const next = moveIndex(selectedIndex, visible.length, 1);
          setSelectedId(visible[next]?.id ?? null);
        }
      } else if (event.key === "ArrowUp") {
        event.preventDefault();
        if (visible.length === 0) return;
        if (selectedIndex < 0) {
          setSelectedId(visible[visible.length - 1].id);
        } else {
          const next = moveIndex(selectedIndex, visible.length, -1);
          setSelectedId(visible[next]?.id ?? null);
        }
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
      } else if (deleteIntent) {
        event.preventDefault();
        void remove(selectedItem);
      } else if (favoriteShortcut) {
        event.preventDefault();
        void togglePin(selectedItem);
      } else if (topShortcut) {
        event.preventDefault();
        void toggleTop(selectedItem);
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [
    visible,
    selectedIndex,
    selectedItem,
    query,
    listBusy,
    useItem,
    copyItem,
    togglePin,
    toggleTop,
    remove,
  ]);

  return (
    <div className="relative flex h-full flex-col overflow-hidden bg-[var(--panel)] text-[var(--text)]">
      <div className="flex items-center gap-2 border-b border-[var(--border)] px-4 py-3">
        <Search size={16} className="shrink-0 text-[var(--muted)]" />
        <input
          ref={inputRef}
          value={query}
          onChange={(event) => setQuery(event.target.value)}
          placeholder="搜索剪贴板历史…"
          className="w-full min-w-0 bg-transparent text-sm outline-none placeholder:text-[var(--muted)]"
        />
        {settings?.paused && (
          <span
            role="status"
            aria-live="polite"
            className="shrink-0 rounded-full bg-amber-100 px-2 py-0.5 text-[10px] text-amber-700"
          >
            已暂停
          </span>
        )}
        <span className="max-w-[9rem] shrink-0 truncate rounded border border-[var(--border)] px-1.5 py-0.5 text-[10px] text-[var(--muted)]">
          {settings?.hotkey ?? "Ctrl+Shift+V"}
        </span>
      </div>

      <div ref={scrollRef} className="min-h-0 flex-1 overflow-y-auto">
        {favorites.items.length > 0 && (
          <div className="px-4 pt-3">
            <div className="mb-2 text-[11px] font-medium text-[var(--muted)]">收藏</div>
            <div className="flex gap-2 overflow-x-auto pb-1">
              {favorites.items.map((item) => (
                <button
                  key={item.id}
                  data-id={item.id}
                  onClick={() => {
                    setSelectedId(item.id);
                    void useItem(item);
                  }}
                  className={`flex w-44 shrink-0 flex-col gap-1 rounded-lg border p-2 text-left ${
                    selectedId === item.id
                      ? "border-[var(--accent)] bg-[var(--accent-soft)]"
                      : "border-[var(--border)] hover:bg-[var(--hover)]"
                  }`}
                >
                  <Thumb item={item} className="h-16 w-full" />
                  <span className="truncate text-xs">{item.preview}</span>
                  <span className="flex min-w-0 items-center gap-1 text-[10px] text-[var(--muted)]">
                    {item.topped && (
                      <Pin size={10} className="shrink-0 fill-current text-[var(--accent)]" />
                    )}
                    <span className="min-w-0 truncate">
                      {friendlySource(item.sourceApp)} · {relativeTime(item.updatedAt)}
                    </span>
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
            {recent.loading ? (
              <p className="text-sm">加载中…</p>
            ) : query.trim() ? (
              <p className="text-sm">没有匹配的内容</p>
            ) : (
              <>
                <p className="text-sm">没有找到内容</p>
                <p className="text-xs">复制任意文字或图片后，会出现在这里</p>
              </>
            )}
          </div>
        ) : (
          <div className="px-2 pb-2">
            {recentWithoutFavorites.map((item) => (
              <button
                key={item.id}
                data-id={item.id}
                onClick={() => {
                  setSelectedId(item.id);
                  void useItem(item);
                }}
                className={`flex w-full items-center gap-3 rounded-lg px-2 py-2 text-left ${
                  selectedId === item.id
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
                <span className="flex shrink-0 items-center gap-1">
                  {item.topped && (
                    <Pin size={12} className="fill-current text-[var(--accent)]" />
                  )}
                  {item.pinned && (
                    <Star size={12} className="fill-amber-400 text-amber-500" />
                  )}
                </span>
              </button>
            ))}
          </div>
        )}
      </div>

      <div className="flex items-center justify-between border-t border-[var(--border)] px-4 py-2 text-[11px] text-[var(--muted)]">
        <span>↑↓ 选择 · 单击/Enter 粘贴 · Ctrl+Enter 复制</span>
        <span className="flex items-center gap-3">
          <button
            onClick={() => void toggleTop(selectedItem)}
            title={selectedItem?.topped ? "取消置顶（Ctrl+P）" : "置顶（Ctrl+P）"}
            aria-label={selectedItem?.topped ? "取消置顶" : "置顶"}
            aria-pressed={selectedItem?.topped ?? false}
            className={`hover:text-[var(--text)] ${
              selectedItem?.topped ? "text-[var(--accent)]" : ""
            }`}
          >
            <Pin size={13} />
          </button>
          <button
            onClick={() => void togglePin(selectedItem)}
            title={selectedItem?.pinned ? "取消收藏（Ctrl+D）" : "收藏（Ctrl+D）"}
            aria-label={selectedItem?.pinned ? "取消收藏" : "收藏"}
            className={`hover:text-[var(--text)] ${
              selectedItem?.pinned ? "text-amber-500" : ""
            }`}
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
