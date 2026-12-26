import { useCallback, useEffect, useRef, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { Pause, Play, Search, Trash2, X } from "lucide-react";
import { api } from "../../lib/ipc";
import { toggleOrdered } from "../../lib/selection";
import { useItems } from "../../hooks/useItems";
import { useSettings } from "../../hooks/useSettings";
import { useTheme } from "../../hooks/useTheme";
import type { Category, ItemPreview, SourceCount } from "../../lib/types";
import { ContextMenu, type MenuAction } from "../../components/ContextMenu";
import { ConfirmDialog } from "../../components/ConfirmDialog";
import { Toast } from "../../components/Toast";
import { ItemList } from "./ItemList";
import { friendlySource } from "../../lib/format";
import { CATEGORIES, Sidebar } from "./Sidebar";
import { SettingsPage } from "./SettingsPage";
import { DetailOverlay } from "./DetailOverlay";

export function MainWindow() {
  const { settings, error: settingsError } = useSettings();
  useTheme(settings?.theme ?? "system");

  const [view, setView] = useState<"history" | "settings">("history");
  const [lastPlacement, setLastPlacement] = useState<string | null>(null);
  const [category, setCategory] = useState<Category>("all");
  const [source, setSource] = useState<string | null>(null);
  const [query, setQuery] = useState("");
  const [sources, setSources] = useState<SourceCount[]>([]);
  const [selectedId, setSelectedId] = useState<number | null>(null);
  const [checkedIds, setCheckedIds] = useState<number[]>([]);
  const [menu, setMenu] = useState<{ x: number; y: number; item: ItemPreview } | null>(null);
  const [detail, setDetail] = useState<ItemPreview | null>(null);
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

  // Selection is only valid while the item is in the currently visible list.
  const selectedItem = items.find((item) => item.id === selectedId);
  const heading = source ? friendlySource(source) : CATEGORIES.find((entry) => entry.key === category)?.label;
  const hasFilter =
    query.trim().length > 0 || category !== "all" || source !== null;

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

  const changeSearch = (value: string) => {
    setQuery(value);
    setSelectedId(null);
    setCheckedIds([]);
    setMenu(null);
  };

  const openSettings = useCallback(() => {
    setMenu(null);
    setDetail(null);
    setConfirmClear(false);
    if (toastTimer.current !== null) {
      window.clearTimeout(toastTimer.current);
      toastTimer.current = null;
    }
    setToast(null);
    setView("settings");
  }, []);

  useEffect(() => {
    const message = settingsError ?? listError;
    if (message) showToast(message);
  }, [settingsError, listError, showToast]);

  useEffect(() => {
    if (
      selectedId !== null &&
      !loading &&
      !items.some((item) => item.id === selectedId)
    ) {
      setSelectedId(null);
    }
  }, [selectedId, loading, items]);

  const reloadSources = useCallback(() => {
    api
      .getSources()
      .then((next) => {
        setSources(next);
        setSource((current) =>
          current !== null && !next.some((entry) => entry.source === current)
            ? null
            : current,
        );
      })
      .catch((reason) => {
        console.error("加载来源失败", reason);
      });
  }, []);

  useEffect(() => {
    reloadSources();
    const unItems = listen("items://changed", reloadSources).catch(() => null);
    const unNav = listen("nav://settings", openSettings).catch(() => null);
    const unPlacement = listen<string>("panel://position", ({ payload }) =>
      setLastPlacement(payload),
    ).catch(() => null);
    const unStorage = listen<{ message: string }>("storage://error", (event) =>
      showToast(event.payload.message),
    ).catch(() => null);
    return () => {
      void unItems.then((off) => off?.());
      void unNav.then((off) => off?.());
      void unPlacement.then((off) => off?.());
      void unStorage.then((off) => off?.());
    };
  }, [reloadSources, openSettings, showToast]);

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

  const toggleCheck = useCallback((item: ItemPreview, checked: boolean) => {
    setCheckedIds((current) => toggleOrdered(current, item.id, checked));
  }, []);

  const copyChecked = useCallback(async () => {
    if (checkedIds.length === 0) return;
    try {
      const count = await api.copyItems(checkedIds);
      setCheckedIds([]);
      showToast(`已合并复制 ${count} 条`);
    } catch (error) {
      showToast(String(error));
    }
  }, [checkedIds, showToast]);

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

  const toggleTop = useCallback(
    async (item: ItemPreview) => {
      try {
        await api.toggleTop(item.id);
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
        setSelectedId((current) => (current === id ? null : current));
        setCheckedIds((current) => current.filter((entry) => entry !== id));
        await reload();
        showToast("已删除");
      } catch (error) {
        showToast(String(error));
      }
    },
    [reload, showToast],
  );

  useEffect(() => {
    const onKey = (event: KeyboardEvent) => {
      if (event.isComposing || event.keyCode === 229 || event.repeat) return;
      if (detail) {
        if (event.key === "Escape") setDetail(null);
        return;
      }
      const typing =
        event.target instanceof HTMLInputElement ||
        event.target instanceof HTMLTextAreaElement;
      if ((event.ctrlKey || event.metaKey) && event.key.toLowerCase() === "f") {
        event.preventDefault();
        searchRef.current?.focus();
      } else if ((event.ctrlKey || event.metaKey) && event.key === ",") {
        event.preventDefault();
        openSettings();
      } else if (event.key === "Escape") {
        setMenu(null);
        setDetail(null);
        setConfirmClear(false);
      } else if (
        event.key === "Delete" &&
        !typing &&
        view === "history" &&
        !confirmClear &&
        !loading &&
        !detail &&
        selectedItem
      ) {
        event.preventDefault();
        void deleteItem(selectedItem.id);
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [selectedItem, deleteItem, view, confirmClear, openSettings, detail, loading]);

  const actions: MenuAction[] = menu
    ? [
        { label: "复制", onClick: () => void copyItem(menu.item) },
        {
          label: menu.item.topped ? "取消置顶" : "置顶",
          onClick: () => void toggleTop(menu.item),
        },
        {
          label: menu.item.pinned ? "取消收藏" : "收藏",
          onClick: () => void togglePin(menu.item),
        },
        { label: "查看详情", onClick: () => setDetail(menu.item) },
        { label: "删除", danger: true, onClick: () => void deleteItem(menu.item.id) },
      ]
    : [];

  if (view === "settings") {
    return <SettingsPage onBack={() => setView("history")} onToast={showToast} lastPlacement={lastPlacement} />;
  }

  return (
    <div className="relative flex h-full bg-[var(--bg)] text-[var(--text)]">
      <Sidebar
        category={category}
        source={source}
        sources={sources}
        onSettings={openSettings}
        onChangeCategory={(next) => {
          setCategory(next);
          setSource(null);
          setSelectedId(null);
          setCheckedIds([]);
          setMenu(null);
        }}
        onChangeSource={(next) => {
          setSource(next);
          setCategory("all");
          setSelectedId(null);
          setCheckedIds([]);
          setMenu(null);
        }}
      />

      <div className="flex min-w-0 flex-1 flex-col bg-[var(--panel)]">
        <header className="flex min-h-[68px] items-center gap-2 border-b border-[var(--border)] px-5">
          <h1 className="min-w-0 truncate text-lg font-semibold" title={heading}>{heading}</h1>
          <span className="count-badge">{total}</span>
          <button
            className="recording ml-auto"
            aria-pressed={settings?.paused}
            aria-label="暂停记录"
            disabled={!settings}
            title={settings?.paused ? "恢复记录" : "暂停记录"}
            onClick={() => void api.setPaused(!settings?.paused).catch((reason) => showToast(String(reason)))}
          >
            {settings?.paused ? <Play size={13} /> : <Pause size={13} />}
            {settings?.paused ? "已暂停" : "记录中"}
          </button>
          <button
            onClick={() => setConfirmClear(true)}
            title="清空历史"
            aria-label="清空历史"
            className="icon-btn danger"
          >
            <Trash2 size={16} />
          </button>
        </header>
        <div className="mx-5 mt-4 mb-2 flex items-center gap-2 rounded-xl border border-[var(--border)] bg-[var(--bg)] px-3 py-2 text-[var(--muted)] focus-within:border-[var(--accent)] focus-within:bg-[var(--panel)]">
          <Search size={16} className="shrink-0" />
          <input
            ref={searchRef}
            value={query}
            onChange={(event) => changeSearch(event.target.value)}
            aria-label="搜索文本内容"
            placeholder="搜索文本内容…"
            className="min-w-0 flex-1 bg-transparent text-sm text-[var(--text)] outline-none"
          />
          {query ? (
            <button
              aria-label="清空搜索"
              onClick={() => {
                changeSearch("");
                searchRef.current?.focus();
              }}
            ><X size={16} /></button>
          ) : <kbd>Ctrl+F</kbd>}
        </div>

        {checkedIds.length > 0 && (
          <div className="flex items-center gap-3 border-b border-[var(--border)] bg-[var(--panel)] px-4 py-2 text-xs">
            <span className="text-[var(--muted)]">已选 {checkedIds.length} 条</span>
            <button
              onClick={() => void copyChecked()}
              className="rounded-lg bg-[var(--primary)] px-3 py-1.5 text-white hover:opacity-90"
            >
              合并复制
            </button>
            <button
              onClick={() => setCheckedIds([])}
              className="text-[var(--muted)] hover:text-[var(--text)]"
            >
              清空选择
            </button>
          </div>
        )}

        <ItemList
          items={items}
          total={total}
          loading={loading}
          hasFilter={hasFilter}
          selectedId={selectedId}
          checkedIds={checkedIds}
          onSelect={setSelectedId}
          onToggleCheck={toggleCheck}
          onTogglePin={(item) => void togglePin(item)}
          onToggleTop={(item) => void toggleTop(item)}
          onOpen={(item) => void copyItem(item)}
          onContextMenu={(event, item) => {
            event.preventDefault();
            event.stopPropagation();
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

      {detail && (
        <DetailOverlay
          item={detail}
          onClose={() => setDetail(null)}
          onToast={showToast}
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
            .then(() => {
              setCheckedIds([]);
              showToast("历史已清空");
            })
            .catch((error) => showToast(String(error)));
        }}
      />

      <Toast message={toast} />
    </div>
  );
}
