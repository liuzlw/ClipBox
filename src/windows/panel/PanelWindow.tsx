import { useCallback, useEffect, useRef, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { Clock3, Pin, Search, Star, Trash2, X } from "lucide-react";
import { api } from "../../lib/ipc";
import { moveIndex } from "../../lib/nav";
import { isPanelDeleteKey } from "../../lib/panelKeys";
import { friendlySource, relativeTime } from "../../lib/format";
import type { ItemPreview } from "../../lib/types";
import { usePanelItems } from "../../hooks/usePanelItems";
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

  const { favorites, recent, rows, visible, busy: listBusy, error } = usePanelItems(query);
  const selectedIndex = visible.findIndex((item) => item.id === selectedId);
  const selectedItem: ItemPreview | undefined =
    selectedIndex >= 0 ? visible[selectedIndex] : undefined;

  const showToast = useCallback((message: string) => {
    if (toastTimer.current !== null) window.clearTimeout(toastTimer.current);
    setToast(message);
    toastTimer.current = window.setTimeout(() => {
      setToast(null);
      toastTimer.current = null;
    }, 2000);
  }, []);

  useEffect(() => {
    // WebView2 can activate its parent if a hidden or passive panel requests focus.
    const focusSearch = () => {
      if (document.hasFocus()) inputRef.current?.focus();
    };
    window.addEventListener("focus", focusSearch);
    focusSearch();
    return () => window.removeEventListener("focus", focusSearch);
  }, []);

  useEffect(() => {
    return () => {
      if (toastTimer.current !== null) window.clearTimeout(toastTimer.current);
    };
  }, []);

  useEffect(() => {
    const message = settingsError ?? error;
    if (message) showToast(message);
  }, [settingsError, error, showToast]);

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
    const unlisten = listen<{ preserveFocus: boolean }>("panel://shown", ({ payload }) => {
      setQuery("");
      setSelectedId(null);
      if (!payload.preserveFocus && document.hasFocus()) inputRef.current?.focus();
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
      } catch (error) {
        showToast(String(error));
      } finally {
        actingRef.current = false;
      }
    },
    [showToast],
  );

  const toggleTop = useCallback(
    async (item: ItemPreview | undefined) => {
      if (!item || actingRef.current) return;
      actingRef.current = true;
      try {
        await api.toggleTop(item.id);
      } catch (error) {
        showToast(String(error));
      } finally {
        actingRef.current = false;
      }
    },
    [showToast],
  );

  const remove = useCallback(
    async (item: ItemPreview | undefined) => {
      if (!item || actingRef.current) return;
      actingRef.current = true;
      try {
        await api.deleteItem(item.id);
      } catch (error) {
        showToast(String(error));
      } finally {
        actingRef.current = false;
      }
    },
    [showToast],
  );

  useEffect(() => {
    const onKey = (event: KeyboardEvent) => {
      // Never intercept keys while an IME (e.g. Chinese input) is composing,
      // otherwise Enter to confirm a candidate would paste and close the panel.
      if (event.isComposing || event.keyCode === 229) return;

      if (event.key === "Backspace") return;
      if (event.target instanceof HTMLButtonElement && event.key === "Enter") {
        if (event.repeat) event.preventDefault();
        return;
      }
      const target = event.target as HTMLElement;
      const typing =
        target instanceof HTMLInputElement || target instanceof HTMLTextAreaElement;
      const deleteIntent = isPanelDeleteKey(event.key, typing, query.length > 0);
      if (event.key === "Delete" && !deleteIntent) {
        return;
      }
      const favoriteShortcut =
        (event.ctrlKey || event.metaKey) && event.key.toLowerCase() === "d";
      const topShortcut =
        (event.ctrlKey || event.metaKey) && event.key.toLowerCase() === "p";

      const actionable =
        event.key === "Enter" || deleteIntent || favoriteShortcut || topShortcut;
      if (actionable && (listBusy || error)) {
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
    error,
    useItem,
    copyItem,
    togglePin,
    toggleTop,
    remove,
  ]);

  const clearSearch = () => {
    setQuery("");
    setSelectedId(null);
    if (document.hasFocus()) inputRef.current?.focus();
  };
  const canAct = !listBusy && !!selectedItem;
  const renderItem = (item: ItemPreview, favorite: boolean) => (
    <button
      key={item.id}
      data-id={item.id}
      data-selected={selectedId === item.id}
      disabled={listBusy}
      onClick={() => void useItem(item)}
      className={favorite ? "clip-choice favorite-card" : "clip-choice recent-row"}
    >
      <Thumb item={item} className="size-9 shrink-0" />
      <span className="min-w-0 flex-1">
        <span className="block truncate text-[13px] font-medium">
          {item.kind === "image" ? `图片 · ${item.width} × ${item.height}` : item.preview}
        </span>
        <span className="mt-0.5 block truncate text-[11px] text-[var(--muted)]">
          {friendlySource(item.sourceApp)} · {relativeTime(item.updatedAt)}
        </span>
      </span>
      {item.topped && <Pin size={13} className="shrink-0 fill-current text-[var(--accent)]" />}
    </button>
  );

  return (
    <div className="relative flex h-full flex-col overflow-hidden rounded-xl border border-[var(--border)] bg-[var(--panel)] text-[var(--text)]">
      <div className="flex items-center gap-2.5 border-b border-[var(--border)] px-4 py-3">
        <Search size={17} className="shrink-0 text-[var(--accent)]" />
        <input
          ref={inputRef}
          value={query}
          onChange={(event) => { setQuery(event.target.value); setSelectedId(null); }}
          placeholder="搜索剪贴板历史…"
          aria-label="搜索剪贴板历史"
          className="min-w-0 flex-1 bg-transparent text-sm outline-none"
        />
        {query && <button className="icon-btn" aria-label="清空搜索" onClick={clearSearch}><X size={15} /></button>}
        {settings?.paused && <span role="status" className="text-xs text-amber-700">已暂停</span>}
        <kbd className="max-w-32 truncate">{settings?.hotkey ?? "Ctrl+Shift+V"}</kbd>
      </div>

      <div ref={scrollRef} aria-busy={listBusy} className="min-h-0 flex-1 overflow-y-auto px-2 pb-2">
        {error ? (
          <div className="empty-state">
            <p>历史记录加载失败</p>
            <button className="text-[var(--accent)]" onClick={() => void Promise.all([favorites.reload(), recent.reload()])}>重新加载</button>
          </div>
        ) : visible.length === 0 ? (
          <div className="empty-state">
            <Search size={24} />
            <p>{listBusy ? "正在搜索…" : query.trim() ? "没有匹配的内容" : "复制文字或图片后，记录会出现在这里"}</p>
          </div>
        ) : (
          <>
            {favorites.items.length > 0 && (
              <>
                <div className="section-title">
                  <Star size={13} className="fill-amber-400 text-amber-400" />收藏
                  <span>{favorites.total}</span>
                  {favorites.total > favorites.items.length && (
                    <button className="ml-auto text-[var(--accent)]" disabled={listBusy} onClick={favorites.loadMore}>加载更多</button>
                  )}
                </div>
                <div className="flex gap-2 overflow-x-auto pb-1">
                  {favorites.items.map((item) => renderItem(item, true))}
                </div>
              </>
            )}
            {rows.length > 0 && (
              <>
                <div className="section-title">
                  <Clock3 size={13} />{query.trim() ? "搜索结果" : "最近"} <span>{recent.total}</span>
                </div>
                {rows.map((item) => renderItem(item, false))}
                {recent.total > recent.items.length && (
                  <button className="w-full py-2 text-xs text-[var(--accent)]" disabled={listBusy} onClick={recent.loadMore}>加载更多</button>
                )}
              </>
            )}
          </>
        )}
      </div>

      <div className="flex items-center gap-1 border-t border-[var(--border)] bg-[var(--bg)] px-3 py-1.5 text-[11px] text-[var(--muted)]">
        <kbd>↑↓</kbd>选择 <kbd>Enter</kbd>{settings?.autoPaste ? "粘贴" : "复制"}
        <kbd>Ctrl+Enter</kbd>复制
        <kbd>Esc</kbd>关闭
        <div className="ml-auto flex">
          <button disabled={!canAct} className="icon-btn" onClick={() => void toggleTop(selectedItem)}
            title={selectedItem?.topped ? "取消置顶（Ctrl+P）" : "置顶（Ctrl+P）"} aria-pressed={!!selectedItem?.topped}>
            <Pin size={15} className={selectedItem?.topped ? "fill-current text-[var(--accent)]" : ""} />
          </button>
          <button disabled={!canAct} className="icon-btn" onClick={() => void togglePin(selectedItem)}
            title={selectedItem?.pinned ? "取消收藏（Ctrl+D）" : "收藏（Ctrl+D）"} aria-pressed={!!selectedItem?.pinned}>
            <Star size={16} className={selectedItem?.pinned ? "fill-amber-400 text-amber-400" : ""} />
          </button>
          <button disabled={!canAct} className="icon-btn danger" onClick={() => void remove(selectedItem)} title="删除（Delete）">
            <Trash2 size={15} />
          </button>
        </div>
      </div>

      <Toast message={toast} />
    </div>
  );
}
