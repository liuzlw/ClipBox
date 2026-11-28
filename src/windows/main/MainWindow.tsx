import { useCallback, useEffect, useRef, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { Search, Settings, Trash2 } from "lucide-react";
import { api } from "../../lib/ipc";
import { useItems } from "../../hooks/useItems";
import { useSettings } from "../../hooks/useSettings";
import { useTheme } from "../../hooks/useTheme";
import type { Category, ItemPreview, SourceCount } from "../../lib/types";
import { ContextMenu, type MenuAction } from "../../components/ContextMenu";
import { ConfirmDialog } from "../../components/ConfirmDialog";
import { Toast } from "../../components/Toast";
import { ItemList } from "./ItemList";
import { Sidebar } from "./Sidebar";
import { SettingsPage } from "./SettingsPage";

export function MainWindow() {
  const { settings, error: settingsError } = useSettings();
  useTheme(settings?.theme ?? "system");

  const [view, setView] = useState<"history" | "settings">("history");
  const [category, setCategory] = useState<Category>("all");
  const [source, setSource] = useState<string | null>(null);
  const [query, setQuery] = useState("");
  const [sources, setSources] = useState<SourceCount[]>([]);
  const [selectedId, setSelectedId] = useState<number | null>(null);
  const [menu, setMenu] = useState<{ x: number; y: number; item: ItemPreview } | null>(null);
  const [confirmClear, setConfirmClear] = useState(false);
  const [toast, setToast] = useState<string | null>(null);
  const searchRef = useRef<HTMLInputElement>(null);
  const toastTimer = useRef<number | null>(null);

  const kind = category === "text" || category === "image" ? category : "all";
  const {
    items,
    total,
    loading,
    error: listError,
    loadMore,
    reload,
  } = useItems({
    query,
    kind,
    source,
    pinnedOnly: category === "pinned",
  });

  const showToast = useCallback((message: string) => {
    if (toastTimer.current !== null) window.clearTimeout(toastTimer.current);
    setToast(message);
    toastTimer.current = window.setTimeout(() => {
      setToast(null);
      toastTimer.current = null;
    }, 2000);
  }, []);

  useEffect(() => {
    return () => {
      if (toastTimer.current !== null) window.clearTimeout(toastTimer.current);
    };
  }, []);

  useEffect(() => {
    const message = settingsError ?? listError;
    if (message) showToast(message);
  }, [settingsError, listError, showToast]);

  const reloadSources = useCallback(() => {
    api.getSources().then(setSources).catch(() => undefined);
  }, []);

  useEffect(() => {
    reloadSources();
    const unItems = listen("items://changed", reloadSources);
    const unNav = listen("nav://settings", () => setView("settings"));
    const unStorage = listen<{ message: string }>("storage://error", (event) =>
      showToast(event.payload.message),
    );
    return () => {
      void unItems.then((off) => off());
      void unNav.then((off) => off());
      void unStorage.then((off) => off());
    };
  }, [reloadSources, showToast]);

  const copyItem = useCallback(
    async (item: ItemPreview) => {
      try {
        await api.copyItem(item.id);
        showToast("已复制到剪贴板");
      } catch (error) {
        showToast(String(error));
      }
    },
    [showToast],
  );

  const togglePin = useCallback(
    async (item: ItemPreview) => {
      try {
        await api.togglePin(item.id);
        await reload();
      } catch (error) {
        showToast(String(error));
      }
    },
    [reload, showToast],
  );

  const deleteItem = useCallback(
    async (id: number) => {
      try {
        await api.deleteItem(id);
        if (selectedId === id) setSelectedId(null);
        await reload();
        showToast("已删除");
      } catch (error) {
        showToast(String(error));
      }
    },
    [reload, selectedId, showToast],
  );

  useEffect(() => {
    const onKey = (event: KeyboardEvent) => {
      const typing =
        event.target instanceof HTMLInputElement ||
        event.target instanceof HTMLTextAreaElement;
      if ((event.ctrlKey || event.metaKey) && event.key.toLowerCase() === "f") {
        event.preventDefault();
        searchRef.current?.focus();
      } else if ((event.ctrlKey || event.metaKey) && event.key === ",") {
        event.preventDefault();
        setView("settings");
      } else if (event.key === "Escape") {
        setMenu(null);
        setConfirmClear(false);
      } else if (event.key === "Delete" && !typing && selectedId !== null) {
        event.preventDefault();
        void deleteItem(selectedId);
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [selectedId, deleteItem]);

  const actions: MenuAction[] = menu
    ? [
        { label: "复制", onClick: () => void copyItem(menu.item) },
        {
          label: menu.item.pinned ? "取消收藏" : "收藏",
          onClick: () => void togglePin(menu.item),
        },
        { label: "删除", danger: true, onClick: () => void deleteItem(menu.item.id) },
      ]
    : [];

  if (view === "settings") {
    return <SettingsPage onBack={() => setView("history")} onToast={showToast} />;
  }

  return (
    <div className="relative flex h-full bg-[var(--bg)] text-[var(--text)]">
      <Sidebar
        category={category}
        source={source}
        sources={sources}
        onChangeCategory={(next) => {
          setCategory(next);
          setSource(null);
        }}
        onChangeSource={(next) => {
          setSource(next);
          setCategory("all");
        }}
      />

      <div className="flex min-w-0 flex-1 flex-col">
        <header className="flex items-center gap-3 border-b border-[var(--border)] bg-[var(--panel)] px-4 py-3">
          <div className="flex min-w-0 flex-1 items-center gap-2 rounded-lg bg-[var(--hover)] px-3 py-2">
            <Search size={16} className="shrink-0 text-[var(--muted)]" />
            <input
              ref={searchRef}
              value={query}
              onChange={(event) => setQuery(event.target.value)}
              placeholder="搜索文本内容…"
              className="w-full bg-transparent text-sm outline-none placeholder:text-[var(--muted)]"
            />
          </div>
          {settings?.paused && (
            <span className="rounded-full bg-amber-100 px-2 py-1 text-[11px] text-amber-700">
              已暂停记录
            </span>
          )}
          <button
            onClick={() => setConfirmClear(true)}
            title="清空历史"
            className="rounded-lg p-2 text-[var(--muted)] hover:bg-[var(--hover)] hover:text-red-500"
          >
            <Trash2 size={18} />
          </button>
          <button
            onClick={() => setView("settings")}
            title="设置"
            className="rounded-lg p-2 text-[var(--muted)] hover:bg-[var(--hover)] hover:text-[var(--text)]"
          >
            <Settings size={18} />
          </button>
        </header>

        <ItemList
          items={items}
          total={total}
          loading={loading}
          selectedId={selectedId}
          onSelect={setSelectedId}
          onOpen={(item) => void copyItem(item)}
          onContextMenu={(event, item) => {
            event.preventDefault();
            setSelectedId(item.id);
            setMenu({ x: event.clientX, y: event.clientY, item });
          }}
          onLoadMore={loadMore}
        />
      </div>

      {menu && (
        <ContextMenu
          x={menu.x}
          y={menu.y}
          actions={actions}
          onClose={() => setMenu(null)}
        />
      )}

      <ConfirmDialog
        open={confirmClear}
        title="清空剪贴板历史？"
        body="所有历史记录和图片文件都会被删除，收藏的内容也会一并清除。此操作不可撤销。"
        confirmText="清空"
        danger
        onCancel={() => setConfirmClear(false)}
        onConfirm={() => {
          setConfirmClear(false);
          void api
            .clearAll()
            .then(() => showToast("历史已清空"))
            .catch((error) => showToast(String(error)));
        }}
      />

      <Toast message={toast} />
    </div>
  );
}
